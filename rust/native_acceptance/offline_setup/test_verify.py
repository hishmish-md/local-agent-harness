from hashlib import sha256
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from fixtures import SCENARIOS, build

CLI = Path(__file__).with_name("verify.py")
MARKER = "SYNTHETIC_PRIVATE_MARKER_SETUP_16"


class SetupTests(unittest.TestCase):
    def setUp(self) -> None:
        temp = tempfile.TemporaryDirectory(prefix=MARKER)
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)

    def invoke(
        self, args: list[str], *, guarded: bool = False
    ) -> subprocess.CompletedProcess[bytes]:
        cmd = [sys.executable, "-I", "-B"] + (["-c", AUDIT] if guarded else [])
        result = subprocess.run(
            cmd + [str(CLI), *args],
            capture_output=True,
            check=False,
            timeout=15,
            env=dict(os.environ, PRIVATE_MARKER=MARKER),
        )
        self.assertNotIn(MARKER.encode(), result.stdout + result.stderr)
        return result

    def refuse(self, args: list[str], category: str) -> None:
        result = self.invoke(args, guarded=True)
        self.assertEqual(
            (result.returncode, result.stdout, result.stderr),
            (2, b"", f"Setup evidence refused: {category}.\n".encode()),
        )

    def test_six_synthetic_cases(self) -> None:
        for scenario in SCENARIOS:
            with self.subTest(scenario=scenario):
                f = build(self.root / scenario, scenario)
                args = f.arguments()
                out = self.invoke(args)
                self.assertEqual((out.returncode, out.stderr), (0, b""))
                self.assertEqual(
                    json.loads(out.stdout),
                    {
                        "schema_version": 1,
                        "scenario": scenario,
                        "mode": "synthetic",
                        "package_accepted": False,
                        "verdict": "reboot_pending"
                        if scenario == "reboot_required"
                        else "observations_consistent",
                    },
                )
                self.assertEqual(self.invoke(args, guarded=True).stdout, out.stdout)

    def test_uninstall_zero_but_deleted_or_changed_sentinel(self) -> None:
        for i, key in enumerate(("shared_runtime", "user_data")):
            for delete in (False, True):
                with self.subTest(key=key, delete=delete):
                    f = build(self.root / f"sentinel-{i}-{delete}", "uninstall")
                    if delete:
                        f.evidence["after"]["protected"][key] = None
                    else:
                        f.evidence["after"]["protected"][key] = "0" * 64
                    self.refuse(f.arguments(), "protected_changed")

    def test_stale_run_even_when_evidence_rehashed(self) -> None:
        f = build(self.root / "fresh", "fresh")
        f.evidence["run_id"] = "c" * 32
        self.refuse(f.arguments(), "run_binding")

    def test_altered_observations_original_pin(self) -> None:
        f = build(self.root / "fresh", "fresh")
        args = f.arguments()
        p = f.root / "observations.json"
        p.write_bytes(p.read_bytes() + b" ")
        self.refuse(args, "evidence_digest")

    def test_substituted_candidate(self) -> None:
        f = build(self.root / "fresh", "fresh")
        args = f.arguments()
        p = f.root / "candidate.inert"
        p.write_bytes(b"x" + p.read_bytes()[1:])
        self.refuse(args, "candidate_digest")

    def test_exit_zero_without_launch(self) -> None:
        f = build(self.root / "fresh", "fresh")
        f.evidence["after"]["launch"] = None
        self.refuse(f.arguments(), "fresh_state")

    def test_cancel_left_partial_files(self) -> None:
        f = build(self.root / "cancel", "cancel")
        f.evidence["after"]["owned"]["app"] = f.plan["owned"]["app"]
        self.refuse(f.arguments(), "cancel_state")

    def test_verified_approved_media_cannot_stand_for_tampered_copy(self) -> None:
        f = build(self.root / "tampered", "tampered")
        args = f.arguments()
        args[args.index("--media") + 1] = str(f.root / "candidate.inert")
        self.refuse(args, "media_digest")

    def test_tampered_media_started_is_not_preflight_refusal(self) -> None:
        f = build(self.root / "tampered", "tampered")
        f.evidence["process"].update(started=True, exit_code=0)
        self.refuse(f.arguments(), "process_outcome")

    def test_pending_restart_did_restart_or_claim_success(self) -> None:
        for i, patch in enumerate(({"auto_reboot": True}, {"result": "completed"})):
            f = build(self.root / str(i), "reboot_required")
            f.evidence["process"].update(patch)
            self.refuse(f.arguments(), "process_outcome")
        f = build(self.root / "boot", "reboot_required")
        f.evidence["after"]["boot_id"] = "c" * 32
        self.refuse(f.arguments(), "boot_changed")

    def test_repair_must_start_damaged(self) -> None:
        f = build(self.root / "repair", "repair")
        f.evidence["before"]["owned"] = f.plan["owned"]
        self.refuse(f.arguments(), "repair_state")

    def test_private_mode_not_promoted_by_relabel(self) -> None:
        f = build(self.root / "fresh", "fresh")
        f.evidence["mode"] = "observed_private"
        self.refuse(f.arguments(), "run_binding")
        f.plan["mode"] = "observed_private"
        self.refuse(f.arguments(), "isolation")

    def test_bad_input_has_no_private_echo(self) -> None:
        f = build(self.root / "fresh", "fresh")
        self.refuse(f.arguments() + ["--" + MARKER], "arguments")
        f.evidence["process"]["result"] = {"raw_private_status": MARKER}
        self.refuse(f.arguments(), "schema")

    def test_duplicate_key_despite_fresh_digest(self) -> None:
        f = build(self.root / "fresh", "fresh")
        args = f.arguments()
        p = f.root / "observations.json"
        raw = b'{"schema_version": 1,' + p.read_bytes()[1:]
        p.write_bytes(raw)
        args[args.index("--evidence-sha256") + 1] = sha256(raw).hexdigest()
        self.refuse(args, "schema")

    def test_expected_plan_pin_is_external(self) -> None:
        f = build(self.root / "fresh", "fresh")
        args = f.arguments()
        path = f.root / "plan.json"
        path.write_bytes(path.read_bytes() + b" ")
        self.refuse(args, "plan_digest")

    def test_plan_cannot_repin_candidate(self) -> None:
        f = build(self.root / "fresh", "fresh")
        different = b"different inert Setup"
        (f.root / "candidate.inert").write_bytes(different)
        f.plan["candidate_sha256"] = f.plan["media_sha256"] = sha256(
            different
        ).hexdigest()
        f.evidence["process"]["media_sha256"] = f.evidence["process"][
            "image_sha256"
        ] = sha256(different).hexdigest()
        self.refuse(f.arguments(), "candidate_binding")

    def test_run_id_not_taken_from_consistent_old_plan_and_evidence(self) -> None:
        f = build(self.root / "fresh", "fresh")
        args = f.arguments()
        args[args.index("--run-id") + 1] = "c" * 32
        self.refuse(args, "run_binding")

    def test_missing_or_out_of_order_snapshot(self) -> None:
        f = build(self.root / "fresh", "fresh")
        f.evidence["after"]["order"] = True
        self.refuse(f.arguments(), "order")
        del f.evidence["after"]
        self.refuse(f.arguments(), "schema")

    def test_uninstall_refuses_wrong_process_image_despite_exit_zero(self) -> None:
        f = build(self.root / "uninstall", "uninstall")
        f.evidence["process"]["image_sha256"] = f.plan["candidate_sha256"]
        self.refuse(f.arguments(), "process_image")

    def test_tampered_media_refusal_with_scoped_residue(self) -> None:
        f = build(self.root / "tampered", "tampered")
        f.evidence["after"]["scope_sha256"] = "c" * 64
        self.refuse(f.arguments(), "tampered_state")

    def test_fresh_matching_exe_but_wrong_installed_scope(self) -> None:
        f = build(self.root / "fresh", "fresh")
        f.evidence["after"]["scope_sha256"] = "c" * 64
        self.refuse(f.arguments(), "fresh_state")

    def test_private_schema_requires_retained_trace_and_no_network_attempts(
        self,
    ) -> None:
        # Test the private input schema with inert bytes, not a guest observation.
        f = build(self.root / "private-shape-fixture", "fresh")
        trace = self.root / "inert-trace"
        trace.write_bytes(b"inert network trace sample")
        f.plan["mode"] = f.evidence["mode"] = "observed_private"
        f.evidence["isolation"] = dict(
            kind="disposable_windows_guest",
            network_disabled=True,
            network_attempts=0,
            trace_sha256=sha256(trace.read_bytes()).hexdigest(),
        )
        args = f.arguments()
        self.refuse(args, "isolation")
        args += ["--trace", str(trace)]
        observed = self.invoke(args, guarded=True)
        self.assertEqual((observed.returncode, observed.stderr), (0, b""))
        self.assertEqual(
            json.loads(observed.stdout),
            {
                "schema_version": 1,
                "scenario": "fresh",
                "mode": "observed_private",
                "package_accepted": False,
                "verdict": "observations_consistent",
            },
        )
        trace.write_bytes(b"changed bytes")
        self.refuse(args, "trace_digest")
        f.evidence["isolation"]["network_attempts"] = 1
        self.refuse(f.arguments() + ["--trace", str(trace)], "isolation")


AUDIT = r"""
import os, runpy, sys

def deny(event, args):
    if event == 'open' and args[2] & (os.O_WRONLY | os.O_RDWR | os.O_CREAT | os.O_TRUNC | os.O_APPEND):
        raise AssertionError('write attempted')
    if event.startswith('socket.') or event in ('subprocess.Popen', 'os.system', 'os.remove', 'os.rename', 'os.mkdir', 'os.rmdir', 'os.putenv'):
        raise AssertionError('side effect attempted')

sys.argv = sys.argv[1:]
sys.addaudithook(deny)
runpy.run_path(sys.argv[0], run_name='__main__')
"""
