"""Standalone offline CLI for F-NEON-01 / SKILL-DRYRUN-PLAN."""

from __future__ import annotations

import argparse
import sys
from typing import NoReturn

_NORM = __file__.replace("\\", "/")
_DIR = _NORM.rsplit("/", 1)[0]
if _DIR not in sys.path:
    sys.path.insert(0, _DIR)

from fixtures import (
    make_duplicate_step_fixture,
    make_extra_field_fixture,
    make_invalid_type_fixture,
    make_unknown_target_fixture,
    make_valid_fixture,
)
from planner import DryRunPlan, PLAN_SCHEMA, plan_dryrun

REFUSAL_MODES: tuple[str, ...] = (
    "unknown_target",
    "invalid_type",
    "duplicate",
    "extra_field",
)


class _SilentParser(argparse.ArgumentParser):
    """ArgumentParser that refuses invalid CLI args without echoing raw input."""

    def error(self, message: str) -> NoReturn:
        raise ValueError("invalid_cli_args")


def format_plan(plan: DryRunPlan) -> str:
    """Render a deterministic, redacted plain-text dry-run plan or refusal."""
    if plan.status == "refused":
        return f"schema={plan.schema} status=refused reason={plan.reason}"
    lines: list[str] = [
        f"schema={plan.schema} status=ok skill_id={plan.skill_id} steps={len(plan.steps)}"
    ]
    for step in plan.steps:
        lines.append(
            f"step={step.order} id={step.step_id} kind={step.kind} "
            f"target={step.target} mode={step.mode}"
        )
    return "\n".join(lines)


def run_demo(mode: str) -> tuple[int, str]:
    """Execute one built-in synthetic dry-run planner demo mode."""
    if mode == "valid":
        spec = make_valid_fixture()
    elif mode == "unknown_target":
        spec = make_unknown_target_fixture()
    elif mode == "invalid_type":
        spec = make_invalid_type_fixture()
    elif mode == "duplicate":
        spec = make_duplicate_step_fixture()
    elif mode == "extra_field":
        spec = make_extra_field_fixture()
    else:
        return 2, f"schema={PLAN_SCHEMA} status=refused reason=invalid_cli_args"
    plan = plan_dryrun(spec)
    return plan.exit_code, format_plan(plan)


def _build_parser() -> _SilentParser:
    parser = _SilentParser(
        prog="offline_dryrun_plan",
        add_help=True,
        description="Offline deterministic skill dry-run planner CLI.",
    )
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument(
        "--demo-valid",
        action="store_true",
        help="Run valid synthetic skill dry-run plan demo (exit 0).",
    )
    group.add_argument(
        "--demo-refusal",
        nargs="?",
        const="unknown_target",
        choices=REFUSAL_MODES,
        help="Run refusal demo (unknown_target, invalid_type, duplicate, extra_field; exit 2).",
    )
    return parser


def _write_lf(text: str) -> None:
    payload = text + "\n"
    buf = getattr(sys.stdout, "buffer", None)
    if buf is not None:
        buf.write(payload.encode("utf-8"))
        buf.flush()
    else:
        sys.stdout.write(payload)


def main(argv: list[str] | None = None) -> int:
    parser = _build_parser()
    try:
        args = parser.parse_args(argv)
    except ValueError:
        _write_lf(f"schema={PLAN_SCHEMA} status=refused reason=invalid_cli_args")
        return 2
    except SystemExit as exc:
        return 0 if exc.code == 0 else 2

    mode = "valid" if args.demo_valid else args.demo_refusal
    code, output = run_demo(mode)
    _write_lf(output)
    return code


if __name__ == "__main__":
    raise SystemExit(main())
