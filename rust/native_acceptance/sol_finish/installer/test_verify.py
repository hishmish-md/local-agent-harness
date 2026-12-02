import argparse
from copy import deepcopy
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from rust.native_acceptance.offline_setup import fixtures as setup_fixture
from rust.native_acceptance.offline_setup import verify as v
from rust.native_acceptance.offline_lifecycle import runner as life
from rust.native_acceptance.sol_finish.installer import fixtures as f
from rust.native_acceptance.sol_finish.installer import verify
from rust.native_acceptance.upgrade_compat import fixtures as upgrade_fixture

MODULE = "rust.native_acceptance.sol_finish.installer.verify"


class CliTests(unittest.TestCase):
    def test_no_evidence_is_not_evaluated(self) -> None:
        result = subprocess.run(
            [sys.executable, "-B", "-m", MODULE], capture_output=True, check=False
        )
        self.assertEqual((result.returncode, result.stderr), (3, b""))
        self.assertEqual(json.loads(result.stdout)["verdict"], "not_evaluated")

    def test_self_test_is_nonmutating_and_refusal_does_not_echo(self) -> None:
        result = subprocess.run(
            [sys.executable, "-B", "-c", upgrade_fixture.AUDIT, MODULE, "--self-test"],
            capture_output=True,
            check=False,
        )
        self.assertEqual((result.returncode, result.stderr), (0, b""))
        self.assertEqual(json.loads(result.stdout)["refusal_controls"], 6)
        unknown = subprocess.run(
            [sys.executable, "-B", "-m", MODULE, "--invented-secret"],
            capture_output=True,
            check=False,
        )
        self.assertEqual(
            (unknown.returncode, unknown.stdout, unknown.stderr),
            (2, b'{"reason":"arguments","verdict":"refused"}\n', b""),
        )


class Bundle:
    def __init__(
        self,
        root: Path,
        scenario: str,
        inputs: object,
        *,
        mode: str = f.MODE,
        case: str = f.CASE,
        run: str = f.RUN,
    ) -> None:
        self.root = root
        self.mode = mode
        self.header = dict(
            schema_version=1, mode=mode, scenario=scenario, case_id=case, run_id=run
        )
        self.plan = f.write(root, "plan.json", dict(self.header, inputs=inputs))
        self.args = argparse.Namespace(
            root=str(root),
            plan_sha256=self.plan,
            guest_opt_in=mode == "observed_private",
            preflight=False,
            before_sha256=None,
            approval_sha256=None,
            observation_sha256=None,
            repair_sha256=None,
        )

    def observe(self, result: object, **overrides: object) -> None:
        outer: dict[str, object] = dict(
            self.header,
            plan_sha256=self.plan,
            before_sha256=self.args.before_sha256,
            result_sha256=f.write(self.root, "result.json", result),
            isolation_sha256=None,
            network_disabled=None,
            network_attempts=None,
        )
        outer.update(overrides)
        self.args.observation_sha256 = f.write(self.root, "observation.json", outer)

    def check(self) -> dict[str, object]:
        before = life.tree(self.root)
        try:
            return verify.evaluate(self.args, mode=self.mode)
        finally:
            if life.tree(self.root) != before:
                raise AssertionError("verifier changed the bundle")


def setup(root: Path, scenario: str) -> tuple[Bundle, dict[str, object]]:
    upstream = setup_fixture.build(
        root, "fresh" if scenario == "uac_denied" else scenario
    )
    # Preserve exact byte pins while populating the Stage 3 fixed filenames.
    (root / "candidate.inert").rename(root / "current.setup")
    (root / "tampered.inert").rename(root / "altered.setup")
    if scenario == "uac_denied":
        upstream.plan["run_id"] = f.RUN
    upstream_plan = f.write(root, "upstream-plan.json", upstream.plan)
    upstream.evidence["plan_sha256"] = upstream_plan
    run: str = upstream.plan["run_id"]
    case = Bundle(
        root,
        scenario,
        dict(
            upstream_plan_sha256=upstream_plan,
            layout_sha256=f.BEFORE,
            candidate_sha256=upstream.plan["candidate_sha256"],
        ),
        run=run,
    )
    case.args.before_sha256 = f.write(
        root,
        "before.json",
        dict(
            schema_version=1,
            mode=f.MODE,
            binding=dict(
                case_id=f.CASE,
                run_id=run,
                scenario=upstream.plan["scenario"],
                plan_sha256=upstream_plan,
                layout_sha256=f.BEFORE,
            ),
            media_sha256=upstream.plan["media_sha256"],
            root_id=f.PLAN,
            before=upstream.evidence["before"],
        ),
    )
    return case, f.uac_result(
        upstream.evidence["before"], case.args.before_sha256
    ) if scenario == "uac_denied" else upstream.evidence


class CompositionTests(unittest.TestCase):
    def test_private_schema_needs_isolation_pin_and_opt_in(self) -> None:
        # Inert files deliberately shaped like a private bundle, not guest evidence.
        with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as tmp:
            root = Path(tmp)
            case = Bundle(
                root, "rollback", f.rollback_inputs(), mode="observed_private"
            )
            case.args.approval_sha256 = f.write(
                root,
                "rollback-approval.json",
                dict(f.approval(case.plan), mode=case.mode),
            )
            case.args.before_sha256 = f.write(
                root,
                "before.json",
                dict(
                    schema_version=1,
                    mode=case.mode,
                    plan_sha256=case.plan,
                    case_id=f.CASE,
                    run_id=f.RUN,
                    state=f.rollback_state(1),
                ),
            )
            for name, content in (
                ("prior.setup", f.PRIOR_MEDIA),
                ("current.setup", f.CURRENT_MEDIA),
                ("prior.sums", f.sums(f.PRIOR_FILES)),
                ("current.sums", f.sums(f.CURRENT_FILES)),
            ):
                (root / name).write_bytes(content)
            result = f.rollback_result()
            case.observe(result)
            with self.assertRaises(FileNotFoundError):
                case.check()
            trace = b"inert, not a real isolation trace"
            (root / "isolation.trace").write_bytes(trace)
            case.observe(
                result,
                isolation_sha256="0" * 64,
                network_disabled=True,
                network_attempts=0,
            )
            with self.assertRaisesRegex(v.Refusal, "^isolation_digest$"):
                case.check()
            case.observe(
                result,
                isolation_sha256=f.digest(trace),
                network_disabled=True,
                network_attempts=False,
            )
            with self.assertRaisesRegex(v.Refusal, "^isolation_binding$"):
                case.check()
            case.observe(
                result,
                isolation_sha256=f.digest(trace),
                network_disabled=True,
                network_attempts=0,
            )
            argv = [
                sys.executable,
                "-B",
                "-c",
                upgrade_fixture.AUDIT,
                MODULE,
                "--root",
                str(root),
                "--plan-sha256",
                case.plan,
                "--before-sha256",
                case.args.before_sha256,
                "--approval-sha256",
                case.args.approval_sha256,
                "--observation-sha256",
                case.args.observation_sha256,
            ]
            absent = subprocess.run(argv, capture_output=True, check=False)
            self.assertEqual((absent.returncode, absent.stderr), (3, b""))
            bound = subprocess.run(
                [*argv, "--guest-opt-in"], capture_output=True, check=False
            )
            self.assertEqual((bound.returncode, bound.stderr), (0, b""))
            report = json.loads(bound.stdout)
            self.assertEqual(report["actual_guest"], "not_attested")
            self.assertIs(report["package_accepted"], False)

    def test_five_setup_outcomes_and_verified_pending_state(self) -> None:
        with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as tmp:
            for scenario in (
                "fresh",
                "repair",
                "cancel",
                "tampered",
                "reboot_required",
            ):
                with self.subTest(scenario=scenario):
                    case, result = setup(Path(tmp) / scenario, scenario)
                    case.args.preflight = True
                    self.assertEqual(case.check()["verdict"], "preflight_consistent")
                    case.args.preflight = False
                    case.observe(result)
                    expected = (
                        "reboot_pending"
                        if scenario == "reboot_required"
                        else "setup_observations_consistent"
                    )
                    self.assertEqual(case.check()["verdict"], expected)

    def test_mixed_case_and_stale_bytes_despite_exit_zero(self) -> None:
        with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as tmp:
            case, result = setup(Path(tmp) / "fresh", "fresh")
            case.observe(result, run_id="9" * 32)
            with self.assertRaisesRegex(v.Refusal, "^observation_binding$"):
                case.check()
            wrong = deepcopy(result)
            after = wrong["after"]
            assert isinstance(after, dict)
            after["owned"]["obsolete"] = f.PLAN
            case.observe(wrong)
            with self.assertRaisesRegex(v.Refusal, "^fresh_state$"):
                case.check()

    def test_uac_requires_real_witness_and_unchanged_state(self) -> None:
        with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as tmp:
            case, result = setup(Path(tmp) / "uac", "uac_denied")
            case.observe(result)
            self.assertEqual(
                case.check()["verdict"],
                "uac_denial_witness_consistent_outside_setup_v1",
            )
            event, after = result["event"], result["after"]
            assert isinstance(event, dict) and isinstance(after, dict)
            for change, reason in (
                ({"launch": {}}, "uac_conflict"),
                ({"stage": "onboarding_cancelled"}, "uac_conflict"),
            ):
                case.observe(dict(result, event={**event, **change}))
                with self.assertRaisesRegex(v.Refusal, f"^{reason}$"):
                    case.check()
            case.observe(
                dict(result, event=dict(event, elevation_witness="not_observed"))
            )
            with self.assertRaises(FileNotFoundError):
                case.check()
            case.observe(dict(result, after=dict(after, registered=True)))
            with self.assertRaisesRegex(v.Refusal, "^uac_state_changed$"):
                case.check()

    def test_settings_cannot_be_a_direct_or_cancel_control(self) -> None:
        with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as tmp:
            case = Bundle(
                Path(tmp),
                "settings_removal",
                dict(settings_revision=verify.SETTINGS, nonce=f.RUN),
            )
            report = f.settings_report()
            case.observe(report)
            self.assertEqual(
                case.check()["verdict"], "settings_fixture_observations_consistent"
            )
            for mutation in (dict(route="direct", child_exit=0), dict(action="cancel")):
                case.observe({**report, **mutation})
                with self.assertRaisesRegex(v.Refusal, "^settings_route$"):
                    case.check()
            case.observe(
                dict(
                    schema_version=1,
                    route="settings",
                    verdict="settings_ui_unavailable",
                )
            )
            with self.assertRaises(FileNotFoundError):
                case.check()

    def test_upgrade_accepts_existing_fixture_records(self) -> None:
        with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as tmp:
            root = Path(tmp) / "upgrade"
            sample = upgrade_fixture.Fixture(root)
            self.assertEqual(sample.journey("happy")[:3], (0, 0, 0))
            for old, new in (
                ("prior.sample", "prior.setup"),
                ("target.sample", "current.setup"),
                ("target.sums", "current.sums"),
                ("plan.json", "upstream-plan.json"),
                ("checkpoint.json", "repair.json"),
            ):
                (root / old).rename(root / new)
            case = Bundle(
                root,
                "upgrade",
                dict(upstream_plan_sha256=sample.plan_pin),
                case=sample.case,
                run=sample.upgrade,
            )
            case.args.before_sha256 = sample.before_pin
            case.args.repair_sha256 = sample.checkpoint_pin
            case.observe(sample.last)
            self.assertEqual(
                case.check()["verdict"], "upgrade_repair_observations_consistent"
            )

    def test_rollback_requires_separate_approval_before_reading_media(self) -> None:
        with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as tmp:
            root = Path(tmp)
            case = Bundle(root, "rollback", f.rollback_inputs())
            case.args.preflight = True
            case.args.before_sha256 = f.write(
                root,
                "before.json",
                dict(
                    schema_version=1,
                    mode=f.MODE,
                    plan_sha256=case.plan,
                    case_id=f.CASE,
                    run_id=f.RUN,
                    state=f.rollback_state(1),
                ),
            )
            with self.assertRaises(FileNotFoundError):
                case.check()
            case.args.approval_sha256 = f.write(
                root,
                "rollback-approval.json",
                dict(f.approval(case.plan), approved=False),
            )
            with self.assertRaisesRegex(v.Refusal, "^rollback_authority$"):
                case.check()
            case.args.approval_sha256 = f.write(
                root, "rollback-approval.json", f.approval(case.plan)
            )
            for name, content in (
                ("prior.setup", f.PRIOR_MEDIA),
                ("current.setup", f.CURRENT_MEDIA),
                ("prior.sums", f.sums(f.PRIOR_FILES)),
                ("current.sums", f.sums(f.CURRENT_FILES)),
            ):
                (root / name).write_bytes(content)
            self.assertEqual(case.check()["verdict"], "preflight_consistent")
            case.args.preflight = False
            result = f.rollback_result()
            case.observe(result)
            self.assertEqual(
                case.check()["verdict"], "authorized_rollback_observations_consistent"
            )
            for mutation, reason in (
                (
                    {"protected": {**f.PROTECTED, "user_data": f.PLAN}},
                    "protected_changed",
                ),
                ({"registration_sha256": f.REG_CURRENT}, "registration_changed"),
                (
                    {
                        "files": {
                            **f.PRIOR_FILES,
                            **f.UNRELATED,
                            "new.txt": f.CURRENT_FILES["new.txt"],
                        }
                    },
                    "obsolete_owned_present",
                ),
            ):
                case.observe(dict(result, after={**f.rollback_state(3), **mutation}))
                with self.assertRaisesRegex(v.Refusal, f"^{reason}$"):
                    case.check()
