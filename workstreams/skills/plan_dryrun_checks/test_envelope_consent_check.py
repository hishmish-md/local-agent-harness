"""Offline regression tests for ENVELOPE-CONSENT-CHECK (envelope_consent_check_v1)."""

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

import consent_check
import validator

_CLI = _DIR / "consent_cli.py"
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


class TestEnvelopeConsentCheck(unittest.TestCase):
    def test_exact_ordered_plan_matches_and_never_authorizes_live(self) -> None:
        valid_env, _ = validator.build_demo_envelope("valid")
        reord_env, _ = validator.build_demo_envelope("reordered")
        valid_fp = consent_check.compute_plan_fingerprint(valid_env)
        reord_fp = consent_check.compute_plan_fingerprint(reord_env)
        self.assertNotEqual(valid_fp, reord_fp)

        for env_doc, expected_alias in ((valid_env, "valid"), (reord_env, "reordered")):
            with self.subTest(alias=expected_alias):
                consent = consent_check.make_synthetic_consent(env_doc, revision=3)
                result, code = consent_check.check_envelope_consent(env_doc, consent, current_revision=3)
                self.assertEqual(code, 0)
                self.assertEqual(result["schema"], "envelope_consent_check_v1")
                self.assertEqual(result["status"], "matched")
                self.assertEqual(result["alias"], expected_alias)
                self.assertEqual(result["step_count"], 3)
                self.assertIs(result["simulated"], True)
                self.assertIs(result["executed"], False)
                self.assertIs(result["live_action_authorized"], False)
                self.assertEqual(result["reason"], "none")

    def test_reordered_stale_live_and_boundary_rejections(self) -> None:
        valid_env, _ = validator.build_demo_envelope("valid")
        reord_env, _ = validator.build_demo_envelope("reordered")
        refused_env, _ = validator.build_demo_envelope("refused_unknown_target")
        bad_env = copy.deepcopy(valid_env)
        bad_env.pop("simulated")
        base_consent = consent_check.make_synthetic_consent(valid_env, revision=1)

        def _mut_consent(fn: object) -> dict[str, object]:
            doc = copy.deepcopy(base_consent)
            fn(doc)  # type: ignore[operator]
            return doc

        cases: list[tuple[str, object, object, object, str]] = [
            ("reordered_plan", reord_env, base_consent, 1, "plan_order_or_content_mismatch"),
            ("stale_old_rev", valid_env, base_consent, 2, "stale_consent"),
            ("stale_future_rev", valid_env, _mut_consent(lambda c: c.__setitem__("approved_revision", 3)), 2, "stale_consent"),
            ("bool_current_rev", valid_env, base_consent, True, "invalid_revision"),
            ("bool_approved_rev", valid_env, _mut_consent(lambda c: c.__setitem__("approved_revision", True)), 1, "invalid_revision"),
            ("zero_rev", valid_env, _mut_consent(lambda c: c.__setitem__("approved_revision", 0)), 1, "invalid_revision"),
            ("refused_plan", refused_env, base_consent, 1, "envelope_refused"),
            ("invalid_envelope", bad_env, base_consent, 1, "invalid_envelope"),
            ("live_true", valid_env, _mut_consent(lambda c: c.__setitem__("live_actions_allowed", True)), 1, "live_action_forbidden"),
            ("live_int_zero", valid_env, _mut_consent(lambda c: c.__setitem__("live_actions_allowed", 0)), 1, "live_action_forbidden"),
            ("live_scope", valid_env, _mut_consent(lambda c: c.__setitem__("scope", "live_execution")), 1, "live_action_forbidden"),
            ("non_dict_consent", valid_env, "SECRET_STR", 1, "invalid_consent_type"),
            ("extra_field", valid_env, _mut_consent(lambda c: c.__setitem__("extra", "SECRET_EXTRA")), 1, "extra_consent_field"),
            ("missing_field", valid_env, _mut_consent(lambda c: c.pop("approved_fingerprint")), 1, "missing_consent_field"),
            ("bad_schema", valid_env, _mut_consent(lambda c: c.__setitem__("consent_schema", "wrong")), 1, "invalid_consent_schema"),
            ("bad_fp", valid_env, _mut_consent(lambda c: c.__setitem__("approved_fingerprint", "SECRET_FP")), 1, "plan_order_or_content_mismatch"),
        ]
        for label, env_doc, consent_doc, cur_rev, expected_reason in cases:
            with self.subTest(case=label):
                result, code = consent_check.check_envelope_consent(env_doc, consent_doc, cur_rev)
                raw = consent_check.serialize_consent_result(result)
                self.assertEqual(code, 2)
                self.assertEqual(result["status"], "rejected")
                self.assertEqual(result["reason"], expected_reason)
                self.assertIs(result["live_action_authorized"], False)
                self.assertNotIn("SECRET_", raw)

    def test_cli_demos_exit_codes_lf_and_no_echo(self) -> None:
        for args, exp_rc, exp_status, exp_reason in [
            (("--demo",), 0, "matched", "none"),
            (("--demo", "matched"), 0, "matched", "none"),
            (("--demo", "reordered_mismatch"), 2, "rejected", "plan_order_or_content_mismatch"),
            (("--demo", "stale"), 2, "rejected", "stale_consent"),
            (("--demo", "refused_plan"), 2, "rejected", "envelope_refused"),
            (("--demo", "live_forbidden"), 2, "rejected", "live_action_forbidden"),
            (("--demo", "SECRET_DEMO"), 2, "rejected", "unknown_demo"),
            ((), 2, "rejected", "invalid_argument"),
            (("--demo", "matched", "SECRET_EXTRA"), 2, "rejected", "invalid_argument"),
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
                self.assertIs(obj["live_action_authorized"], False)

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
        for case_name, exp_rc in (("matched", 0), ("stale", 2)):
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
        for filename in ("consent_check.py", "consent_cli.py"):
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
