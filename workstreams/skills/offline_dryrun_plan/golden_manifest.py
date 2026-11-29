"""Golden inputs and expected plans manifest for offline_dryrun_plan."""

from __future__ import annotations

from dataclasses import dataclass
import sys
from typing import Any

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
from planner import DryRunPlan, PLAN_SCHEMA, PlannedStep

MANIFEST_SCHEMA = "offline_dryrun_golden_manifest_v1"


@dataclass(frozen=True)
class GoldenCase:
    """One inert golden input paired with its expected plan and CLI text."""

    case_id: str
    spec: Any
    expected_plan: DryRunPlan
    expected_output: str


def _refusal_case(case_id: str, spec: Any, reason: str) -> GoldenCase:
    return GoldenCase(
        case_id=case_id,
        spec=spec,
        expected_plan=DryRunPlan(
            schema=PLAN_SCHEMA,
            status="refused",
            exit_code=2,
            skill_id=None,
            steps=(),
            reason=reason,
        ),
        expected_output=f"schema={PLAN_SCHEMA} status=refused reason={reason}",
    )


def build_golden_manifest() -> tuple[GoldenCase, ...]:
    """Return deterministic golden inputs and expected dry-run plans."""
    valid_steps = (
        PlannedStep(1, "step-inspect", "inspect_manifest", "fixture://skill/manifest"),
        PlannedStep(2, "step-validate", "validate_schema", "fixture://skill/schema"),
        PlannedStep(3, "step-preview", "preview_output", "fixture://skill/preview"),
    )
    valid_out = "\n".join(
        (
            f"schema={PLAN_SCHEMA} status=ok skill_id=fixture-skill-alpha steps=3",
            "step=1 id=step-inspect kind=inspect_manifest target=fixture://skill/manifest mode=read_only",
            "step=2 id=step-validate kind=validate_schema target=fixture://skill/schema mode=read_only",
            "step=3 id=step-preview kind=preview_output target=fixture://skill/preview mode=read_only",
        )
    )
    single_spec = {
        "skill_id": "fixture-skill-beta",
        "version": 1,
        "steps": [
            {
                "step_id": "only-step",
                "kind": "inspect_manifest",
                "target": "fixture://skill/manifest",
                "order": 1,
            }
        ],
    }
    single_step = (
        PlannedStep(1, "only-step", "inspect_manifest", "fixture://skill/manifest"),
    )
    single_out = "\n".join(
        (
            f"schema={PLAN_SCHEMA} status=ok skill_id=fixture-skill-beta steps=1",
            "step=1 id=only-step kind=inspect_manifest target=fixture://skill/manifest mode=read_only",
        )
    )
    ok_step = {
        "step_id": "s1",
        "kind": "inspect_manifest",
        "target": "fixture://skill/manifest",
        "order": 1,
    }
    return (
        GoldenCase(
            case_id="golden-01-valid-ordered",
            spec=make_valid_fixture(),
            expected_plan=DryRunPlan(
                schema=PLAN_SCHEMA,
                status="ok",
                exit_code=0,
                skill_id="fixture-skill-alpha",
                steps=valid_steps,
                reason="none",
            ),
            expected_output=valid_out,
        ),
        GoldenCase(
            case_id="golden-02-valid-single-step",
            spec=single_spec,
            expected_plan=DryRunPlan(
                schema=PLAN_SCHEMA,
                status="ok",
                exit_code=0,
                skill_id="fixture-skill-beta",
                steps=single_step,
                reason="none",
            ),
            expected_output=single_out,
        ),
        _refusal_case("golden-03-refuse-unknown-target", make_unknown_target_fixture(), "unknown_target"),
        _refusal_case(
            "golden-04-refuse-unknown-kind",
            {"skill_id": "fixture-skill-alpha", "version": 1, "steps": [dict(ok_step, kind="exec_shell")]},
            "unknown_step_kind",
        ),
        _refusal_case("golden-05-refuse-invalid-type-bool", make_invalid_type_fixture(), "invalid_type"),
        _refusal_case(
            "golden-06-refuse-unsupported-version",
            {"skill_id": "fixture-skill-alpha", "version": 2, "steps": [ok_step]},
            "unsupported_version",
        ),
        _refusal_case("golden-07-refuse-duplicate-step-id", make_duplicate_step_fixture(), "duplicate_step_id"),
        _refusal_case(
            "golden-08-refuse-duplicate-action",
            {"skill_id": "fixture-skill-alpha", "version": 1, "steps": [ok_step, dict(ok_step, step_id="s2", order=2)]},
            "duplicate_step_action",
        ),
        _refusal_case(
            "golden-09-refuse-duplicate-order",
            {
                "skill_id": "fixture-skill-alpha",
                "version": 1,
                "steps": [
                    ok_step,
                    {"step_id": "s2", "kind": "validate_schema", "target": "fixture://skill/schema", "order": 1},
                ],
            },
            "duplicate_step_order",
        ),
        _refusal_case("golden-10-refuse-extra-field", make_extra_field_fixture(), "extra_field"),
        _refusal_case("golden-11-refuse-missing-field", {"skill_id": "fixture-skill-alpha", "version": 1}, "missing_field"),
        _refusal_case("golden-12-refuse-empty-steps", {"skill_id": "fixture-skill-alpha", "version": 1, "steps": []}, "empty_steps"),
    )
