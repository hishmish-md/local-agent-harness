"""Read-only versioned JSON envelope adapter over offline_dryrun_plan."""

from __future__ import annotations

import json
import sys
from typing import Any, Callable

_NORM = __file__.replace("\\", "/")
_DIR = _NORM.rsplit("/", 1)[0]
_PLANNER_DIR = _DIR.rsplit("/", 1)[0] + "/offline_dryrun_plan"
if _PLANNER_DIR not in sys.path:
    sys.path.append(_PLANNER_DIR)

from fixtures import (
    make_duplicate_step_fixture,
    make_extra_field_fixture,
    make_invalid_type_fixture,
    make_unknown_target_fixture,
    make_valid_fixture,
)
from planner import PLAN_SCHEMA, DryRunPlan, PlannedStep, plan_dryrun

ENVELOPE_SCHEMA = "dryrun_plan_envelope_v1"
ENVELOPE_VERSION = 1
EXECUTION_MODE = "simulated_not_executed"

DEMO_ALIASES: tuple[str, ...] = (
    "valid",
    "reordered",
    "refused_unknown_target",
    "refused_invalid_type",
    "refused_duplicate",
    "refused_extra_field",
)

_ALLOWED_REFUSAL_REASONS: frozenset[str] = frozenset(
    {
        "invalid_type",
        "extra_field",
        "missing_field",
        "invalid_value",
        "unknown_step_kind",
        "unknown_target",
        "unsupported_version",
        "empty_steps",
        "duplicate_step_id",
        "duplicate_step_action",
        "duplicate_step_order",
        "planner_refused",
        "interface_mismatch",
        "unknown_alias",
        "invalid_argument",
    }
)


def make_reordered_control_fixture() -> dict[str, Any]:
    """Positive reordered-input control with distinct planner step order."""
    return {
        "skill_id": "fixture-skill-alpha",
        "version": 1,
        "steps": [
            {
                "step_id": "step-preview",
                "kind": "preview_output",
                "target": "fixture://skill/preview",
                "order": 3,
            },
            {
                "step_id": "step-validate",
                "kind": "validate_schema",
                "target": "fixture://skill/schema",
                "order": 1,
            },
            {
                "step_id": "step-inspect",
                "kind": "inspect_manifest",
                "target": "fixture://skill/manifest",
                "order": 2,
            },
        ],
    }


_FixtureBuilder = Callable[[], dict[str, Any]]
_DEMO_BUILDERS: dict[str, _FixtureBuilder] = {
    "valid": make_valid_fixture,
    "reordered": make_reordered_control_fixture,
    "refused_unknown_target": make_unknown_target_fixture,
    "refused_invalid_type": make_invalid_type_fixture,
    "refused_duplicate": make_duplicate_step_fixture,
    "refused_extra_field": make_extra_field_fixture,
}


def refuse_envelope(
    reason: str,
    alias: str | None = None,
) -> tuple[dict[str, Any], int]:
    """Return a fixed refusal JSON envelope with no steps and no raw echo."""
    safe_reason = reason if reason in _ALLOWED_REFUSAL_REASONS else "invalid_argument"
    safe_alias = alias if isinstance(alias, str) and alias in DEMO_ALIASES else None
    payload: dict[str, Any] = {
        "schema": ENVELOPE_SCHEMA,
        "schema_version": ENVELOPE_VERSION,
        "planner_schema": PLAN_SCHEMA,
        "alias": safe_alias,
        "status": "refused",
        "exit_code": 2,
        "simulated": True,
        "executed": False,
        "execution_mode": EXECUTION_MODE,
        "skill_id": None,
        "reason": safe_reason,
        "steps": [],
    }
    return payload, 2


def _step_to_dict(step: Any) -> dict[str, Any] | None:
    if not isinstance(step, PlannedStep):
        return None
    if step.mode != "read_only":
        return None
    return {
        "order": step.order,
        "step_id": step.step_id,
        "kind": step.kind,
        "target": step.target,
        "mode": step.mode,
    }


def build_envelope(alias: str, spec: Any) -> tuple[dict[str, Any], int]:
    """Wrap offline_dryrun_plan.plan_dryrun read-only into a versioned envelope."""
    if not isinstance(alias, str) or alias not in DEMO_ALIASES:
        return refuse_envelope("unknown_alias")

    plan = plan_dryrun(spec)
    if not isinstance(plan, DryRunPlan) or plan.schema != PLAN_SCHEMA:
        return refuse_envelope("interface_mismatch", alias=alias)

    if plan.status != "ok" or plan.exit_code != 0:
        reason = plan.reason if plan.reason in _ALLOWED_REFUSAL_REASONS else "planner_refused"
        return refuse_envelope(reason, alias=alias)

    steps: list[dict[str, Any]] = []
    for step in plan.steps:
        step_payload = _step_to_dict(step)
        if step_payload is None:
            return refuse_envelope("interface_mismatch", alias=alias)
        steps.append(step_payload)

    payload: dict[str, Any] = {
        "schema": ENVELOPE_SCHEMA,
        "schema_version": ENVELOPE_VERSION,
        "planner_schema": PLAN_SCHEMA,
        "alias": alias,
        "status": "ok",
        "exit_code": 0,
        "simulated": True,
        "executed": False,
        "execution_mode": EXECUTION_MODE,
        "skill_id": plan.skill_id,
        "reason": "none",
        "steps": steps,
    }
    return payload, 0


def build_demo_envelope(alias: str) -> tuple[dict[str, Any], int]:
    """Build an envelope for a fixed built-in fixture alias."""
    if not isinstance(alias, str) or alias not in _DEMO_BUILDERS:
        return refuse_envelope("unknown_alias")
    return build_envelope(alias, _DEMO_BUILDERS[alias]())


def serialize_envelope(payload: dict[str, Any]) -> str:
    """Serialize an envelope deterministically without re-sorting keys."""
    return json.dumps(payload, indent=2, sort_keys=False)
