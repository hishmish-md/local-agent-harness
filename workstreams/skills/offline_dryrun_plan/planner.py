"""Deterministic offline dry-run planner for fixed synthetic fixture skills."""

from __future__ import annotations

from dataclasses import dataclass
import re
from typing import Any, Literal

PLAN_SCHEMA = "offline_dryrun_plan_v1"
SUPPORTED_VERSION = 1

ALLOWED_STEP_KINDS: tuple[str, ...] = (
    "inspect_manifest",
    "validate_schema",
    "preview_output",
)
ALLOWED_TARGETS: tuple[str, ...] = (
    "fixture://skill/manifest",
    "fixture://skill/schema",
    "fixture://skill/preview",
)

_SKILL_REQUIRED_KEYS: frozenset[str] = frozenset({"skill_id", "version", "steps"})
_STEP_REQUIRED_KEYS: frozenset[str] = frozenset({"step_id", "kind", "target", "order"})
_ID_PATTERN = re.compile(r"^[a-z0-9][a-z0-9_-]{0,63}$")

PlanStatus = Literal["ok", "refused"]


@dataclass(frozen=True)
class PlannedStep:
    """Validated, read-only dry-run step with stable logical target."""

    order: int
    step_id: str
    kind: str
    target: str
    mode: str = "read_only"


@dataclass(frozen=True)
class DryRunPlan:
    """Deterministic dry-run plan or fixed refusal with zero raw input echo."""

    schema: str
    status: PlanStatus
    exit_code: int
    skill_id: str | None
    steps: tuple[PlannedStep, ...]
    reason: str


def _refuse(reason: str) -> DryRunPlan:
    return DryRunPlan(
        schema=PLAN_SCHEMA,
        status="refused",
        exit_code=2,
        skill_id=None,
        steps=(),
        reason=reason,
    )


def _is_strict_int(value: Any) -> bool:
    return isinstance(value, int) and not isinstance(value, bool)


def _validate_keys(mapping: dict[Any, Any], required: frozenset[str]) -> str | None:
    for key in mapping:
        if not isinstance(key, str):
            return "invalid_type"
    keys = set(mapping.keys())
    if keys - required:
        return "extra_field"
    if required - keys:
        return "missing_field"
    return None


def _validate_step(raw_step: Any) -> tuple[PlannedStep | None, str | None]:
    if not isinstance(raw_step, dict):
        return None, "invalid_type"
    key_err = _validate_keys(raw_step, _STEP_REQUIRED_KEYS)
    if key_err is not None:
        return None, key_err

    step_id = raw_step["step_id"]
    kind = raw_step["kind"]
    target = raw_step["target"]
    order = raw_step["order"]

    if not isinstance(step_id, str) or not isinstance(kind, str) or not isinstance(target, str):
        return None, "invalid_type"
    if not _is_strict_int(order):
        return None, "invalid_type"
    if not _ID_PATTERN.match(step_id):
        return None, "invalid_value"
    if order < 1:
        return None, "invalid_value"
    if kind not in ALLOWED_STEP_KINDS:
        return None, "unknown_step_kind"
    if target not in ALLOWED_TARGETS:
        return None, "unknown_target"

    return PlannedStep(order=order, step_id=step_id, kind=kind, target=target), None


def plan_dryrun(spec: Any) -> DryRunPlan:
    """Validate a synthetic fixture skill spec and return an ordered dry-run plan."""
    if not isinstance(spec, dict):
        return _refuse("invalid_type")
    key_err = _validate_keys(spec, _SKILL_REQUIRED_KEYS)
    if key_err is not None:
        return _refuse(key_err)

    skill_id = spec["skill_id"]
    version = spec["version"]
    raw_steps = spec["steps"]

    if not isinstance(skill_id, str):
        return _refuse("invalid_type")
    if not _ID_PATTERN.match(skill_id):
        return _refuse("invalid_value")
    if not _is_strict_int(version):
        return _refuse("invalid_type")
    if version != SUPPORTED_VERSION:
        return _refuse("unsupported_version")
    if not isinstance(raw_steps, (list, tuple)):
        return _refuse("invalid_type")
    if len(raw_steps) == 0:
        return _refuse("empty_steps")

    validated: list[PlannedStep] = []
    seen_ids: set[str] = set()
    seen_actions: set[tuple[str, str]] = set()
    seen_orders: set[int] = set()

    for raw_step in raw_steps:
        step, err = _validate_step(raw_step)
        if err is not None or step is None:
            return _refuse(err or "invalid_type")
        if step.step_id in seen_ids:
            return _refuse("duplicate_step_id")
        action_key = (step.kind, step.target)
        if action_key in seen_actions:
            return _refuse("duplicate_step_action")
        if step.order in seen_orders:
            return _refuse("duplicate_step_order")
        seen_ids.add(step.step_id)
        seen_actions.add(action_key)
        seen_orders.add(step.order)
        validated.append(step)

    ordered = tuple(
        sorted(validated, key=lambda s: (s.order, s.step_id, s.kind, s.target))
    )
    return DryRunPlan(
        schema=PLAN_SCHEMA,
        status="ok",
        exit_code=0,
        skill_id=skill_id,
        steps=ordered,
        reason="none",
    )
