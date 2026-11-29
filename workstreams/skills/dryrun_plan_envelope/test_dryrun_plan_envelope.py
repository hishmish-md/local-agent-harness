"""Offline unit tests for dryrun_plan_envelope_v1."""

from __future__ import annotations

import ast
import json
from pathlib import Path
import subprocess
import sys
import unittest

_DIR = Path(__file__).resolve().parent
if str(_DIR) not in sys.path:
    sys.path.insert(0, str(_DIR))

import envelope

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


def _run_cli(*args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, "-B", str(_CLI), *args],
        capture_output=True,
        text=True,
        check=False,
    )


class TestDryRunPlanEnvelope(unittest.TestCase):
    def test_valid_demo_schema_and_flags(self) -> None:
        payload, code = envelope.build_demo_envelope("valid")
        self.assertEqual(code, 0)
        self.assertEqual(payload["schema"], "dryrun_plan_envelope_v1")
        self.assertEqual(payload["schema_version"], 1)
        self.assertEqual(payload["planner_schema"], "offline_dryrun_plan_v1")
        self.assertEqual(payload["alias"], "valid")
        self.assertEqual(payload["status"], "ok")
        self.assertEqual(payload["exit_code"], 0)
        self.assertIs(payload["simulated"], True)
        self.assertIs(payload["executed"], False)
        self.assertEqual(payload["execution_mode"], "simulated_not_executed")
        self.assertEqual(payload["skill_id"], "fixture-skill-alpha")
        self.assertEqual(payload["reason"], "none")
        self.assertEqual(
            [s["step_id"] for s in payload["steps"]],
            ["step-inspect", "step-validate", "step-preview"],
        )
        self.assertTrue(all(s["mode"] == "read_only" for s in payload["steps"]))

    def test_reordered_positive_control_preserves_planner_order(self) -> None:
        valid_payload, valid_code = envelope.build_demo_envelope("valid")
        reord_payload, reord_code = envelope.build_demo_envelope("reordered")
        self.assertEqual(valid_code, 0)
        self.assertEqual(reord_code, 0)
        valid_ids = [s["step_id"] for s in valid_payload["steps"]]
        reord_ids = [s["step_id"] for s in reord_payload["steps"]]
        self.assertEqual(reord_ids, ["step-validate", "step-inspect", "step-preview"])
        self.assertNotEqual(valid_ids, reord_ids)
        self.assertEqual([s["order"] for s in reord_payload["steps"]], [1, 2, 3])

        # Shuffling raw input list with same orders yields identical envelope.
        spec = envelope.make_reordered_control_fixture()
        spec["steps"] = list(reversed(spec["steps"]))
        alt_payload, alt_code = envelope.build_envelope("reordered", spec)
        self.assertEqual(alt_code, 0)
        self.assertEqual(
            envelope.serialize_envelope(reord_payload),
            envelope.serialize_envelope(alt_payload),
        )

    def test_refused_demos_expose_no_steps_and_no_raw_echo(self) -> None:
        cases = [
            ("refused_unknown_target", "unknown_target", "/etc/secret-host-path"),
            ("refused_invalid_type", "invalid_type", "step-inspect"),
            ("refused_duplicate", "duplicate_step_id", "step-dup"),
            ("refused_extra_field", "extra_field", "do-not-echo-token"),
        ]
        for alias, expected_reason, forbidden_token in cases:
            with self.subTest(alias=alias):
                payload, code = envelope.build_demo_envelope(alias)
                raw_json = envelope.serialize_envelope(payload)
                self.assertEqual(code, 2)
                self.assertEqual(payload["status"], "refused")
                self.assertEqual(payload["exit_code"], 2)
                self.assertEqual(payload["alias"], alias)
                self.assertEqual(payload["reason"], expected_reason)
                self.assertIsNone(payload["skill_id"])
                self.assertEqual(payload["steps"], [])
                self.assertIs(payload["simulated"], True)
                self.assertIs(payload["executed"], False)
                self.assertNotIn(forbidden_token, raw_json)

    def test_cli_valid_and_reordered_exit_zero(self) -> None:
        for cli_args, expected_alias in [
            (("--demo",), "valid"),
            (("--demo", "valid"), "valid"),
            (("--demo", "reordered"), "reordered"),
        ]:
            with self.subTest(args=cli_args):
                proc = _run_cli(*cli_args)
                self.assertEqual(proc.returncode, 0)
                self.assertEqual(proc.stderr, "")
                data = json.loads(proc.stdout)
                self.assertEqual(data["alias"], expected_alias)
                self.assertEqual(data["status"], "ok")
                self.assertIs(data["simulated"], True)
                self.assertIs(data["executed"], False)

    def test_cli_refused_and_malformed_exit_two_without_echo(self) -> None:
        cases = [
            (("--demo", "refused_unknown_target"), "unknown_target", "/etc/secret-host-path"),
            (("--demo", "SECRET_BAD_ALIAS_999"), "unknown_alias", "SECRET_BAD_ALIAS_999"),
            ((), "invalid_argument", "unused-sentinel"),
            (("--demo", "valid", "SECRET_EXTRA_ARG"), "invalid_argument", "SECRET_EXTRA_ARG"),
            (("--bad-flag=SECRET_FLAG",), "invalid_argument", "SECRET_FLAG"),
        ]
        for cli_args, expected_reason, secret in cases:
            with self.subTest(args=cli_args):
                proc = _run_cli(*cli_args)
                self.assertEqual(proc.returncode, 2)
                self.assertEqual(proc.stderr, "")
                self.assertNotIn(secret, proc.stdout)
                data = json.loads(proc.stdout)
                self.assertEqual(data["status"], "refused")
                self.assertEqual(data["reason"], expected_reason)
                self.assertEqual(data["steps"], [])
                self.assertIsNone(data["skill_id"])

    def test_boundary_sanitization(self) -> None:
        payload, code = envelope.refuse_envelope("SECRET_REASON_TEXT", alias="SECRET_ALIAS")
        self.assertEqual(code, 2)
        self.assertEqual(payload["reason"], "invalid_argument")
        self.assertIsNone(payload["alias"])
        raw = envelope.serialize_envelope(payload)
        self.assertNotIn("SECRET_REASON_TEXT", raw)
        self.assertNotIn("SECRET_ALIAS", raw)

        bad_payload, bad_code = envelope.build_envelope(True, {})  # type: ignore[arg-type]
        self.assertEqual(bad_code, 2)
        self.assertEqual(bad_payload["reason"], "unknown_alias")

    def test_ast_stdlib_only_and_no_forbidden_calls(self) -> None:
        for filename in ("envelope.py", "cli.py"):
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
