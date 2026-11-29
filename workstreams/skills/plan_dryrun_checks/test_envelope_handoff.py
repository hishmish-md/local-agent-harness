"""Offline regression tests for ENVELOPE-HANDOFF (envelope_handoff_bundle_v1)."""

from __future__ import annotations

import ast
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

_DIR = Path(__file__).resolve().parent
_SKILLS_DIR = _DIR.parent
if str(_DIR) not in sys.path:
    sys.path.insert(0, str(_DIR))

import handoff_bundle

_CLI = _DIR / "handoff_cli.py"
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


def _run_cli(cli_path: Path, *args: str, cwd: Path | None = None) -> subprocess.CompletedProcess[bytes]:
    return subprocess.run(
        [sys.executable, "-B", str(cli_path), *args],
        cwd=str(cwd) if cwd is not None else None,
        capture_output=True,
        check=False,
    )


class TestEnvelopeHandoff(unittest.TestCase):
    def test_all_bundle_scenarios_and_invariants(self) -> None:
        payload, code = handoff_bundle.run_handoff_demo("all")
        self.assertEqual(code, 0)
        self.assertEqual(payload["schema"], "envelope_handoff_bundle_v1")
        self.assertEqual(payload["status"], "ok")
        self.assertIs(payload["relocation_safe"], True)
        self.assertIs(payload["simulated"], True)
        self.assertIs(payload["executed"], False)
        self.assertIs(payload["live_action_authorized"], False)
        scenarios = payload["scenarios"]
        self.assertEqual([s["scenario"] for s in scenarios], ["valid", "stale", "refused"])
        self.assertEqual(scenarios[0]["status"], "ready_simulated")
        self.assertEqual(scenarios[0]["step_count"], 3)
        self.assertEqual(scenarios[1]["status"], "blocked")
        self.assertEqual(scenarios[1]["reason"], "stale_consent")
        self.assertEqual(scenarios[1]["step_count"], 0)
        self.assertEqual(scenarios[2]["status"], "blocked")
        self.assertEqual(scenarios[2]["reason"], "envelope_refused")
        self.assertEqual(scenarios[2]["step_count"], 0)
        self.assertTrue(all(s["live_action_authorized"] is False for s in scenarios))

    def test_single_scenarios_and_sanitization(self) -> None:
        for name, exp_rc, exp_status, exp_reason in [
            ("valid", 0, "ready_simulated", "none"),
            ("stale", 2, "blocked", "stale_consent"),
            ("refused", 2, "blocked", "envelope_refused"),
            ("SECRET_BAD", 2, "rejected", "unknown_demo"),
        ]:
            with self.subTest(name=name):
                payload, code = handoff_bundle.run_handoff_demo(name)
                raw = handoff_bundle.serialize_handoff(payload)
                self.assertEqual(code, exp_rc)
                self.assertEqual(payload["status"], exp_status)
                self.assertEqual(payload["reason"], exp_reason)
                self.assertIs(payload["live_action_authorized"], False)
                self.assertNotIn("SECRET_", raw)

        rej, rc = handoff_bundle.reject_handoff("SECRET_REASON")
        self.assertEqual(rc, 2)
        self.assertEqual(rej["reason"], "invalid_argument")
        self.assertNotIn("SECRET_REASON", handoff_bundle.serialize_handoff(rej))

    def test_relocated_bundle_byte_exact_parity_and_no_host_paths(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            reloc_root = Path(tmp) / "relocated_tester_bundle"
            for pkg in ("offline_dryrun_plan", "dryrun_plan_envelope", "plan_dryrun_checks"):
                shutil.copytree(_SKILLS_DIR / pkg, reloc_root / pkg)
            other_cwd = Path(tmp) / "outside_cwd"
            other_cwd.mkdir()
            reloc_cli = reloc_root / "plan_dryrun_checks" / "handoff_cli.py"

            for args, exp_rc, exp_status, exp_reason in [
                (("--demo",), 0, "ok", "none"),
                (("--demo", "all"), 0, "ok", "none"),
                (("--demo", "valid"), 0, "ready_simulated", "none"),
                (("--demo", "stale"), 2, "blocked", "stale_consent"),
                (("--demo", "refused"), 2, "blocked", "envelope_refused"),
                (("--demo", "SECRET_UNKNOWN"), 2, "rejected", "unknown_demo"),
                ((), 2, "rejected", "invalid_argument"),
                (("--demo", "all", "SECRET_EXTRA"), 2, "rejected", "invalid_argument"),
            ]:
                with self.subTest(args=args):
                    p_repo = _run_cli(_CLI, *args)
                    p_rel = _run_cli(reloc_cli, *args, cwd=other_cwd)
                    self.assertEqual(p_repo.returncode, exp_rc)
                    self.assertEqual(p_rel.returncode, exp_rc)
                    self.assertEqual(p_repo.stderr, b"")
                    self.assertEqual(p_rel.stderr, b"")
                    self.assertEqual(p_repo.stdout, p_rel.stdout)
                    self.assertNotIn(b"\r\n", p_rel.stdout)
                    text = p_rel.stdout.decode("utf-8")
                    self.assertNotIn("SECRET_", text)
                    self.assertNotIn(str(reloc_root), text)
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
        for case_name, exp_rc in (("all", 0), ("stale", 2), ("refused", 2)):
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
        for filename in ("handoff_bundle.py", "handoff_cli.py"):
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
