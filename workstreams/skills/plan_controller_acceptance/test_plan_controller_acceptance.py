"""Offline regression and relocation tests for PLAN-CONTROLLER-PINNED-ACCEPTANCE."""

from __future__ import annotations

import ast
import copy
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

_DIR = Path(__file__).resolve().parent
if str(_DIR) not in sys.path:
    sys.path.insert(0, str(_DIR))

from boundary_runner import (
    BOUNDARY_REPORT_SCHEMA,
    PINNED_CANDIDATE_REVISION,
    QUALIFIED_FIXTURE_SCHEMA,
    build_controller_input,
    build_demo_envelope,
    build_preview_card,
    build_qualified_contract_fixture,
    check_envelope_consent,
    make_synthetic_consent,
    run_boundary_suite,
)
from validator import validate_envelope_payload
from compatibility_manifest import MANIFEST_SCHEMA, build_compatibility_manifest

_SIBLING_DIRS = (
    "offline_dryrun_plan",
    "dryrun_plan_envelope",
    "plan_dryrun_checks",
    "plan_preview_card",
    "plan_controller_contract",
    "plan_controller_acceptance",
)
_FORBIDDEN_IMPORTS = frozenset({"os", "subprocess", "urllib", "http", "socket", "shutil", "requests", "pathlib"})
_FORBIDDEN_CALLS = frozenset({"eval", "exec", "open", "__import__"})


class TestPlanControllerAcceptance(unittest.TestCase):
    def test_boundary_suite_and_step_alias_parity(self) -> None:
        report, code = run_boundary_suite()
        self.assertEqual(code, 0)
        self.assertEqual(report["schema"], BOUNDARY_REPORT_SCHEMA)
        self.assertEqual(report["pinned_revision"], PINNED_CANDIDATE_REVISION)
        self.assertEqual(report["status"], "passed")
        self.assertEqual(report["model_calls"], 0)
        self.assertTrue(report["simulated"])
        self.assertFalse(report["executed"])
        self.assertFalse(report["execution_triggered"])
        self.assertFalse(report["live_action_authorized"])
        self.assertTrue(report["raw_echo_probe_passed"])

        by_id = {c["case_id"]: c for c in report["cases"]}
        self.assertEqual(
            tuple(by_id.keys()),
            ("unchanged_matching_consent", "reordered_plan", "stale_consent", "refused_input"),
        )
        ok = by_id["unchanged_matching_consent"]
        self.assertTrue(ok["passed"])
        self.assertTrue(ok["controller_eligible"])
        self.assertEqual(ok["observed_exits"], {"preview": 0, "consent": 0, "contract": 0})
        self.assertEqual(ok["admitted_step_aliases"], ["step-inspect", "step-validate", "step-preview"])

        for neg_id, exp_reason in (
            ("reordered_plan", "plan_order_or_content_mismatch"),
            ("stale_consent", "stale_consent"),
            ("refused_input", "envelope_refused"),
        ):
            neg = by_id[neg_id]
            self.assertTrue(neg["passed"])
            self.assertFalse(neg["controller_eligible"])
            self.assertEqual(neg["observed_exits"], {"preview": 2, "consent": 2, "contract": 2})
            self.assertEqual(neg["contract_reason"], exp_reason)
            self.assertEqual(neg["admitted_step_aliases"], [])

    def test_qualified_contract_fixture(self) -> None:
        fixture, code = build_qualified_contract_fixture()
        self.assertEqual(code, 0)
        self.assertEqual(fixture["schema"], QUALIFIED_FIXTURE_SCHEMA)
        self.assertEqual(fixture["pinned_revision"], PINNED_CANDIDATE_REVISION)
        self.assertEqual(fixture["admitted_step_aliases"], ["step-inspect", "step-validate", "step-preview"])
        self.assertEqual(len(fixture["plan_fingerprint"]), 64)
        self.assertEqual(len(fixture["rejected_cases"]), 3)
        for item in fixture["rejected_cases"]:
            self.assertEqual(item["exit_code"], 2)
            self.assertFalse(item["controller_eligible"])
            self.assertEqual(item["admitted_step_aliases"], [])

    def test_compatibility_manifest_revision_and_split(self) -> None:
        manifest, code = build_compatibility_manifest()
        self.assertEqual(code, 0)
        self.assertEqual(manifest["schema"], MANIFEST_SCHEMA)
        self.assertEqual(manifest["candidate_revision"], PINNED_CANDIDATE_REVISION)
        self.assertEqual(manifest["local_status"], "passed")
        self.assertTrue(manifest["relocation_without_pythonpath_supported"])
        self.assertFalse(manifest["execution_policy"]["public_push_authorized"])
        self.assertEqual(manifest["execution_policy"]["model_calls"], 0)
        self.assertEqual(len(manifest["checks_ran_locally"]), 5)
        self.assertTrue(all(c["status"] == "passed" for c in manifest["checks_ran_locally"]))
        astra_checks = manifest["checks_requiring_astra_combined_candidate"]
        self.assertEqual(len(astra_checks), 3)
        self.assertTrue(all(c["status"] == "pending_astra_combined_candidate" for c in astra_checks))

    def test_relocated_cli_without_pythonpath_and_no_echo(self) -> None:
        skills_root = _DIR.parent
        clean_env = {k: v for k, v in os.environ.items() if k != "PYTHONPATH"}
        local_cli = _DIR / "cli.py"
        with tempfile.TemporaryDirectory() as tmp:
            relocated_skills = Path(tmp) / "relocated_bundle" / "skills"
            relocated_skills.mkdir(parents=True)
            for name in _SIBLING_DIRS:
                shutil.copytree(
                    skills_root / name,
                    relocated_skills / name,
                    ignore=shutil.ignore_patterns("__pycache__", "*.pyc"),
                )
            relocated_cli = relocated_skills / "plan_controller_acceptance" / "cli.py"
            for flag in ("--run", "--fixture", "--manifest"):
                orig = subprocess.run(
                    [sys.executable, "-B", str(local_cli), flag],
                    capture_output=True,
                    env=clean_env,
                    cwd=str(tmp),
                    check=False,
                )
                relo = subprocess.run(
                    [sys.executable, "-B", str(relocated_cli), flag],
                    capture_output=True,
                    env=clean_env,
                    cwd=str(tmp),
                    check=False,
                )
                self.assertEqual(orig.returncode, 0)
                self.assertEqual(relo.returncode, 0)
                self.assertEqual(relo.stderr, b"")
                self.assertNotIn(b"\r\n", relo.stdout)
                self.assertEqual(relo.stdout, orig.stdout)
            bad = subprocess.run(
                [sys.executable, "-B", str(relocated_cli), "--SECRET_PROBE_777"],
                capture_output=True,
                env=clean_env,
                cwd=str(tmp),
                check=False,
            )
            self.assertEqual(bad.returncode, 2)
            self.assertEqual(bad.stderr, b"")
            self.assertNotIn(b"SECRET_PROBE_777", bad.stdout)
            doc = json.loads(bad.stdout.decode("utf-8"))
            self.assertEqual(doc["reason"], "invalid_argument")
            self.assertEqual(doc["steps"], [])

    def test_unchanged_vs_same_count_alias_substitution_and_empty_plan(self) -> None:
        valid_env, _ = build_demo_envelope("valid")
        valid_consent = make_synthetic_consent(valid_env, revision=1)

        ok_k, ok_code = build_controller_input(valid_env, valid_consent, current_revision=1)
        self.assertEqual(ok_code, 0)
        self.assertIs(ok_k["controller_eligible"], True)
        self.assertIs(ok_k["simulated"], True)
        self.assertIs(ok_k["executed"], False)
        self.assertIs(ok_k["execution_triggered"], False)
        self.assertIs(ok_k["live_action_authorized"], False)
        self.assertEqual([s["step_id"] for s in ok_k["steps"]], ["step-inspect", "step-validate", "step-preview"])

        sub_env = copy.deepcopy(valid_env)
        sub_env["steps"][2]["step_id"] = "step-preview-alt"
        self.assertEqual(len(sub_env["steps"]), len(valid_env["steps"]))
        self.assertEqual(validate_envelope_payload(sub_env)[1], 0)

        empty_env = copy.deepcopy(valid_env)
        empty_env["steps"] = []
        empty_consent = make_synthetic_consent(empty_env, revision=1)

        for label, env_doc, consent_doc, exp_reason in (
            ("same_count_alias_sub", sub_env, valid_consent, "plan_order_or_content_mismatch"),
            ("empty_plan_valid_consent", empty_env, valid_consent, "invalid_envelope"),
            ("empty_plan_matching_consent", empty_env, empty_consent, "invalid_envelope"),
        ):
            with self.subTest(case=label):
                p_doc, p_code = build_preview_card(env_doc, consent_doc, current_revision=1)
                c_doc, c_code = check_envelope_consent(env_doc, consent_doc, current_revision=1)
                k_doc, k_code = build_controller_input(env_doc, consent_doc, current_revision=1)
                self.assertEqual((p_code, c_code, k_code), (2, 2, 2))
                self.assertIs(k_doc["controller_eligible"], False)
                self.assertEqual(k_doc["status"], "rejected")
                self.assertEqual(k_doc["reason"], exp_reason)
                self.assertEqual((p_doc["steps"], c_doc["step_count"], k_doc["steps"]), ([], 0, []))
                self.assertIs(k_doc["simulated"], True)
                self.assertIs(k_doc["executed"], False)
                self.assertIs(k_doc["execution_triggered"], False)
                self.assertIs(k_doc["live_action_authorized"], False)
                self.assertNotIn("step-preview-alt", json.dumps(k_doc))

    def test_ast_safety_no_forbidden_imports_or_calls(self) -> None:
        for fname in ("boundary_runner.py", "compatibility_manifest.py", "cli.py"):
            tree = ast.parse((_DIR / fname).read_text(encoding="utf-8"))
            for node in ast.walk(tree):
                if isinstance(node, ast.Import):
                    for alias in node.names:
                        self.assertNotIn(alias.name.split(".")[0], _FORBIDDEN_IMPORTS)
                elif isinstance(node, ast.ImportFrom) and node.module:
                    self.assertNotIn(node.module.split(".")[0], _FORBIDDEN_IMPORTS)
                elif isinstance(node, ast.Call) and isinstance(node.func, ast.Name):
                    self.assertNotIn(node.func.id, _FORBIDDEN_CALLS)


if __name__ == "__main__":
    unittest.main()
