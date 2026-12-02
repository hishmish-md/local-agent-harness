import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

from rust.native_acceptance.offline_setup import verify as v
from rust.native_acceptance.release_inventory import inventory as inv
from rust.native_acceptance.sol_finish.installer import fixtures as install_fixtures
from rust.native_acceptance.sol_finish.installer import verify as installer
from rust.native_acceptance.sol_finish.release import (
    fixtures as f,
    package_gate as pkg,
    replay,
    verify as q,
)
from rust.native_acceptance.sol_finish.repro import fixtures as rf
from rust.native_acceptance.sol_finish.repro.test_verify import Bundle
from rust.native_acceptance.sol_finish.seats import verify as seats
from rust.native_acceptance.upgrade_compat.fixtures import AUDIT

MODULE = "rust.native_acceptance.sol_finish.release.verify"


class Cli(unittest.TestCase):
    def test_self_test_and_no_input_are_nonmutating(self) -> None:
        for args, code, status in (
            (["--self-test"], 0, "fixture_checks_passed"),
            ([], 3, "not_evaluated"),
        ):
            result = subprocess.run(
                [sys.executable, "-B", "-c", AUDIT, MODULE, *args],
                capture_output=True,
                check=False,
            )
            self.assertEqual((result.returncode, result.stderr), (code, b""))
            data = json.loads(result.stdout)
            self.assertEqual(data["verdict"], status)
            self.assertEqual(data["real_download"], "not_run")
            self.assertIs(data["release_approved"], False)
            if code == 0:
                self.assertEqual(
                    (data["positive_controls"], data["refusal_controls"]), (2, 8)
                )

    def test_rejected_argument_does_not_echo(self) -> None:
        result = subprocess.run(
            [sys.executable, "-B", "-m", MODULE, "--fixture-secret-marker"],
            capture_output=True,
            check=False,
        )
        self.assertEqual((result.returncode, result.stderr), (2, b""))
        self.assertEqual(json.loads(result.stdout)["reason"], "arguments")
        self.assertNotIn(b"fixture-secret-marker", result.stdout)


class Download:
    def __init__(self, root: Path) -> None:
        stage = root / "candidate"
        stage.mkdir()
        self.bundle = Bundle(stage)
        self.plan = f.plan(self.bundle.plan) | dict(
            stage4_plan_sha256=self.bundle.args.plan_sha256,
            build_a_sha256=self.bundle.args.build_a_sha256,
            build_b_sha256=self.bundle.args.build_b_sha256,
            candidate_signer_report_sha256=self.bundle.args.signer_report_sha256,
        )
        signed = self.bundle.doc(
            "../download-signer.json", rf.attestation(self.bundle.plan)
        )
        self.bundle.put("../download.sig", rf.SIGNATURE)
        self.download = root / "fixture.zip"
        self.download.write_bytes((stage / "artifact.zip").read_bytes())
        self.obs = f.download(self.plan, signed)
        self.args = argparse.Namespace(
            root=str(root),
            download=str(self.download),
            guest_opt_in=False,
            replay_sha256=None,
            plan_sha256=self.bundle.doc("../release-plan.json", self.plan),
            download_report_sha256=self.bundle.doc("../download.json", self.obs),
        )

    def check(self) -> dict[str, object]:
        with (
            patch.object(inv, "blob", side_effect=self.bundle.blob),
            patch.object(pkg, "check_tag"),
        ):
            return q.evaluate(self.args)


class Binding(unittest.TestCase):
    def test_distinct_inert_zip_reuses_real_stage4_checker(self) -> None:
        with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as tmp:
            case = Download(Path(tmp))
            with patch.object(replay, "check") as guest:
                result = case.check()
            guest.assert_not_called()
            self.assertEqual(
                (result["verdict"], result["guest_replay"]),
                ("download_evidence_consistent", "not_run"),
            )
            self.assertIs(result["release_approved"], False)

    def test_same_name_substitution_and_bundle_supplied_hash_refused_before_guest(
        self,
    ) -> None:
        with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as tmp:
            case = Download(Path(tmp))
            case.args.guest_opt_in = True
            case.args.replay_sha256 = "e" * 64
            altered = bytearray(case.download.read_bytes())
            altered[0] ^= 1
            case.download.write_bytes(altered)
            with patch.object(replay, "check") as guest:
                with self.assertRaisesRegex(v.Refusal, "^download_bytes$"):
                    case.check()
                forged_pin = rf.digest(bytes(altered))
                case.args.download_report_sha256 = case.bundle.doc(
                    "../download.json", dict(case.obs, candidate_sha256=forged_pin)
                )
                with self.assertRaisesRegex(v.Refusal, "^release_identity$"):
                    case.check()
                case.bundle.doc(
                    "../release-plan.json", dict(case.plan, candidate_sha256=forged_pin)
                )
                with self.assertRaisesRegex(v.Refusal, "^release_plan_digest$"):
                    case.check()
            guest.assert_not_called()

    def test_hardlink_and_unsigned_report_refuse(self) -> None:
        with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as tmp:
            case = Download(Path(tmp))
            good = case.download.read_bytes()
            case.download.unlink()
            case.download.hardlink_to(case.bundle.root / "artifact.zip")
            with self.assertRaisesRegex(v.Refusal, "^download_not_separate$"):
                case.check()
            case.download.unlink()
            case.download.write_bytes(good)
            signed = case.bundle.doc(
                "../download-signer.json",
                dict(rf.attestation(case.bundle.plan), status="unsigned"),
            )
            case.args.download_report_sha256 = case.bundle.doc(
                "../download.json", f.download(case.plan, signed)
            )
            with self.assertRaisesRegex(v.Refusal, "^unsigned_or_untrusted$"):
                case.check()

    def test_wrong_peeled_source_and_missing_exact_tag(self) -> None:
        doc = pkg.approval(f.plan(rf.manifest()))
        completed = subprocess.CompletedProcess
        tag = str(doc["tag_object"]).encode("ascii")
        with patch.object(
            subprocess,
            "run",
            side_effect=[completed([], 0, tag), completed([], 0, b"f" * 40)],
        ) as git:
            with self.assertRaisesRegex(v.Refusal, "^tag_binding$"):
                pkg.check_tag(doc, Path.cwd())
        self.assertEqual(
            [call.args[0][-1] for call in git.call_args_list],
            ["refs/tags/v0.0.0-fixture", "refs/tags/v0.0.0-fixture^{commit}"],
        )
        with (
            patch.object(subprocess, "run", return_value=completed([], 128)),
            self.assertRaises(FileNotFoundError),
        ):
            pkg.check_tag(doc, Path.cwd())

    def test_different_rebuild_cannot_clear_release_preflight(self) -> None:
        with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as tmp:
            case = Download(Path(tmp))
            case.plan["build_b_sha256"] = case.bundle.write_build(
                "b", b"different inert executable"
            )
            case.args.plan_sha256 = case.bundle.doc("../release-plan.json", case.plan)
            case.args.guest_opt_in = True
            case.args.replay_sha256 = "e" * 64
            with patch.object(replay, "check") as guest:
                with self.assertRaisesRegex(v.Refusal, "^candidate_reproducibility$"):
                    case.check()
            guest.assert_not_called()

    def test_guest_requires_opt_in_and_real_evidence(self) -> None:
        with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as tmp:
            case = Download(Path(tmp))
            case.args.guest_opt_in = True
            with self.assertRaises(FileNotFoundError):
                case.check()
            case.args.guest_opt_in = False
            case.args.replay_sha256 = "e" * 64
            with self.assertRaisesRegex(v.Refusal, "^arguments$"):
                case.check()
            case.args.guest_opt_in = True
            with self.assertRaises(FileNotFoundError):
                case.check()

    def test_opted_in_composition_and_missing_receipt_refuse_completion(self) -> None:
        with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as tmp:
            case = Download(Path(tmp))
            prior, current = install_fixtures.roles()
            guest = "../guest/"
            seat_pin = case.bundle.doc(
                guest + "seats/plan.json", f.seat_plan(case.plan)
            )
            plans: dict[str, str] = {}
            for i, name in enumerate(replay.CASES):
                inputs = (
                    install_fixtures.rollback_inputs()
                    if name == "rollback"
                    else dict(
                        upstream_plan_sha256="a" * 64,
                        layout_sha256="b" * 64,
                        candidate_sha256=current["media_sha256"],
                    )
                )
                plans[name] = case.bundle.doc(
                    guest + name + "/plan.json",
                    dict(
                        schema_version=1,
                        mode="observed_private",
                        scenario=name,
                        case_id=f"{100 + i:032x}",
                        run_id=f"{200 + i:032x}",
                        inputs=inputs,
                    ),
                )
            case.plan["journeys"] = dict(
                seats_plan_sha256=seat_pin,
                prior_setup_sha256=prior["media_sha256"],
                current_setup_sha256=current["media_sha256"],
                rollback_approval_sha256="c" * 64,
                installer_plans=plans,
            )
            plan_pin = case.bundle.doc("../release-plan.json", case.plan)
            case.args.plan_sha256 = plan_pin
            witness = dict(
                schema_version=1,
                mode="observed_private",
                release_plan_sha256=plan_pin,
                download_sha256=case.plan["candidate_sha256"],
                seats_witness_sha256="d" * 64,
                installer_cases={
                    name: dict(before_sha256="f" * 64, observation_sha256="e" * 64)
                    for name in replay.CASES
                },
            )
            case.args.replay_sha256 = case.bundle.doc(guest + "replay.json", witness)
            case.args.guest_opt_in = True
            with (
                patch.object(
                    installer, "evaluate", return_value={"verdict": "fixture_stub"}
                ) as setup,
                patch.object(
                    seats,
                    "private",
                    return_value={
                        "verdict": "private_observations_consistent",
                        "bound_seats": 4,
                    },
                ) as seat,
            ):
                result = case.check()
                self.assertEqual(
                    (result["verdict"], result["normal_seats_bound"]),
                    ("guest_observations_consistent", 4),
                )
                self.assertEqual(
                    [Path(c.args[0].root).name for c in setup.call_args_list],
                    list(replay.CASES),
                )
                self.assertEqual(
                    setup.call_args_list[-1].args[0].approval_sha256, "c" * 64
                )
                self.assertEqual(seat.call_args.args[0].plan_sha256, seat_pin)
                seat.side_effect = FileNotFoundError("inert missing reopen")
                with self.assertRaises(FileNotFoundError):
                    case.check()
