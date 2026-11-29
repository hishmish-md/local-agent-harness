"""Offline unittest suite for F-NEON-01 / SKILL-DRYRUN-PLAN."""

from __future__ import annotations

import ast
import contextlib
import io
import sys
import unittest

_NORM = __file__.replace("\\", "/")
_DIR = _NORM.rsplit("/", 1)[0]
if _DIR not in sys.path:
    sys.path.insert(0, _DIR)

import cli
import fixtures
import planner


def _step(step_id: str, kind: str, target: str, order: int) -> dict[str, object]:
    return {"step_id": step_id, "kind": kind, "target": target, "order": order}


def _spec(steps: list[object], **overrides: object) -> dict[str, object]:
    base: dict[str, object] = {"skill_id": "fixture-skill-alpha", "version": 1, "steps": steps}
    base.update(overrides)
    return base


class TestOfflineDryRunPlan(unittest.TestCase):
    def test_valid_plan_deterministic_ordering(self) -> None:
        spec_a = fixtures.make_valid_fixture()
        spec_b = dict(spec_a, steps=list(reversed(spec_a["steps"])))
        plan_a = planner.plan_dryrun(spec_a)
        plan_b = planner.plan_dryrun(spec_b)
        self.assertEqual(plan_a, plan_b)
        self.assertEqual(plan_a.schema, planner.PLAN_SCHEMA)
        self.assertEqual(plan_a.status, "ok")
        self.assertEqual(plan_a.exit_code, 0)
        self.assertEqual(plan_a.reason, "none")
        self.assertEqual([s.order for s in plan_a.steps], [1, 2, 3])
        self.assertEqual(
            [s.step_id for s in plan_a.steps],
            ["step-inspect", "step-validate", "step-preview"],
        )
        self.assertTrue(all(s.mode == "read_only" for s in plan_a.steps))

    def test_refusal_edge_matrix(self) -> None:
        ok_step = _step("s1", "inspect_manifest", "fixture://skill/manifest", 1)
        cases: list[tuple[str, object, str]] = [
            ("none_spec", None, "invalid_type"),
            ("list_spec", [ok_step], "invalid_type"),
            ("non_str_key", {1: "bad"}, "invalid_type"),
            ("extra_top_field", fixtures.make_extra_field_fixture(), "extra_field"),
            ("missing_top_field", {"skill_id": "fixture-skill-alpha", "version": 1}, "missing_field"),
            ("skill_id_int", _spec([ok_step], skill_id=123), "invalid_type"),
            ("skill_id_traversal", _spec([ok_step], skill_id="../escape"), "invalid_value"),
            ("version_bool_true", fixtures.make_invalid_type_fixture(), "invalid_type"),
            ("version_bool_false", _spec([ok_step], version=False), "invalid_type"),
            ("version_unsupported", _spec([ok_step], version=2), "unsupported_version"),
            ("empty_steps", _spec([]), "empty_steps"),
            ("steps_not_seq", _spec("not-a-list"), "invalid_type"),
            ("step_not_dict", _spec(["bad-step"]), "invalid_type"),
            ("step_extra_field", _spec([dict(ok_step, extra="leak")]), "extra_field"),
            ("step_missing_field", _spec([{"step_id": "s1", "kind": "inspect_manifest"}]), "missing_field"),
            ("order_bool", _spec([_step("s1", "inspect_manifest", "fixture://skill/manifest", True)]), "invalid_type"),
            ("order_zero", _spec([_step("s1", "inspect_manifest", "fixture://skill/manifest", 0)]), "invalid_value"),
            ("order_negative", _spec([_step("s1", "inspect_manifest", "fixture://skill/manifest", -1)]), "invalid_value"),
            ("unknown_kind", _spec([_step("s1", "exec_shell", "fixture://skill/manifest", 1)]), "unknown_step_kind"),
            ("host_unix_target", fixtures.make_unknown_target_fixture(), "unknown_target"),
            ("host_win_target", _spec([_step("s1", "inspect_manifest", "C:\\Windows\\win.ini", 1)]), "unknown_target"),
            ("dup_step_id", fixtures.make_duplicate_step_fixture(), "duplicate_step_id"),
            (
                "dup_action",
                _spec([ok_step, _step("s2", "inspect_manifest", "fixture://skill/manifest", 2)]),
                "duplicate_step_action",
            ),
            (
                "dup_order",
                _spec([ok_step, _step("s2", "validate_schema", "fixture://skill/schema", 1)]),
                "duplicate_step_order",
            ),
        ]
        for name, spec, expected_reason in cases:
            with self.subTest(case=name):
                result = planner.plan_dryrun(spec)
                self.assertEqual(result.status, "refused")
                self.assertEqual(result.exit_code, 2)
                self.assertEqual(result.reason, expected_reason)
                self.assertIsNone(result.skill_id)
                self.assertEqual(result.steps, ())

    def test_no_raw_input_echo_on_refusal(self) -> None:
        sentinels = (
            "SECRET_TARGET_XYZ",
            "SECRET_EXTRA_KEY",
            "SECRET_EXTRA_VAL",
            "SECRET_KIND_ABC",
        )
        bad_specs = [
            _spec([_step("s1", "inspect_manifest", "SECRET_TARGET_XYZ", 1)]),
            _spec([_step("s1", "SECRET_KIND_ABC", "fixture://skill/manifest", 1)]),
            _spec([_step("s1", "inspect_manifest", "fixture://skill/manifest", 1)], SECRET_EXTRA_KEY="SECRET_EXTRA_VAL"),
        ]
        for spec in bad_specs:
            rendered = cli.format_plan(planner.plan_dryrun(spec))
            for token in sentinels:
                self.assertNotIn(token, rendered)

    def test_cli_demos_and_invalid_args(self) -> None:
        cases = [
            (["--demo-valid"], 0, "status=ok"),
            (["--demo-refusal"], 2, "reason=unknown_target"),
            (["--demo-refusal", "invalid_type"], 2, "reason=invalid_type"),
            (["--demo-refusal", "duplicate"], 2, "reason=duplicate_step_id"),
            (["--demo-refusal", "extra_field"], 2, "reason=extra_field"),
            (["--unknown-flag-SECRET"], 2, "reason=invalid_cli_args"),
        ]
        for argv, expected_rc, expected_text in cases:
            with self.subTest(argv=argv):
                buf = io.StringIO()
                with contextlib.redirect_stdout(buf):
                    rc = cli.main(argv)
                out = buf.getvalue()
                self.assertEqual(rc, expected_rc)
                self.assertIn(expected_text, out)
                self.assertNotIn("SECRET", out)
                self.assertNotIn("/etc/secret-host-path", out)
                self.assertNotIn("do-not-echo-token", out)

    def test_static_ast_no_host_or_exec_imports(self) -> None:
        forbidden_mods = {"os", "pathlib", "subprocess", "socket", "urllib", "http", "shutil"}
        forbidden_calls = {"open", "exec", "eval", "__import__", "compile"}
        for filename in ("fixtures.py", "planner.py", "cli.py"):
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
