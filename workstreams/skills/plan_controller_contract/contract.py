"""Read-only plan-to-controller dry-run input contract (plan_controller_input_v1)."""

from __future__ import annotations

import json
import sys
from typing import Any

_NORM = __file__.replace("\\", "/")
_DIR = _NORM.rsplit("/", 1)[0]
_CHECKS_DIR = _DIR.rsplit("/", 1)[0] + "/plan_dryrun_checks"
if _CHECKS_DIR not in sys.path:
    sys.path.append(_CHECKS_DIR)

from consent_check import (
    check_envelope_consent,
    compute_plan_fingerprint,
    make_synthetic_consent,
)
from validator import DEMO_ALIASES, build_demo_envelope, validate_envelope_payload

CONTRACT_SCHEMA = "plan_controller_input_v1"
CONTRACT_VERSION = 1
CONTRACT_DEMO_CASES: tuple[str, ...] = (
    "all",
    "exact_consent",
    "reorder_mismatch",
    "stale_consent",
    "refused_plan",
)
_FORBIDDEN_CLAIMS: dict[str, str] = {
    "exact_consent": "live_execution_authorized",
    "reorder_mismatch": "accepted_simulated",
    "stale_consent": "accepted_simulated",
    "refused_plan": "accepted_simulated",
}
_ALLOWED_REASONS: frozenset[str] = frozenset(
    {
        "none",
        "envelope_refused",
        "invalid_envelope",
        "stale_consent",
        "plan_order_or_content_mismatch",
        "live_action_forbidden",
        "invalid_consent_type",
        "missing_consent_field",
        "extra_consent_field",
        "invalid_consent_schema",
        "invalid_revision",
        "unknown_demo",
        "invalid_argument",
    }
)


def reject_controller_input(reason: str, alias: Any = None) -> tuple[dict[str, Any], int]:
    """Return a fixed rejected controller-input contract with zero raw echo."""
    safe_reason = reason if reason in _ALLOWED_REASONS else "invalid_argument"
    safe_alias = alias if isinstance(alias, str) and alias in DEMO_ALIASES else None
    payload: dict[str, Any] = {
        "schema": CONTRACT_SCHEMA,
        "schema_version": CONTRACT_VERSION,
        "status": "rejected",
        "exit_code": 2,
        "controller_eligible": False,
        "simulated": True,
        "executed": False,
        "execution_triggered": False,
        "live_action_authorized": False,
        "advisory": "do_not_dispatch",
        "alias": safe_alias,
        "skill_id": None,
        "approved_revision": None,
        "plan_fingerprint": None,
        "reason": safe_reason,
        "steps": [],
    }
    return payload, 2


def build_controller_input(
    envelope: Any,
    consent: Any,
    current_revision: Any = 1,
) -> tuple[dict[str, Any], int]:
    """Build a dry-run-only controller input contract from validated evidence."""
    val_res, val_code = validate_envelope_payload(envelope)
    alias = envelope.get("alias") if isinstance(envelope, dict) else None
    if val_code != 0:
        reason = "envelope_refused" if val_res.get("reason") == "envelope_refused" else "invalid_envelope"
        return reject_controller_input(reason, alias=alias)

    con_res, con_code = check_envelope_consent(envelope, consent, current_revision=current_revision)
    if con_code != 0:
        return reject_controller_input(str(con_res.get("reason", "invalid_argument")), alias=alias)

    steps = [
        {
            "order": s["order"],
            "step_id": s["step_id"],
            "kind": s["kind"],
            "target": s["target"],
            "mode": s["mode"],
        }
        for s in envelope["steps"]
    ]
    payload: dict[str, Any] = {
        "schema": CONTRACT_SCHEMA,
        "schema_version": CONTRACT_VERSION,
        "status": "accepted_simulated",
        "exit_code": 0,
        "controller_eligible": True,
        "simulated": True,
        "executed": False,
        "execution_triggered": False,
        "live_action_authorized": False,
        "advisory": "simulated_dryrun_input_only",
        "alias": val_res["alias"],
        "skill_id": val_res["skill_id"],
        "approved_revision": current_revision,
        "plan_fingerprint": compute_plan_fingerprint(envelope),
        "reason": "none",
        "steps": steps,
    }
    return payload, 0


def _run_example(name: str) -> tuple[dict[str, Any], int]:
    valid_env, _ = build_demo_envelope("valid")
    valid_consent = make_synthetic_consent(valid_env, revision=1)
    if name == "exact_consent":
        return build_controller_input(valid_env, valid_consent, current_revision=1)
    if name == "reorder_mismatch":
        reord_env, _ = build_demo_envelope("reordered")
        return build_controller_input(reord_env, valid_consent, current_revision=1)
    if name == "stale_consent":
        return build_controller_input(valid_env, valid_consent, current_revision=2)
    refused_env, _ = build_demo_envelope("refused_unknown_target")
    return build_controller_input(refused_env, valid_consent, current_revision=1)


def run_contract_demo(case_name: str) -> tuple[dict[str, Any], int]:
    """Run one fixed contract example or the ordered 4-example suite."""
    if not isinstance(case_name, str) or case_name not in CONTRACT_DEMO_CASES:
        return reject_controller_input("unknown_demo")
    if case_name != "all":
        return _run_example(case_name)

    examples: list[dict[str, Any]] = []
    for name in ("exact_consent", "reorder_mismatch", "stale_consent", "refused_plan"):
        contract_doc, _ = _run_example(name)
        examples.append(
            {
                "example": name,
                "expected_status": contract_doc["status"],
                "expected_reason": contract_doc["reason"],
                "forbidden_claim": _FORBIDDEN_CLAIMS[name],
                "contract": contract_doc,
            }
        )
    summary: dict[str, Any] = {
        "schema": CONTRACT_SCHEMA,
        "schema_version": CONTRACT_VERSION,
        "status": "ok",
        "exit_code": 0,
        "simulated": True,
        "executed": False,
        "execution_triggered": False,
        "live_action_authorized": False,
        "examples": examples,
    }
    return summary, 0


def serialize_contract(payload: dict[str, Any]) -> str:
    """Serialize a controller-input contract deterministically."""
    return json.dumps(payload, indent=2, sort_keys=False)
