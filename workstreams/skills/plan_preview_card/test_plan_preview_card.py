"""Offline regression tests for PLAN-PREVIEW-CARD (plan_preview_card_v1)."""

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

import preview_card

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


class TestPlanPreviewCard(unittest.TestCase):
    def test_exact_wording_valid_and_reordered_cards(self) -> None:
        card, code = preview_card.run_card_demo("valid")
        self.assertEqual(code, 0)
        self.assertEqual(card["status"], "preview_ready")
        self.assertIs(card["execution_triggered"], False)
        self.assertIs(card["live_action_authorized"], False)
        self.assertIs(card["simulated"], True)
        self.assertIs(card["executed"], False)
        expected_text = "\n".join(
            [
                "Plan Preview Card (plan_preview_card_v1)",
                "Status: Preview ready (simulated only, not executed)",
                "Execution: Not triggered (live actions not authorized)",
                "Recommendation: Review simulated read-only steps before any separate approval",
                "Skill: fixture-skill-alpha",
                "Alias: valid",
                "Step Count: 3",
                "Steps:",
                "  1. step-inspect | inspect_manifest | fixture://skill/manifest [read_only]",
                "  2. step-validate | validate_schema | fixture://skill/schema [read_only]",
                "  3. step-preview | preview_output | fixture://skill/preview [read_only]",
            ]
        )
        self.assertEqual(preview_card.render_card_text(card), expected_text)

        reord, rcode = preview_card.run_card_demo("reordered")
        self.assertEqual(rcode, 0)
        self.assertIn(
            "  1. step-validate | validate_schema | fixture://skill/schema [read_only]",
            preview_card.render_card_text(reord),
        )

    def test_exact_wording_refused_and_stale_cards(self) -> None:
        for case_name, exp_reason in (("stale", "stale_consent"), ("refused", "envelope_refused")):
            with self.subTest(case=case_name):
                card, code = preview_card.run_card_demo(case_name)
                self.assertEqual(code, 2)
                self.assertEqual(card["status"], "refused")
                self.assertEqual(card["steps"], [])
                self.assertIs(card["execution_triggered"], False)
                self.assertIs(card["live_action_authorized"], False)
                expected_text = "\n".join(
                    [
                        "Plan Preview Card (plan_preview_card_v1)",
                        "Status: Preview unavailable (refused)",
                        "Execution: Not triggered (live actions not authorized)",
                        "Recommendation: Do not proceed; inspect refusal reason code",
                        f"Reason: {exp_reason}",
                        "Step Count: 0",
                    ]
                )
                self.assertEqual(preview_card.render_card_text(card), expected_text)

    def test_evidence_controls_override_fixed_valid_alias(self) -> None:
        valid_env, _ = preview_card.build_demo_envelope("valid")
        reord_env, _ = preview_card.build_demo_envelope("reordered")
        valid_consent = preview_card.make_synthetic_consent(valid_env, revision=1)
        reord_consent = preview_card.make_synthetic_consent(reord_env, revision=1)

        missing_sim = copy.deepcopy(valid_env)
        missing_sim.pop("simulated")
        card1, code1 = preview_card.build_preview_card(missing_sim, valid_consent, current_revision=1)
        self.assertEqual(code1, 2)
        self.assertEqual(card1["reason"], "invalid_envelope")
        self.assertEqual(card1["steps"], [])

        card2, code2 = preview_card.build_preview_card(valid_env, reord_consent, current_revision=1)
        self.assertEqual(code2, 2)
        self.assertEqual(card2["reason"], "plan_order_or_content_mismatch")
        self.assertEqual(card2["steps"], [])

        rej, rc = preview_card.refuse_card("SECRET_REASON", alias="SECRET_ALIAS")
        self.assertEqual(rc, 2)
        self.assertEqual(rej["reason"], "invalid_argument")
        self.assertNotIn("SECRET_", preview_card.render_card_json(rej))

    def test_cli_text_json_exit_codes_lf_and_no_echo(self) -> None:
        for args, exp_rc, needle in [
            (("--demo",), 0, "Status: Preview ready (simulated only, not executed)"),
            (("--demo", "valid"), 0, "Alias: valid"),
            (("--demo", "reordered"), 0, "Alias: reordered"),
            (("--demo", "stale"), 2, "Reason: stale_consent"),
            (("--demo", "refused"), 2, "Reason: envelope_refused"),
            (("--demo", "SECRET_BAD"), 2, "Reason: unknown_demo"),
            (("--demo", "valid", "--format", "SECRET_FMT"), 2, "Reason: invalid_argument"),
            ((), 2, "Reason: invalid_argument"),
        ]:
            with self.subTest(args=args):
                proc = _run_cli(*args)
                self.assertEqual(proc.returncode, exp_rc)
                self.assertEqual(proc.stderr, b"")
                self.assertNotIn(b"\r\n", proc.stdout)
                text = proc.stdout.decode("utf-8")
                self.assertIn(needle, text)
                self.assertNotIn("SECRET_", text)

        for case_name, exp_rc, exp_status in (("valid", 0, "preview_ready"), ("refused", 2, "refused")):
            proc = _run_cli("--demo", case_name, "--format", "json")
            self.assertEqual(proc.returncode, exp_rc)
            self.assertEqual(proc.stderr, b"")
            obj = json.loads(proc.stdout.decode("utf-8"))
            self.assertEqual(obj["status"], exp_status)
            self.assertIs(obj["execution_triggered"], False)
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
        for case_name, exp_rc in (("valid", 0), ("stale", 2), ("refused", 2)):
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
        for filename in ("preview_card.py", "cli.py"):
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
