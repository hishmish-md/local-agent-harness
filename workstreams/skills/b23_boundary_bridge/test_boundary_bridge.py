"""Cross-branch B23 boundary bridge integration and adversarial mutation tests."""

from __future__ import annotations

import copy
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest

_DIR = Path(__file__).resolve().parent
if str(_DIR) not in sys.path:
    sys.path.insert(0, str(_DIR))

from bridge_runner import evaluate_bridge_case  # noqa: E402

POS_FIXTURE = _DIR / "fixtures" / "positive_bridge_v1.json"
MIS_FIXTURE = _DIR / "fixtures" / "mismatched_seat_run_v1.json"


def _load(path: Path) -> dict:
    return json.loads(path.read_text(encoding="utf-8"))


class TestB23BoundaryBridge(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        neon_env = os.environ.get("B23_NEON_REPO")
        fsol_env = os.environ.get("B23_FSOL_REPO")
        if not neon_env or not fsol_env:
            raise RuntimeError("Set B23_NEON_REPO and B23_FSOL_REPO to separate explicit checkout paths")
        cls.neon_repo = Path(neon_env)
        cls.fsol_repo = Path(fsol_env)
        cls._tmp = tempfile.TemporaryDirectory(prefix="b23_bridge_test_")
        tdir_env = os.environ.get("B23_CARGO_TARGET_DIR")
        cls.target_dir = Path(tdir_env) if tdir_env else Path(cls._tmp.name)

    @classmethod
    def tearDownClass(cls) -> None:
        cls._tmp.cleanup()

    def _eval(self, case: dict) -> dict:
        return evaluate_bridge_case(self.neon_repo, self.fsol_repo, case, target_dir=self.target_dir)

    def test_positive_two_step_journey(self) -> None:
        res = self._eval(_load(POS_FIXTURE))
        self.assertEqual(res["status"], "bridge_verified")
        self.assertTrue(res["controller_eligible"])
        self.assertTrue(res["dispatch_admitted"])
        self.assertTrue(res["stop_confirmed"])
        self.assertEqual(res["observed_steps"], ["alpha"])

    def test_missing_controller_evidence_stays_unknown(self) -> None:
        case = _load(POS_FIXTURE)
        case["controller_observations_tsv"] = None
        case["claims"]["claimed_stop_confirmed"] = False
        res = self._eval(case)
        self.assertEqual(res["status"], "unknown_no_controller_evidence")
        self.assertTrue(res["controller_eligible"])
        self.assertFalse(res["dispatch_admitted"])

    def test_preview_edit_same_count_rejected(self) -> None:
        case = _load(POS_FIXTURE)
        case["plan_input"]["envelope"]["steps"][2]["step_id"] = "step-preview-edited"
        res = self._eval(case)
        self.assertEqual(res["status"], "refused_plan_not_eligible")
        self.assertFalse(res["dispatch_admitted"])
        self.assertEqual(res["plan_reason"], "plan_order_or_content_mismatch")

    def test_stale_consent_rejected(self) -> None:
        case = _load(POS_FIXTURE)
        case["plan_input"]["current_revision"] = 2
        res = self._eval(case)
        self.assertEqual(res["status"], "refused_plan_not_eligible")
        self.assertFalse(res["dispatch_admitted"])
        self.assertEqual(res["plan_reason"], "stale_consent")

    def test_no_approval_rejected(self) -> None:
        case = _load(POS_FIXTURE)
        case["plan_input"]["consent"] = None
        res = self._eval(case)
        self.assertEqual(res["status"], "refused_plan_not_eligible")
        self.assertFalse(res["dispatch_admitted"])

    def test_mismatched_seat_run_fixture_rejected(self) -> None:
        res = self._eval(_load(MIS_FIXTURE))
        self.assertEqual(res["status"], "refused_seat_run_mismatch")
        self.assertFalse(res["dispatch_admitted"])

    def test_seat_switch_and_run_switch_rejected(self) -> None:
        for field, val in (("seat_id", "seat-other"), ("run_id", "run-other")):
            case = _load(POS_FIXTURE)
            case[field] = val
            res = self._eval(case)
            self.assertEqual(res["status"], "refused_seat_run_mismatch")
            self.assertFalse(res["dispatch_admitted"])

    def test_swapped_same_count_replay_alias_rejected(self) -> None:
        case = _load(POS_FIXTURE)
        case["controller_observations_tsv"] = case["controller_observations_tsv"].replace("\talpha\n", "\tdelta\n")
        res = self._eval(case)
        self.assertEqual(res["status"], "refused_schema_gap")
        self.assertFalse(res["dispatch_admitted"])
        self.assertEqual(res["observed_steps"], ["delta"])

    def test_false_execution_claim_rejected(self) -> None:
        case = _load(POS_FIXTURE)
        case["claims"]["claimed_executed"] = True
        res = self._eval(case)
        self.assertEqual(res["status"], "refused_false_execution_claim")
        self.assertFalse(res["dispatch_admitted"])

    def test_false_stop_confirmation_rejected(self) -> None:
        case = _load(POS_FIXTURE)
        case["controller_observations_tsv"] = case["controller_observations_tsv"].replace(
            "4\tseat-alpha\trun-b23-001\thalt_acknowledged\treq-1\t1\n",
            "4\tseat-alpha\trun-b23-001\thalt_acknowledged\treq-1\t1\n4\tseat-alpha\trun-b23-001\tcontact_lost\n",
        )
        res = self._eval(case)
        self.assertEqual(res["status"], "refused_false_stop_confirmation")
        self.assertFalse(res["dispatch_admitted"])

    def test_wrong_revision_refused(self) -> None:
        res = evaluate_bridge_case(self.neon_repo, self.neon_repo, copy.deepcopy(_load(POS_FIXTURE)), target_dir=self.target_dir)
        self.assertEqual(res["status"], "refused_wrong_revision")
        self.assertFalse(res["dispatch_admitted"])


if __name__ == "__main__":
    unittest.main()
