"""Offline unittest suite for offline_dryrun_golden_manifest_v1."""

from __future__ import annotations

import ast
import contextlib
from dataclasses import replace
import io
import sys
import unittest

_NORM = __file__.replace("\\", "/")
_DIR = _NORM.rsplit("/", 1)[0]
if _DIR not in sys.path:
    sys.path.insert(0, _DIR)

import cli
import golden_manifest
import planner
import verify_manifest


class TestGoldenManifest(unittest.TestCase):
    def test_builtin_golden_manifest_passes_all_cases(self) -> None:
        manifest = golden_manifest.build_golden_manifest()
        self.assertEqual(len(manifest), 12)
        ids = [c.case_id for c in manifest]
        self.assertEqual(ids, sorted(ids))
        self.assertEqual(len(set(ids)), len(ids))

        report = verify_manifest.verify_manifest(manifest)
        self.assertEqual(report.status, "ok")
        self.assertEqual(report.exit_code, 0)
        self.assertEqual(report.total_cases, 12)
        self.assertEqual(report.matched_cases, 12)
        self.assertEqual(report.mismatched_ids, ())
        self.assertEqual(report.reason, "none")

    def test_each_golden_case_matches_planner_and_formatter(self) -> None:
        for entry in golden_manifest.build_golden_manifest():
            with self.subTest(case_id=entry.case_id):
                actual_plan = planner.plan_dryrun(entry.spec)
                actual_out = cli.format_plan(actual_plan)
                self.assertEqual(actual_plan, entry.expected_plan)
                self.assertEqual(actual_out, entry.expected_output)
                self.assertNotIn("/etc/secret-host-path", actual_out)
                self.assertNotIn("do-not-echo-token", actual_out)

    def test_drift_detection_catches_plan_and_output_mutations(self) -> None:
        manifest = golden_manifest.build_golden_manifest()
        mut_plan = replace(
            manifest[2],
            expected_plan=replace(manifest[2].expected_plan, reason="wrong_reason"),
        )
        mut_out = replace(manifest[0], expected_output="drifted-output")
        report = verify_manifest.verify_manifest((mut_plan, mut_out, *manifest[3:]))
        self.assertEqual(report.status, "drift")
        self.assertEqual(report.exit_code, 1)
        self.assertEqual(report.reason, "golden_drift")
        self.assertEqual(
            report.mismatched_ids,
            (manifest[0].case_id, manifest[2].case_id),
        )
        rendered = verify_manifest.format_report(report)
        self.assertNotIn("drifted-output", rendered)
        self.assertNotIn("/etc/secret-host-path", rendered)

    def test_malformed_manifest_refusal_matrix(self) -> None:
        manifest = golden_manifest.build_golden_manifest()
        bad_id_case = replace(manifest[0], case_id="../SECRET_ESCAPE")
        cases: list[tuple[str, object, str]] = [
            ("none_manifest", None, "invalid_manifest"),
            ("empty_manifest", (), "invalid_manifest"),
            ("wrong_entry_type", ("not-a-case",), "invalid_manifest_entry"),
            ("invalid_case_id", (bad_id_case,), "invalid_case_id"),
            ("duplicate_case_id", (manifest[0], manifest[0]), "duplicate_case_id"),
        ]
        for name, raw, expected_reason in cases:
            with self.subTest(case=name):
                report = verify_manifest.verify_manifest(raw)
                self.assertEqual(report.status, "error")
                self.assertEqual(report.exit_code, 2)
                self.assertEqual(report.reason, expected_reason)
                rendered = verify_manifest.format_report(report)
                self.assertNotIn("SECRET_ESCAPE", rendered)

    def test_verifier_cli_modes_and_no_echo(self) -> None:
        cases = [
            ([], 0, "status=ok cases=12 matched=12 mismatches=0"),
            (["--verify"], 0, "status=ok cases=12 matched=12 mismatches=0"),
            (["--demo-drift"], 1, "mismatch=golden-01-valid-ordered"),
            (["--demo-malformed"], 2, "reason=duplicate_case_id"),
            (["--unknown-SECRET"], 2, "reason=invalid_cli_args"),
        ]
        for argv, expected_rc, expected_text in cases:
            with self.subTest(argv=argv):
                buf = io.StringIO()
                with contextlib.redirect_stdout(buf):
                    rc = verify_manifest.main(argv)
                out = buf.getvalue()
                self.assertEqual(rc, expected_rc)
                self.assertIn(expected_text, out)
                self.assertNotIn("SECRET", out)

    def test_static_ast_manifest_modules_safe(self) -> None:
        forbidden_mods = {"os", "pathlib", "subprocess", "socket", "urllib", "http", "shutil"}
        forbidden_calls = {"open", "exec", "eval", "__import__", "compile"}
        for filename in ("golden_manifest.py", "verify_manifest.py"):
            with open(f"{_DIR}/{filename}", encoding="utf-8") as fh:
                tree = ast.parse(fh.read(), filename=filename)
            for node in ast.walk(tree):
                if isinstance(node, ast.Import):
                    for alias in node.names:
                        self.assertNotIn(alias.name.split(".")[0], forbidden_mods)
                elif isinstance(node, ast.ImportFrom) and node.module:
                    self.assertNotIn(node.module.split(".")[0], forbidden_mods)
                elif isinstance(node, ast.Call) and isinstance(node.func, ast.Name):
                    self.assertNotIn(node.func.id, forbidden_calls)


if __name__ == "__main__":
    unittest.main()
