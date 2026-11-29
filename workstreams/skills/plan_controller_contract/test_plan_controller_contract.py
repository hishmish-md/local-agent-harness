"""Offline regression tests for PLAN-CONTROLLER-CONTRACT (plan_controller_input_v1)."""

from __future__ import annotations

import ast
import copy
import json
from pathlib import Path
import subprocess
import sys
import unittest

_DIR = Path(__file__).resolve().parent
if str(_DIR) not in sys.path:
    sys.path.insert(0, str(_DIR))

import contract

_CLI = _DIR / "cli.py"
_FORBIDDEN_MODULES = {
    "os",
    "pathlib",
    "subprocess",
    "socket",
    "urllib",
    "http",
    "shutil",
    "tempfile",
}
_FORBIDDEN_CALLS = {"exec", "eval", "__import__", "compile", "open"}


def _run_cli(*args: str) -> subprocess.CompletedProcess[bytes]:
    return subprocess.run(
        [sys.executable, "-B", str(_CLI), *args],
        capture_output=True,
        check=False,
    )


class TestPlanControllerContract(unittest.TestCase):
    def test_all_four_examples_and_forbidden_claims(self) -> None:
        summary, code = contract.run_contract_demo("all")
        self.assertEqual(code, 0)
        self.assertEqual(summary["schema"], "plan_controller_input_v1")
        self.assertEqual(summary["schema_version"], 1)
        self.assertEqual(summary["status"], "ok")
        self.assertIs(summary["execution_triggered"], False)
        self.assertIs(summary["live_action_authorized"], False)
        examples = summary["examples"]
        self.assertEqual(
            [e["example"] for e in examples],
            ["exact_consent", "reorder_mismatch", "stale_consent", "refused_plan"],
        )
        for entry in examples:
            doc = entry["contract"]
            raw_doc = contract.serialize_contract(doc)
            self.assertEqual(doc["status"], entry["expected_status"])
            self.assertEqual(doc["reason"], entry["expected_reason"])
            self.assertNotIn(entry["forbidden_claim"], raw_doc)
            self.assertIs(doc["execution_triggered"], False)
            self.assertIs(doc["live_action_authorized"], False)
            self.assertIs(doc["simulated"], True)
            self.assertIs(doc["executed"], False)
            if entry["example"] == "exact_consent":
                self.assertIs(doc["controller_eligible"], True)
                self.assertEqual(len(doc["steps"]), 3)
                self.assertEqual(len(doc["plan_fingerprint"]), 64)
            else:
                self.assertIs(doc["controller_eligible"], False)
                self.assertEqual(doc["steps"], [])
                self.assertIsNone(doc["plan_fingerprint"])

    def test_evidence_controls_override_fixed_valid_alias(self) -> None:
        valid_env, _ = contract.build_demo_envelope("valid")
        valid_consent = contract.make_synthetic_consent(valid_env, revision=1)

        no_sim = copy.deepcopy(valid_env)
        no_sim.pop("simulated")
        doc1, code1 = contract.build_controller_input(no_sim, valid_consent, current_revision=1)
        self.assertEqual(code1, 2)
        self.assertEqual(doc1["reason"], "invalid_envelope")
        self.assertIs(doc1["controller_eligible"], False)

        live_consent = dict(valid_consent)
        live_consent["live_actions_allowed"] = True
        doc2, code2 = contract.build_controller_input(valid_env, live_consent, current_revision=1)
        self.assertEqual(code2, 2)
        self.assertEqual(doc2["reason"], "live_action_forbidden")
        self.assertIs(doc2["controller_eligible"], False)

        rej, rc = contract.reject_controller_input("SECRET_REASON", alias="SECRET_ALIAS")
        self.assertEqual(rc, 2)
        self.assertEqual(rej["reason"], "invalid_argument")
        self.assertNotIn("SECRET_", contract.serialize_contract(rej))

    def test_cli_demos_exit_codes_lf_and_no_echo(self) -> None:
        for args, exp_rc, exp_status, exp_reason in [
            (("--demo",), 0, "ok", None),
            (("--demo", "all"), 0, "ok", None),
            (("--demo", "exact_consent"), 0, "accepted_simulated", "none"),
            (("--demo", "reorder_mismatch"), 2, "rejected", "plan_order_or_content_mismatch"),
            (("--demo", "stale_consent"), 2, "rejected", "stale_consent"),
            (("--demo", "refused_plan"), 2, "rejected", "envelope_refused"),
            (("--demo", "SECRET_BAD"), 2, "rejected", "unknown_demo"),
            ((), 2, "rejected", "invalid_argument"),
            (("--demo", "all", "SECRET_EXTRA"), 2, "rejected", "invalid_argument"),
        ]:
            with self.subTest(args=args):
                proc = _run_cli(*args)
                self.assertEqual(proc.returncode, exp_rc)
                self.assertEqual(proc.stderr, b"")
                self.assertNotIn(b"\r\n", proc.stdout)
                text = proc.stdout.decode("utf-8")
                self.assertNotIn("SECRET_", text)
                obj = json.loads(text)
                self.assertEqual(obj["status"], exp_status)
                self.assertIs(obj["execution_triggered"], False)
                self.assertIs(obj["live_action_authorized"], False)
                if exp_reason is not None:
                    self.assertEqual(obj["reason"], exp_reason)

    def test_audit_hook_no_writes_or_network(self) -> None:
        probe = "\n".join(
            [
                "import runpy, sys",
                "def h(e, a):",
                "    if e == 'open' and any(m in str(a[1]) for m in ('w', 'a', 'x', '+')):",
                "        raise RuntimeError(e)",
                "    if e in ('socket.__new__', 'subprocess.Popen', 'os.mkdir', 'os.remove'):",
                "        raise RuntimeError(e)",
                "target, case = sys.argv[1], sys.argv[2]",
                "sys.addaudithook(h)",
                "sys.argv = [target, '--demo', case]",
                "runpy.run_path(target, run_name='__main__')",
            ]
        )
        for case_name, exp_rc in (("all", 0), ("exact_consent", 0), ("reorder_mismatch", 2), ("refused_plan", 2)):
            with self.subTest(case=case_name):
                proc = subprocess.run(
                    [sys.executable, "-B", "-c", probe, str(_CLI), case_name],
                    capture_output=True,
                    text=True,
                    check=False,
                )
                self.assertEqual(proc.returncode, exp_rc)
                self.assertEqual(proc.stderr, "")

    def test_ast_stdlib_only_and_no_forbidden_calls(self) -> None:
        for filename in ("contract.py", "cli.py"):
            tree = ast.parse((_DIR / filename).read_text(encoding="utf-8"))
            for node in ast.walk(tree):
                if isinstance(node, ast.Import):
                    for alias in node.names:
                        self.assertNotIn(alias.name.split(".")[0], _FORBIDDEN_MODULES)
                elif isinstance(node, ast.ImportFrom) and node.module:
                    self.assertNotIn(node.module.split(".")[0], _FORBIDDEN_MODULES)
                elif isinstance(node, ast.Call) and isinstance(node.func, ast.Name):
                    self.assertNotIn(node.func.id, _FORBIDDEN_CALLS)


if __name__ == "__main__":
    unittest.main()
