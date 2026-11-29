"""Offline regression tests for ENVELOPE-VALIDATE (envelope_validation_v1)."""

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

import validator

_CLI = _DIR / "validate_cli.py"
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


class TestEnvelopeValidate(unittest.TestCase):
    def test_valid_and_reordered_envelopes_pass(self) -> None:
        for alias in ("valid", "reordered"):
            with self.subTest(alias=alias):
                result, code = validator.run_validation_demo(alias)
                self.assertEqual(code, 0)
                self.assertEqual(result["schema"], "envelope_validation_v1")
                self.assertEqual(result["status"], "valid")
                self.assertEqual(result["exit_code"], 0)
                self.assertEqual(result["alias"], alias)
                self.assertEqual(result["skill_id"], "fixture-skill-alpha")
                self.assertEqual(result["step_count"], 3)
                self.assertIs(result["simulated"], True)
                self.assertIs(result["executed"], False)
                self.assertEqual(result["reason"], "none")

    def test_boundary_and_mutation_rejection_matrix(self) -> None:
        base, _ = validator.build_demo_envelope("valid")

        def _mutate(fn: object) -> dict[str, object]:
            doc = copy.deepcopy(base)
            fn(doc)  # type: ignore[operator]
            return doc

        cases: list[tuple[str, object, str]] = [
            ("non_dict", ["not", "dict"], "invalid_envelope_type"),
            ("missing_simulated", _mutate(lambda d: d.pop("simulated")), "missing_simulated_flag"),
            ("false_simulated", _mutate(lambda d: d.__setitem__("simulated", False)), "missing_simulated_flag"),
            ("int_simulated", _mutate(lambda d: d.__setitem__("simulated", 1)), "missing_simulated_flag"),
            ("missing_executed", _mutate(lambda d: d.pop("executed")), "invalid_executed_flag"),
            ("true_executed", _mutate(lambda d: d.__setitem__("executed", True)), "invalid_executed_flag"),
            ("zero_executed", _mutate(lambda d: d.__setitem__("executed", 0)), "invalid_executed_flag"),
            ("bad_mode", _mutate(lambda d: d.__setitem__("execution_mode", "live")), "invalid_execution_mode"),
            ("extra_field", _mutate(lambda d: d.__setitem__("extra", "SECRET_EXTRA")), "extra_field"),
            ("missing_field", _mutate(lambda d: d.pop("reason")), "missing_field"),
            ("bool_version", _mutate(lambda d: d.__setitem__("schema_version", True)), "invalid_schema"),
            ("bad_alias", _mutate(lambda d: d.__setitem__("alias", "SECRET_ALIAS")), "invalid_alias"),
            ("empty_steps", _mutate(lambda d: d.__setitem__("steps", [])), "malformed_steps"),
            ("non_readonly_step", _mutate(lambda d: d["steps"][0].__setitem__("mode", "execute")), "malformed_steps"),
            ("unsorted_steps", _mutate(lambda d: d.__setitem__("steps", list(reversed(d["steps"])))), "malformed_steps"),
            ("bool_order", _mutate(lambda d: d["steps"][0].__setitem__("order", True)), "malformed_steps"),
            ("bad_target", _mutate(lambda d: d["steps"][0].__setitem__("target", "/etc/passwd")), "malformed_steps"),
            ("dup_step_id", _mutate(lambda d: d["steps"][1].__setitem__("step_id", d["steps"][0]["step_id"])), "malformed_steps"),
        ]
        for label, payload, expected_reason in cases:
            with self.subTest(case=label):
                result, code = validator.validate_envelope_payload(payload)
                raw = validator.serialize_result(result)
                self.assertEqual(code, 2)
                self.assertEqual(result["status"], "rejected")
                self.assertEqual(result["reason"], expected_reason)
                self.assertEqual(result["step_count"], 0)
                self.assertNotIn("SECRET_", raw)
                self.assertNotIn("/etc/passwd", raw)

    def test_cli_demos_exit_codes_lf_and_no_echo(self) -> None:
        for args, exp_rc, exp_status, exp_reason in [
            (("--demo",), 0, "valid", "none"),
            (("--demo", "valid"), 0, "valid", "none"),
            (("--demo", "reordered"), 0, "valid", "none"),
            (("--demo", "refused"), 2, "rejected", "envelope_refused"),
            (("--demo", "missing_simulated"), 2, "rejected", "missing_simulated_flag"),
            (("--demo", "invalid_alias"), 2, "rejected", "invalid_alias"),
            (("--demo", "malformed_steps"), 2, "rejected", "malformed_steps"),
            (("--demo", "SECRET_BAD_DEMO"), 2, "rejected", "unknown_demo"),
            ((), 2, "rejected", "invalid_argument"),
            (("--demo", "valid", "SECRET_EXTRA"), 2, "rejected", "invalid_argument"),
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
        for case_name, exp_rc in (("valid", 0), ("missing_simulated", 2)):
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
        for filename in ("validator.py", "validate_cli.py"):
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
