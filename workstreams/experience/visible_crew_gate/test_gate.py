import copy
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from typing import Any

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
RAW = HERE.parent / "rust_receipt_replay/fixtures/four_seat.v1.tsv"
MODULE = "workstreams.experience.visible_crew_gate"


class CliTests(unittest.TestCase):
    def setUp(self) -> None:
        self.policy = self.fixture("policy")
        self.canonical = self.fixture("canonical")
        self.candidate = self.fixture("candidate")

    def fixture(self, name: str) -> Any:
        return json.loads((HERE / "fixtures" / f"{name}.json").read_bytes())

    def call(self, args: list[str]) -> tuple[int, dict[str, Any]]:
        out = subprocess.run(
            [sys.executable, "-B", "-m", MODULE, *args],
            cwd=ROOT,
            capture_output=True,
            timeout=150,
        )
        self.assertEqual(out.stderr, b"")
        return out.returncode, json.loads(out.stdout)

    def check(
        self,
        *,
        raw: bool = False,
        missing: bool = False,
        replacement: bytes | None = None,
    ) -> tuple[int, dict[str, Any]]:
        with tempfile.TemporaryDirectory() as directory:
            files = [Path(directory) / f"{i}.json" for i in range(3)]
            for path, value in zip(
                files, (self.policy, self.canonical, self.candidate)
            ):
                path.write_text(json.dumps(value), encoding="ascii")
            args = [str(files[0]), str(files[1]), "-" if missing else str(files[2])]
            if raw:
                # The collected bytes are pinned exactly; normalize the shared fixture
                # to its original LF capture if Git checked it out with CRLF.
                bound = Path(directory) / "raw.tsv"
                bound.write_bytes(RAW.read_bytes().replace(b"\r\n", b"\n"))
                other = Path(directory) / "candidate.tsv"
                if replacement is not None:
                    other.write_bytes(replacement)
                args.extend(
                    [
                        "--raw",
                        str(bound),
                        str(other if replacement is not None else bound),
                    ]
                )
            return self.call(args)

    def test_supported_label_evidence_does_not_invent_raw_events(self) -> None:
        code, report = self.check()
        self.assertEqual(code, 3)
        for criterion in (
            "identity",
            "visible_surface",
            "seat_isolation",
            "timed_no_confirmation",
            "persisted_reopen",
        ):
            self.assertEqual(report["paired"][criterion], "pass")
        for criterion in (
            "raw_replay",
            "stale_ack_attempt",
            "confirmed_before_loss",
            "native_observations",
            "physical_input",
        ):
            self.assertEqual(report["paired"][criterion], "not_observable")

    def test_hash_identical_build_and_capture_substitution(self) -> None:
        original = copy.deepcopy(self.candidate)
        for field, wrong in [
            ("package_sha256", "c" * 64),
            ("package_sha256", self.canonical["package_sha256"]),
            ("capture_id", self.canonical["capture_id"]),
            ("role", "canonical"),
        ]:
            with self.subTest(field=field, wrong=wrong):
                self.candidate = {**original, field: wrong}
                code, report = self.check()
                self.assertEqual((code, report["paired"]["identity"]), (1, "fail"))
        self.candidate = original
        self.policy["candidate_sha256"] = self.policy["canonical_sha256"]
        self.assertEqual(self.check()[0], 1)

    def test_cross_seat_mutation_and_unapproved_shared_delta(self) -> None:
        base = copy.deepcopy(self.candidate)
        for edit in ("private_sha256", "run", "shared_update", "selected"):
            with self.subTest(edit=edit):
                self.candidate = copy.deepcopy(base)
                change = self.candidate["transitions"][1]
                if edit == "shared_update":
                    change[edit] = None
                elif edit == "selected":
                    change["after"][edit] = "seat-d"
                else:
                    change["after"]["histories"]["seat-a"][edit] = (
                        "a" if edit == "run" else "9" * 64
                    )
                code, report = self.check()
                self.assertEqual(
                    (code, report["paired"]["seat_isolation"]), (1, "fail")
                )

    def test_missing_candidate_never_passes_and_missing_slots_are_independent(
        self,
    ) -> None:
        code, report = self.check(missing=True)
        self.assertEqual(code, 3)
        self.assertTrue(all(x == "not_observable" for x in report["paired"].values()))
        self.candidate["timed"] = self.candidate["reopened"] = self.candidate[
            "landmarks"
        ] = None
        code, report = self.check()
        self.assertEqual(code, 3)
        self.assertEqual(report["paired"]["seat_isolation"], "pass")
        self.assertEqual(report["paired"]["timed_no_confirmation"], "not_observable")
        self.assertEqual(report["paired"]["persisted_reopen"], "not_observable")
        self.assertEqual(report["paired"]["visible_surface"], "not_observable")

    def test_diagnostic_surface_and_wrong_order_do_not_pass(self) -> None:
        self.candidate["surface"] = "diagnostic"
        self.assertEqual(self.check()[1]["paired"]["visible_surface"], "fail")
        self.candidate["surface"] = "build23_crew"
        self.candidate["landmarks"].reverse()
        self.assertEqual(self.check()[1]["paired"]["visible_surface"], "fail")

    def test_sample_cannot_be_promoted_and_timed_demo_cannot_be_reopen(self) -> None:
        self.candidate["input_origin"] = "physical_input"
        self.assertEqual(self.check()[0], 2)
        self.candidate["input_origin"] = "programmatic_command"
        self.policy["mode"] = "native"
        self.assertEqual(self.check()[1]["paired"]["identity"], "fail")
        self.policy["mode"] = "synthetic"
        self.candidate["reopened"]["source"] = "timed_observation"
        self.assertEqual(self.check()[0], 2)
        self.candidate["reopened"]["source"] = "saved_file_reopen"
        self.candidate["reopened"]["reader"] = self.candidate["reopened"]["writer"]
        self.assertEqual(self.check()[1]["paired"]["persisted_reopen"], "fail")

    def test_malformed_origin_and_input_redaction(self) -> None:
        secret = "invented-do-not-echo"
        self.candidate["input_origin"] = secret
        self.assertEqual(self.check(), (2, {"status": "invalid_input"}))
        self.assertEqual(self.call([secret]), (2, {"status": "invalid_input"}))

    def test_duplicate_fields_invalid_utf8_and_noninteger_clock(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            file = Path(directory) / "redacted.json"
            base = (HERE / "fixtures/candidate.json").read_bytes()
            args = [
                str(HERE / "fixtures/policy.json"),
                str(HERE / "fixtures/canonical.json"),
                str(file),
            ]
            for invalid in (
                base.replace(b"{", b'{"role":"synthetic-marker",', 1),
                b"\xff",
                b"x" * 65537,
            ):
                file.write_bytes(invalid)
                self.assertEqual(self.call(args), (2, {"status": "invalid_input"}))
        for invalid_time in (True, -1, 0.0, float("nan")):
            self.candidate["transitions"][0]["before"]["at_ms"] = invalid_time
            self.assertEqual(self.check(), (2, {"status": "invalid_input"}))

    def test_short_wait_reversed_loss_and_reopen_hash_are_separate_failures(
        self,
    ) -> None:
        self.candidate["timed"]["through_ms"] = (
            self.candidate["timed"]["requested_ms"] + 1999
        )
        self.candidate["confirmed_loss"]["loss_ms"] = self.candidate["confirmed_loss"][
            "ack_ms"
        ]
        self.candidate["reopened"]["reopened_sha256"] = "0" * 64
        code, report = self.check()
        self.assertEqual(code, 1)
        for key in (
            "timed_no_confirmation",
            "confirmed_before_loss",
            "persisted_reopen",
        ):
            self.assertEqual(report["paired"][key], "fail")
        self.assertEqual(report["paired"]["stale_ack_attempt"], "not_observable")

    @unittest.skipUnless(
        os.environ.get("VISIBLE_CREW_RAW_TESTS") == "1",
        "requires explicitly provisioned offline Cargo",
    )
    def test_verified_raw_covers_ordered_cases_but_not_physical_input(self) -> None:
        code, report = self.check(raw=True)
        self.assertEqual(code, 0)
        for key in ("raw_replay", "stale_ack_attempt", "confirmed_before_loss"):
            self.assertEqual(report["paired"][key], "pass")
        self.assertEqual(report["paired"]["native_observations"], "not_observable")
        self.assertEqual(report["paired"]["physical_input"], "not_observable")
        self.candidate["stale_ack"]["ack_seq"] = 7
        self.candidate["confirmed_loss"]["loss_seq"] = 13
        code, report = self.check(raw=True)
        self.assertEqual(code, 1)
        self.assertEqual(report["paired"]["raw_replay"], "pass")
        self.assertEqual(report["paired"]["stale_ack_attempt"], "fail")
        self.assertEqual(report["paired"]["confirmed_before_loss"], "fail")

    @unittest.skipUnless(
        os.environ.get("VISIBLE_CREW_RAW_TESTS") == "1",
        "requires explicitly provisioned offline Cargo",
    )
    def test_raw_digest_and_projected_match_cannot_substitute_for_an_attempt(
        self,
    ) -> None:
        original = RAW.read_bytes().replace(b"\r\n", b"\n")
        old = b"19\tseat-c\trun-c\thalt_acknowledged\tolder\t2\n"
        self.assertEqual(original.count(old), 1)
        changed = original.replace(old, b"19\tseat-c\trun-c\treconnected\n")
        code, report = self.check(raw=True, replacement=changed)
        self.assertEqual((code, report["paired"]["raw_replay"]), (1, "fail"))
        self.candidate["raw_sha256"] = hashlib.sha256(changed).hexdigest()
        code, report = self.check(raw=True, replacement=changed)
        self.assertEqual(code, 1)
        self.assertEqual(report["paired"]["raw_replay"], "pass")
        self.assertEqual(report["paired"]["stale_ack_attempt"], "fail")
        self.assertEqual(report["paired"]["confirmed_before_loss"], "pass")


if __name__ == "__main__":
    unittest.main()
