"""Read-only validator for dryrun_plan_envelope_v1 payloads."""

from __future__ import annotations

import json
import sys
from typing import Any

_NORM = __file__.replace("\\", "/")
_DIR = _NORM.rsplit("/", 1)[0]
_SKILLS_DIR = _DIR.rsplit("/", 1)[0]
for _dep in (_SKILLS_DIR + "/dryrun_plan_envelope", _SKILLS_DIR + "/offline_dryrun_plan"):
    if _dep not in sys.path:
        sys.path.append(_dep)

from envelope import (
    DEMO_ALIASES,
    ENVELOPE_SCHEMA,
    ENVELOPE_VERSION,
    EXECUTION_MODE,
    build_demo_envelope,
)
from planner import ALLOWED_STEP_KINDS, ALLOWED_TARGETS, PLAN_SCHEMA

VALIDATION_SCHEMA = "envelope_validation_v1"
VALIDATE_DEMO_CASES: tuple[str, ...] = (
    "valid",
    "reordered",
    "refused",
    "missing_simulated",
    "invalid_alias",
    "malformed_steps",
)
_ENVELOPE_KEYS: frozenset[str] = frozenset(
    {
        "schema",
        "schema_version",
        "planner_schema",
        "alias",
        "status",
        "exit_code",
        "simulated",
        "executed",
        "execution_mode",
        "skill_id",
        "reason",
        "steps",
    }
)
_STEP_KEYS: frozenset[str] = frozenset({"order", "step_id", "kind", "target", "mode"})
_ALLOWED_REASONS: frozenset[str] = frozenset(
    {
        "invalid_envelope_type",
        "missing_simulated_flag",
        "invalid_executed_flag",
        "invalid_execution_mode",
        "invalid_schema",
        "invalid_alias",
        "missing_field",
        "extra_field",
        "envelope_refused",
        "invalid_status",
        "malformed_steps",
        "unknown_demo",
        "invalid_argument",
    }
)


def _is_strict_int(value: Any) -> bool:
    return isinstance(value, int) and not isinstance(value, bool)


def reject_validation(reason: str, alias: Any = None) -> tuple[dict[str, Any], int]:
    """Build a fixed rejection result with zero raw input echo."""
    safe_reason = reason if reason in _ALLOWED_REASONS else "invalid_argument"
    safe_alias = alias if isinstance(alias, str) and alias in DEMO_ALIASES else None
    payload: dict[str, Any] = {
        "schema": VALIDATION_SCHEMA,
        "status": "rejected",
        "exit_code": 2,
        "alias": safe_alias,
        "skill_id": None,
        "step_count": 0,
        "simulated": True,
        "executed": False,
        "reason": safe_reason,
    }
    return payload, 2


def _validate_steps(raw_steps: Any) -> bool:
    if not isinstance(raw_steps, (list, tuple)) or len(raw_steps) == 0:
        return False
    prev_order = 0
    seen_ids: set[str] = set()
    seen_actions: set[tuple[str, str]] = set()
    for item in raw_steps:
        if not isinstance(item, dict) or set(item.keys()) != _STEP_KEYS:
            return False
        order = item["order"]
        step_id = item["step_id"]
        kind = item["kind"]
        target = item["target"]
        mode = item["mode"]
        if not _is_strict_int(order) or order <= prev_order:
            return False
        if not isinstance(step_id, str) or not step_id or step_id in seen_ids:
            return False
        if not isinstance(kind, str) or kind not in ALLOWED_STEP_KINDS:
            return False
        if not isinstance(target, str) or target not in ALLOWED_TARGETS:
            return False
        if mode != "read_only":
            return False
        action = (kind, target)
        if action in seen_actions:
            return False
        prev_order = order
        seen_ids.add(step_id)
        seen_actions.add(action)
    return True


def validate_envelope_payload(payload: Any) -> tuple[dict[str, Any], int]:
    """Validate a dryrun_plan_envelope_v1 dict and return (result, exit_code)."""
    if not isinstance(payload, dict):
        return reject_validation("invalid_envelope_type")
    if any(not isinstance(k, str) for k in payload):
        return reject_validation("invalid_envelope_type")

    alias = payload.get("alias")
    if "simulated" not in payload or payload["simulated"] is not True:
        return reject_validation("missing_simulated_flag", alias=alias)
    if "executed" not in payload or payload["executed"] is not False:
        return reject_validation("invalid_executed_flag", alias=alias)
    if payload.get("execution_mode") != EXECUTION_MODE:
        return reject_validation("invalid_execution_mode", alias=alias)

    keys = set(payload.keys())
    if keys - _ENVELOPE_KEYS:
        return reject_validation("extra_field", alias=alias)
    if _ENVELOPE_KEYS - keys:
        return reject_validation("missing_field", alias=alias)

    if (
        payload["schema"] != ENVELOPE_SCHEMA
        or not _is_strict_int(payload["schema_version"])
        or payload["schema_version"] != ENVELOPE_VERSION
        or payload["planner_schema"] != PLAN_SCHEMA
    ):
        return reject_validation("invalid_schema", alias=alias)

    if not isinstance(alias, str) or alias not in DEMO_ALIASES:
        return reject_validation("invalid_alias")

    status = payload["status"]
    exit_code = payload["exit_code"]
    if status == "refused":
        if not _is_strict_int(exit_code) or exit_code != 2 or payload["steps"] != []:
            return reject_validation("invalid_status", alias=alias)
        return reject_validation("envelope_refused", alias=alias)
    if status != "ok" or not _is_strict_int(exit_code) or exit_code != 0:
        return reject_validation("invalid_status", alias=alias)
    if payload["reason"] != "none":
        return reject_validation("invalid_status", alias=alias)
    skill_id = payload["skill_id"]
    if not isinstance(skill_id, str) or not skill_id:
        return reject_validation("invalid_status", alias=alias)

    if not _validate_steps(payload["steps"]):
        return reject_validation("malformed_steps", alias=alias)

    return (
        {
            "schema": VALIDATION_SCHEMA,
            "status": "valid",
            "exit_code": 0,
            "alias": alias,
            "skill_id": skill_id,
            "step_count": len(payload["steps"]),
            "simulated": True,
            "executed": False,
            "reason": "none",
        },
        0,
    )


def run_validation_demo(case_name: str) -> tuple[dict[str, Any], int]:
    """Run a fixed synthetic validation demo over the public envelope API."""
    if not isinstance(case_name, str) or case_name not in VALIDATE_DEMO_CASES:
        return reject_validation("unknown_demo")
    if case_name in ("valid", "reordered"):
        env_payload, _ = build_demo_envelope(case_name)
        return validate_envelope_payload(env_payload)
    if case_name == "refused":
        env_payload, _ = build_demo_envelope("refused_unknown_target")
        return validate_envelope_payload(env_payload)

    base_payload, _ = build_demo_envelope("valid")
    mutated = dict(base_payload)
    if case_name == "missing_simulated":
        mutated.pop("simulated", None)
    elif case_name == "invalid_alias":
        mutated["alias"] = "SECRET_INVALID_ALIAS"
    elif case_name == "malformed_steps":
        mutated["steps"] = [{"order": 1, "step_id": "step-bad", "kind": "inspect_manifest", "target": "fixture://skill/manifest", "mode": "execute"}]
    return validate_envelope_payload(mutated)


def serialize_result(payload: dict[str, Any]) -> str:
    """Serialize a validation result deterministically."""
    return json.dumps(payload, indent=2, sort_keys=False)
