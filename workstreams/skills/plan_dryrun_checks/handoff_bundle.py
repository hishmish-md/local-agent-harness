"""Relocation-safe offline tester bundle for valid, stale, and refused plans."""

from __future__ import annotations

import json
import sys
from typing import Any

_NORM = __file__.replace("\\", "/")
_DIR = _NORM.rsplit("/", 1)[0]
if _DIR not in sys.path:
    sys.path.insert(0, _DIR)

from consent_check import (
    check_envelope_consent,
    make_synthetic_consent,
)
from validator import (
    build_demo_envelope,
    validate_envelope_payload,
)

HANDOFF_SCHEMA = "envelope_handoff_bundle_v1"
HANDOFF_DEMO_CASES: tuple[str, ...] = ("all", "valid", "stale", "refused")
_ALLOWED_REASONS: frozenset[str] = frozenset(
    {
        "none",
        "stale_consent",
        "envelope_refused",
        "invalid_envelope",
        "unknown_demo",
        "invalid_argument",
    }
)


def reject_handoff(reason: str) -> tuple[dict[str, Any], int]:
    """Return a fixed handoff refusal with zero host paths or raw input echo."""
    safe_reason = reason if reason in _ALLOWED_REASONS else "invalid_argument"
    payload: dict[str, Any] = {
        "schema": HANDOFF_SCHEMA,
        "status": "rejected",
        "exit_code": 2,
        "relocation_safe": True,
        "simulated": True,
        "executed": False,
        "live_action_authorized": False,
        "reason": safe_reason,
        "scenarios": [],
    }
    return payload, 2


def _run_single_scenario(name: str) -> tuple[dict[str, Any], int]:
    valid_env, _ = build_demo_envelope("valid")
    valid_consent = make_synthetic_consent(valid_env, revision=1)

    if name == "valid":
        val_res, val_code = validate_envelope_payload(valid_env)
        con_res, con_code = check_envelope_consent(valid_env, valid_consent, current_revision=1)
        ok = val_code == 0 and con_code == 0
        row: dict[str, Any] = {
            "scenario": "valid",
            "status": "ready_simulated" if ok else "blocked",
            "exit_code": 0 if ok else 2,
            "validation_status": val_res["status"],
            "consent_status": con_res["status"],
            "step_count": val_res["step_count"] if ok else 0,
            "simulated": True,
            "executed": False,
            "live_action_authorized": False,
            "reason": "none" if ok else con_res["reason"],
        }
        return row, (0 if ok else 2)

    if name == "stale":
        val_res, _ = validate_envelope_payload(valid_env)
        con_res, _ = check_envelope_consent(valid_env, valid_consent, current_revision=2)
        row = {
            "scenario": "stale",
            "status": "blocked",
            "exit_code": 2,
            "validation_status": val_res["status"],
            "consent_status": con_res["status"],
            "step_count": 0,
            "simulated": True,
            "executed": False,
            "live_action_authorized": False,
            "reason": con_res["reason"],
        }
        return row, 2

    refused_env, _ = build_demo_envelope("refused_unknown_target")
    val_res, _ = validate_envelope_payload(refused_env)
    con_res, _ = check_envelope_consent(refused_env, valid_consent, current_revision=1)
    row = {
        "scenario": "refused",
        "status": "blocked",
        "exit_code": 2,
        "validation_status": val_res["status"],
        "consent_status": con_res["status"],
        "step_count": 0,
        "simulated": True,
        "executed": False,
        "live_action_authorized": False,
        "reason": val_res["reason"],
    }
    return row, 2


def run_handoff_demo(case_name: str) -> tuple[dict[str, Any], int]:
    """Run the relocated offline tester bundle for all or one named scenario."""
    if not isinstance(case_name, str) or case_name not in HANDOFF_DEMO_CASES:
        return reject_handoff("unknown_demo")

    if case_name == "all":
        rows = [_run_single_scenario(name)[0] for name in ("valid", "stale", "refused")]
        payload: dict[str, Any] = {
            "schema": HANDOFF_SCHEMA,
            "status": "ok",
            "exit_code": 0,
            "relocation_safe": True,
            "simulated": True,
            "executed": False,
            "live_action_authorized": False,
            "reason": "none",
            "scenarios": rows,
        }
        return payload, 0

    row, code = _run_single_scenario(case_name)
    payload = {
        "schema": HANDOFF_SCHEMA,
        "status": row["status"],
        "exit_code": code,
        "relocation_safe": True,
        "simulated": True,
        "executed": False,
        "live_action_authorized": False,
        "reason": row["reason"],
        "scenarios": [row],
    }
    return payload, code


def serialize_handoff(payload: dict[str, Any]) -> str:
    """Serialize a handoff bundle result deterministically."""
    return json.dumps(payload, indent=2, sort_keys=False)
