"""Offline verifier CLI for offline_dryrun_golden_manifest_v1."""

from __future__ import annotations

import argparse
from dataclasses import dataclass, replace
import re
import sys
from typing import Any, Literal, NoReturn

_NORM = __file__.replace("\\", "/")
_DIR = _NORM.rsplit("/", 1)[0]
if _DIR not in sys.path:
    sys.path.insert(0, _DIR)

from cli import format_plan
from golden_manifest import GoldenCase, MANIFEST_SCHEMA, build_golden_manifest
from planner import plan_dryrun

VERIFIER_SCHEMA = "offline_dryrun_manifest_verify_v1"
_CASE_ID_RE = re.compile(r"^[a-z0-9][a-z0-9_-]{0,63}$")
VerifyStatus = Literal["ok", "drift", "error"]


@dataclass(frozen=True)
class ManifestVerifyReport:
    """Deterministic verification summary for a golden plan manifest."""

    schema: str
    manifest_schema: str
    status: VerifyStatus
    exit_code: int
    total_cases: int
    matched_cases: int
    mismatched_ids: tuple[str, ...]
    reason: str


class _SilentParser(argparse.ArgumentParser):
    def error(self, message: str) -> NoReturn:
        raise ValueError("invalid_cli_args")


def _error_report(reason: str) -> ManifestVerifyReport:
    return ManifestVerifyReport(
        schema=VERIFIER_SCHEMA,
        manifest_schema=MANIFEST_SCHEMA,
        status="error",
        exit_code=2,
        total_cases=0,
        matched_cases=0,
        mismatched_ids=(),
        reason=reason,
    )


def verify_manifest(cases: Any) -> ManifestVerifyReport:
    """Verify every golden case against plan_dryrun() and cli.format_plan()."""
    if not isinstance(cases, (list, tuple)) or len(cases) == 0:
        return _error_report("invalid_manifest")
    seen_ids: set[str] = set()
    mismatched: list[str] = []
    for entry in cases:
        if not isinstance(entry, GoldenCase):
            return _error_report("invalid_manifest_entry")
        if not isinstance(entry.case_id, str) or not _CASE_ID_RE.match(entry.case_id):
            return _error_report("invalid_case_id")
        if entry.case_id in seen_ids:
            return _error_report("duplicate_case_id")
        seen_ids.add(entry.case_id)
        actual_plan = plan_dryrun(entry.spec)
        actual_out = format_plan(actual_plan)
        if actual_plan != entry.expected_plan or actual_out != entry.expected_output:
            mismatched.append(entry.case_id)

    total = len(cases)
    ordered_mismatches = tuple(sorted(mismatched))
    if ordered_mismatches:
        return ManifestVerifyReport(
            schema=VERIFIER_SCHEMA,
            manifest_schema=MANIFEST_SCHEMA,
            status="drift",
            exit_code=1,
            total_cases=total,
            matched_cases=total - len(ordered_mismatches),
            mismatched_ids=ordered_mismatches,
            reason="golden_drift",
        )
    return ManifestVerifyReport(
        schema=VERIFIER_SCHEMA,
        manifest_schema=MANIFEST_SCHEMA,
        status="ok",
        exit_code=0,
        total_cases=total,
        matched_cases=total,
        mismatched_ids=(),
        reason="none",
    )


def format_report(report: ManifestVerifyReport) -> str:
    """Render a redacted deterministic manifest verification report."""
    if report.status == "error":
        return f"schema={report.schema} status=error reason={report.reason}"
    lines = [
        f"schema={report.schema} manifest={report.manifest_schema} "
        f"status={report.status} cases={report.total_cases} "
        f"matched={report.matched_cases} mismatches={len(report.mismatched_ids)}"
    ]
    for case_id in report.mismatched_ids:
        lines.append(f"mismatch={case_id}")
    return "\n".join(lines)


def _write_lf(text: str) -> None:
    payload = text + "\n"
    buf = getattr(sys.stdout, "buffer", None)
    if buf is not None:
        buf.write(payload.encode("utf-8"))
        buf.flush()
    else:
        sys.stdout.write(payload)


def main(argv: list[str] | None = None) -> int:
    parser = _SilentParser(
        prog="verify_manifest",
        add_help=True,
        description="Verify offline dry-run golden manifest against planner.",
    )
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--verify", action="store_true", help="Verify built-in golden manifest (exit 0).")
    group.add_argument("--demo-drift", action="store_true", help="Demo drift detection (exit 1).")
    group.add_argument("--demo-malformed", action="store_true", help="Demo malformed manifest refusal (exit 2).")
    try:
        args = parser.parse_args(argv)
    except ValueError:
        _write_lf(format_report(_error_report("invalid_cli_args")))
        return 2
    except SystemExit as exc:
        return 0 if exc.code == 0 else 2

    manifest = build_golden_manifest()
    if args.demo_drift:
        drifted = replace(manifest[0], expected_output="drifted")
        report = verify_manifest((drifted, *manifest[1:]))
    elif args.demo_malformed:
        report = verify_manifest((manifest[0], manifest[0]))
    else:
        report = verify_manifest(manifest)
    _write_lf(format_report(report))
    return report.exit_code


if __name__ == "__main__":
    raise SystemExit(main())
