import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from rust.native_acceptance.upgrade_compat import fixtures as f


class UpgradeTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory(
            prefix="upgrade-compat-test-", dir=os.environ.get("TMPDIR")
        )
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)

    def fixture(self) -> f.Fixture:
        sample = f.Fixture(self.root / "sample")
        self.assertEqual(sample.journey("good"), f.CASES["good"])
        return sample

    def expect(
        self, result: subprocess.CompletedProcess[bytes], code: int, reason: str
    ) -> None:
        self.assertEqual((result.returncode, result.stderr), (code, b""))
        self.assertEqual(f.reason(result), reason)

    def test_missing_inputs_not_evaluated(self) -> None:
        run = subprocess.run(
            [
                sys.executable,
                "-B",
                "-m",
                "rust.native_acceptance.upgrade_compat.verify",
            ],
            capture_output=True,
            check=False,
        )
        self.assertEqual((run.returncode, run.stderr), (3, b""))
        self.assertEqual(
            json.loads(run.stdout),
            {"verdict": "not_evaluated", "reason": "missing_prerequisites"},
        )

    def test_real_filesystem_matrix(self) -> None:
        for name, expected in f.CASES.items():
            with self.subTest(case=name):
                self.assertEqual(f.Fixture(self.root / name).journey(name), expected)

    def test_positive_exact_cli_report(self) -> None:
        sample = self.fixture()
        actual = sample.cli("verify")
        self.assertEqual((actual.returncode, actual.stderr), (0, b""))
        self.assertEqual(
            actual.stdout,
            f.pack(
                dict(
                    verdict="observations_consistent",
                    mode="synthetic",
                    actions_checked=2,
                    obsolete_paths_checked=1,
                    unrelated_files_checked=1,
                    protected_sentinels_checked=2,
                )
            ),
        )

    def test_unknown_argument_not_echoed(self) -> None:
        run = subprocess.run(
            [sys.executable, "-B", "-m", f.MODULE, "--INVENTED_PRIVATE_19"],
            capture_output=True,
            check=False,
            timeout=30,
        )
        self.expect(run, 2, "arguments")
        self.assertNotIn(b"INVENTED_PRIVATE_19", run.stdout + run.stderr)

    def test_package_substitution_and_missing_package(self) -> None:
        sample = self.fixture()
        target = sample.root / "target.sample"
        target.write_bytes(b"INVENTED_PRIVATE_19")
        self.expect(sample.cli("preflight", audit=True), 2, "media_digest")
        target.unlink()
        self.expect(sample.cli("preflight", audit=True), 3, "missing_prerequisites")

    def test_inventory_mutation(self) -> None:
        sample = self.fixture()
        (sample.root / "target.sums").write_bytes(f.inventory(f.PRIOR))
        self.expect(sample.cli("preflight", audit=True), 2, "inventory_digest")

    def test_repair_checkpoint_exact_pin(self) -> None:
        sample = self.fixture()
        checkpoint = sample.root / "checkpoint.json"
        checkpoint.write_bytes(checkpoint.read_bytes() + b" ")
        self.expect(sample.cli("verify", audit=True), 2, "repair_checkpoint_digest")

    def test_checkpoint_and_plan_cannot_be_mixed(self) -> None:
        sample = self.fixture()
        for key, result in [
            ("plan_sha256", "plan_binding"),
            ("before_sha256", "before_binding"),
            ("repair_checkpoint_sha256", "repair_binding"),
        ]:
            with self.subTest(key=key):
                sample.last_pin = f.write(
                    sample.root / "receipt.json", f.pack({**sample.last, key: "0" * 64})
                )
                self.expect(sample.cli("verify", audit=True), 2, result)

    def test_repair_requires_witnessed_process_identity_and_exit(self) -> None:
        sample = self.fixture()
        for key, value, result in [
            ("image_sha256", "0" * 64, "process_image"),
            ("exit_code", False, "schema"),
            ("exit_code", 1, "process_result"),
            ("completed", False, "process_result"),
            ("order", 4, "run_binding"),
        ]:
            with self.subTest(key=key, value=value):
                row = {**sample.event(sample.repair, 5), key: value}
                sample.last_pin = f.write(
                    sample.root / "receipt.json", f.pack({**sample.last, "repair": row})
                )
                self.expect(sample.cli("verify", audit=True), 2, result)

    def test_observed_product_version_and_scope(self) -> None:
        sample = self.fixture()
        for key, value, result in [
            ("product_id", "0" * 32, "product_mismatch"),
            ("product_id", None, "product_unproven"),
            ("version", "1.9.0", "installed_version"),
            ("scope_id", "0" * 32, "scope_binding"),
        ]:
            with self.subTest(key=key, value=value):
                state = {**sample.state(sample.target, sample.repair, 6), key: value}
                sample.last_pin = f.write(
                    sample.root / "receipt.json",
                    f.pack({**sample.last, "after_repair": state}),
                )
                self.expect(sample.cli("verify", audit=True), 2, result)

    def test_aliases_and_extra_fields_are_rejected(self) -> None:
        sample = self.fixture()
        state = sample.state(sample.target, sample.repair, 6)
        row = {**state, "files": {f.EXE: "a" * 64, f.EXE.upper(): "b" * 64}}
        sample.last_pin = f.write(
            sample.root / "receipt.json", f.pack({**sample.last, "after_repair": row})
        )
        self.expect(sample.cli("verify", audit=True), 2, "unsafe_name")
        raw = f.pack(sample.last).replace(b"{", b'{"schema_version":1,', 1)
        sample.last_pin = f.write(sample.root / "receipt.json", raw)
        self.expect(sample.cli("verify", audit=True), 2, "schema")

    def test_private_pending_without_opt_in_or_approved_trace(self) -> None:
        sample = self.fixture()
        sample.plan_pin = f.write(
            sample.root / "plan.json",
            f.pack({**sample.plan, "mode": "observed_private"}),
        )
        self.expect(sample.cli("verify", audit=True), 3, "missing_prerequisites")
        headers = dict(
            schema_version=1, mode="observed_private", plan_sha256=sample.plan_pin
        )
        sample.before_pin = f.write(
            sample.root / "before.json",
            f.pack(
                {
                    **headers,
                    "state": {
                        **sample.state(sample.prior, sample.upgrade, 1),
                        "files": {
                            **{k: f.hash_bytes(v) for k, v in f.PRIOR.items()},
                            f.OTHER: f.hash_bytes(b"unrelated saved data"),
                        },
                    },
                }
            ),
        )
        self.expect(
            sample.cli("preflight", audit=True, extra=("--guest-opt-in",)),
            0,
            "preflight_consistent",
        )
        checkpoint_path = sample.root / "checkpoint.json"
        checkpoint = json.loads(checkpoint_path.read_bytes())
        headers["before_sha256"] = sample.before_pin
        sample.checkpoint_pin = f.write(
            checkpoint_path, f.pack({**checkpoint, **headers})
        )
        trace = sample.root / "trace.sample"
        trace_pin = f.write(trace, b"invented trace bytes; not a guest observation")
        sample.last_pin = f.write(
            sample.root / "receipt.json",
            f.pack(
                {
                    **sample.last,
                    **headers,
                    "repair_checkpoint_sha256": sample.checkpoint_pin,
                    "isolation": {
                        "kind": "disposable_windows_guest",
                        "network_disabled": True,
                        "trace_sha256": trace_pin,
                    },
                }
            ),
        )
        self.expect(
            sample.cli("verify", audit=True, extra=("--guest-opt-in",)),
            3,
            "missing_prerequisites",
        )
        trace.write_bytes(b"different invented bytes")
        self.expect(
            sample.cli(
                "verify", audit=True, extra=("--guest-opt-in", "--trace", str(trace))
            ),
            2,
            "trace_digest",
        )
