import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from fixture_cases import MARKER, SCENARIOS, build, run, sha, write

D = Path(__file__).resolve().parent


class CollectorTests(unittest.TestCase):
    def setUp(self) -> None:
        directory = tempfile.TemporaryDirectory(prefix=MARKER)
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)

    def test_end_to_end_entry_point_and_pinned_verifier(self) -> None:
        result = run(D / "fixture_cases.py")
        self.assertEqual((result.returncode, result.stderr), (0, b""))
        report = json.loads(result.stdout)
        self.assertEqual(
            (report["mode"], report["private_cases_evaluated"]), ("synthetic", 0)
        )
        self.assertEqual([row["scenario"] for row in report["cases"]], list(SCENARIOS))
        for case, observed in zip(SCENARIOS, report["cases"], strict=True):
            expected = (
                "reboot_pending"
                if case == "reboot_required"
                else "observations_consistent"
            )
            expected_exit = {"cancel": 17, "tampered": None, "reboot_required": 19}.get(
                case, 0
            )
            self.assertEqual(
                observed,
                dict(
                    scenario=case,
                    verdict=expected,
                    child_exit=expected_exit,
                    begin=0,
                    finish=0,
                    verifier=0,
                ),
            )

    def test_observes_sentinel_deletion_and_substitution_despite_exit_zero(
        self,
    ) -> None:
        for name, delete in (
            ("shared.inert", True),
            ("user.inert", False),
            ("shared.inert", False),
            ("user.inert", True),
        ):
            with self.subTest(name=name, delete=delete):
                case = build(self.root / f"case-{name}-{delete}", "uninstall")
                self.assertEqual(case.begin().returncode, 0)
                event = case.action()
                self.assertEqual(event["exit_code"], 0)
                path = case.root / name
                changed = b"fixture change " + MARKER.encode()
                if delete:
                    path.unlink()
                else:
                    path.write_bytes(changed)
                finished = case.finish(event)
                self.assertEqual((finished.returncode, finished.stderr), (0, b""))
                key = "shared_runtime" if name == "shared.inert" else "user_data"
                self.assertEqual(
                    json.loads(finished.stdout)["after"]["protected"][key],
                    None if delete else sha(changed),
                )
                output = case.verify(finished.stdout)
                self.assertEqual(
                    (output.returncode, output.stdout, output.stderr),
                    (2, b"", b"Setup evidence refused: protected_changed.\n"),
                )

    def test_mixed_before_and_process_from_other_run(self) -> None:
        first, second = (build(self.root / name, "cancel") for name in ("one", "two"))
        self.assertEqual(first.begin().returncode, 0)
        self.assertEqual(second.begin().returncode, 0)
        event = first.action()
        result = second.finish(event)
        self.assertEqual(
            (result.returncode, result.stdout, result.stderr),
            (2, b"", b"Collection refused: run_binding.\n"),
        )
        result = second.finish(
            dict(event, case_id=second.case_id, run_id=second.run_id)
        )
        self.assertEqual((result.returncode, result.stdout), (2, b""))
        foreign = first.before.read_bytes()
        second.before.write_bytes(foreign)
        result = second.finish(
            dict(event, case_id=second.case_id, run_id=second.run_id)
        )
        self.assertEqual(
            (result.returncode, result.stdout, result.stderr),
            (2, b"", b"Collection refused: run_binding.\n"),
        )

    def test_finish_requires_before_checkpoint(self) -> None:
        case = build(self.root / "cancel", "cancel")
        self.assertEqual(case.begin().returncode, 0)
        event = case.action()
        result = case.finish(event, with_before=False)
        self.assertEqual((result.returncode, result.stderr), (3, b""))
        self.assertEqual(
            json.loads(result.stdout),
            dict(
                status="not_evaluated",
                cases_evaluated=0,
                reason="missing_inputs",
                missing=["before", "before_sha256"],
            ),
        )

    def test_onboarding_cancel_cannot_be_relabelled_uac(self) -> None:
        case = build(self.root / "cancel", "cancel")
        self.assertEqual(case.begin().returncode, 0)
        event = case.action()
        self.assertEqual(event["exit_code"], 17)
        # Keep the actual image and exit; change only the unsupported label.
        for changed in (
            dict(event, stage="uac_denied"),
            dict(event, elevation_witness="operator_denied"),
        ):
            result = case.finish(changed)
            self.assertEqual(
                (result.returncode, result.stdout, result.stderr),
                (2, b"", b"Collection refused: process_conflict.\n"),
            )

    def test_witnessed_unwitnessed_and_unknown_no_launch_are_non_passes(self) -> None:
        case = build(self.root / "cancel", "cancel")
        self.assertEqual(case.begin().returncode, 0)
        event = case.action()
        for stage, witness, reason in (
            ("uac_denied", "operator_denied", "uac_denial_not_in_v1"),
            ("uac_denied", "not_observed", "uac_denial_not_established"),
            ("launch_unknown", "not_observed", "launch_outcome_inconclusive"),
        ):
            # Inert scenario inputs only: this does not exercise secure desktop.
            result = case.finish(
                dict(
                    event,
                    stage=stage,
                    elevation_witness=witness,
                    image_sha256=None,
                    exit_code=None,
                )
            )
            self.assertEqual((result.returncode, result.stderr), (3, b""))
            self.assertEqual(
                json.loads(result.stdout),
                dict(status="not_evaluated", cases_evaluated=0, reason=reason),
            )

    def test_changed_boot_keeps_requested_observed_and_pending_separate(self) -> None:
        case = build(self.root / "reboot", "reboot_required")
        self.assertEqual(case.begin().returncode, 0)
        result = case.finish(case.action(), reboot=True)
        self.assertEqual((result.returncode, result.stderr), (3, b""))
        self.assertEqual(
            json.loads(result.stdout),
            dict(
                status="not_evaluated",
                cases_evaluated=0,
                reason="reboot_outside_v1",
                reboot_requested=True,
                reboot_observed=True,
                post_reboot_checks_pending=True,
            ),
        )

    def test_wrong_plan_hash_stops_without_opening_scope(self) -> None:
        case = build(self.root / "cancel", "cancel")
        args = case.collector("begin")
        case.plan.write_bytes(case.plan.read_bytes() + b" ")
        self.assertEqual(args[args.index("--plan-sha256") + 1], case.plan_pin)
        result = run(D / "collect.py", *args)
        self.assertEqual(
            (result.returncode, result.stdout, result.stderr),
            (2, b"", b"Collection refused: plan_digest.\n"),
        )

    def test_missing_pre_run_inputs_never_probe_root_or_media(self) -> None:
        program = r"""
import os, runpy, sys
from pathlib import Path
original = Path.lstat
def guarded_lstat(self, *args, **kwargs):
    if 'INVENTED_PRIVATE_MARKER_17' in str(self):
        raise AssertionError('read before preflight')
    return original(self, *args, **kwargs)
Path.lstat = guarded_lstat
def deny(event, args):
    if event == 'open' and (args[2] & (os.O_WRONLY | os.O_RDWR | os.O_CREAT | os.O_TRUNC)
                            or 'INVENTED_PRIVATE_MARKER_17' in str(args[0])):
        raise AssertionError('file access before preflight')
    if event.startswith('socket.') or event in ('subprocess.Popen', 'os.system', 'os.mkdir'):
        raise AssertionError('unexpected side effect')
sys.argv = sys.argv[1:]
sys.addaudithook(deny)
runpy.run_path(sys.argv[0], run_name='__main__')
"""
        out = subprocess.run(
            [
                sys.executable,
                "-I",
                "-B",
                "-c",
                program,
                str(D / "collect.py"),
                "begin",
                "--root",
                str(self.root),
                "--candidate",
                str(self.root / "candidate"),
            ],
            capture_output=True,
            timeout=20,
            check=False,
        )
        self.assertEqual((out.returncode, out.stderr), (3, b""))
        self.assertEqual(json.loads(out.stdout)["reason"], "missing_prerequisites")
        self.assertNotIn(MARKER.encode(), out.stdout)

    def test_unexpected_empty_file_is_observed_as_scope_residue(self) -> None:
        case = build(self.root / "cancel", "cancel")
        self.assertEqual(case.begin().returncode, 0)
        event = case.action()
        (case.root / "owned").mkdir()
        (case.root / "owned" / (MARKER + ".txt")).touch()
        result = case.finish(event)
        self.assertEqual(result.returncode, 0)
        refused = case.verify(result.stdout)
        self.assertEqual(
            (refused.returncode, refused.stdout, refused.stderr),
            (2, b"", b"Setup evidence refused: cancel_state.\n"),
        )

    def test_private_mode_cannot_be_selected_without_guest_opt_in(self) -> None:
        case = build(self.root / "cancel", "cancel")
        plan = json.loads(case.plan.read_bytes())
        plan["mode"] = "observed_private"
        case.plan_pin = write(case.plan, plan)
        result = case.begin()
        self.assertEqual(
            (result.returncode, result.stdout, result.stderr),
            (2, b"", b"Collection refused: guest_opt_in.\n"),
        )

    def test_missing_prerequisites_stop_before_read(self) -> None:
        result = subprocess.run(
            [
                sys.executable,
                "-I",
                "-B",
                str(D / "collect.py"),
                "begin",
                "--root",
                "INVENTED_SECRET_MARKER",
            ],
            capture_output=True,
            timeout=20,
        )
        self.assertEqual((result.returncode, result.stderr), (3, b""))
        self.assertNotIn(b"INVENTED_SECRET_MARKER", result.stdout)
        report = json.loads(result.stdout)
        self.assertEqual(report["status"], "not_evaluated")
        self.assertEqual(report["cases_evaluated"], 0)
        self.assertEqual(
            set(report["missing"]),
            {
                "plan",
                "plan_sha256",
                "candidate_sha256",
                "case_id",
                "run_id",
                "scenario",
            },
        )
