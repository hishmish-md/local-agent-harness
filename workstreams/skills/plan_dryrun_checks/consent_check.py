"""Synthetic consent binding check for exact ordered dryrun_plan_envelope_v1 plans."""

from __future__ import annotations

import hashlib
import hmac
import json
import sys
from typing import Any

_NORM = __file__.replace("\\", "/")
_DIR = _NORM.rsplit("/", 1)[0]
if _DIR not in sys.path:
    sys.path.insert(0, _DIR)

from validator import (
    DEMO_ALIASES,
    build_demo_envelope,
    validate_envelope_payload,
)

CONSENT_CHECK_SCHEMA = "envelope_consent_check_v1"
CONSENT_RECORD_SCHEMA = "synthetic_plan_consent_v1"
ALLOWED_CONSENT_SCOPE = "simulated_dryrun_only"

CONSENT_DEMO_CASES: tuple[str, ...] = (
    "matched",
    "reordered_mismatch",
    "stale",
    "refused_plan",
    "live_forbidden",
)
_CONSENT_KEYS: frozenset[str] = frozenset(
    {
        "consent_schema",
        "approved_fingerprint",
        "approved_revision",
        "scope",
        "live_actions_allowed",
    }
)
_ALLOWED_REASONS: frozenset[str] = frozenset(
    {
        "envelope_refused",
        "invalid_envelope",
        "invalid_consent_type",
        "missing_consent_field",
        "extra_consent_field",
        "invalid_consent_schema",
        "live_action_forbidden",
        "invalid_revision",
        "stale_consent",
        "plan_order_or_content_mismatch",
        "unknown_demo",
        "invalid_argument",
    }
)


def _is_strict_int(value: Any) -> bool:
    return isinstance(value, int) and not isinstance(value, bool)


def reject_consent(reason: str, alias: Any = None) -> tuple[dict[str, Any], int]:
    """Return a fixed consent rejection with zero raw input echo."""
    safe_reason = reason if reason in _ALLOWED_REASONS else "invalid_argument"
    safe_alias = alias if isinstance(alias, str) and alias in DEMO_ALIASES else None
    payload: dict[str, Any] = {
        "schema": CONSENT_CHECK_SCHEMA,
        "status": "rejected",
        "exit_code": 2,
        "alias": safe_alias,
        "skill_id": None,
        "step_count": 0,
        "simulated": True,
        "executed": False,
        "live_action_authorized": False,
        "reason": safe_reason,
    }
    return payload, 2


def compute_plan_fingerprint(envelope: dict[str, Any]) -> str:
    """Hash exact ordered steps and envelope invariants into a SHA-256 hex digest."""
    canonical = {
        "schema": envelope["schema"],
        "schema_version": envelope["schema_version"],
        "planner_schema": envelope["planner_schema"],
        "skill_id": envelope["skill_id"],
        "simulated": envelope["simulated"],
        "executed": envelope["executed"],
        "execution_mode": envelope["execution_mode"],
        "steps": [
            [s["order"], s["step_id"], s["kind"], s["target"], s["mode"]]
            for s in envelope["steps"]
        ],
    }
    encoded = json.dumps(canonical, separators=(",", ":"), sort_keys=False).encode("utf-8")
    return hashlib.sha256(encoded).hexdigest()


def make_synthetic_consent(
    envelope: dict[str, Any],
    revision: int = 1,
) -> dict[str, Any]:
    """Create a synthetic dry-run-only consent record bound to an ordered envelope."""
    return {
        "consent_schema": CONSENT_RECORD_SCHEMA,
        "approved_fingerprint": compute_plan_fingerprint(envelope),
        "approved_revision": revision,
        "scope": ALLOWED_CONSENT_SCOPE,
        "live_actions_allowed": False,
    }


def check_envelope_consent(
    envelope: Any,
    consent: Any,
    current_revision: Any = 1,
) -> tuple[dict[str, Any], int]:
    """Verify synthetic consent matches the exact ordered validated plan."""
    val_result, val_code = validate_envelope_payload(envelope)
    alias = envelope.get("alias") if isinstance(envelope, dict) else None
    if val_code != 0:
        if val_result.get("reason") == "envelope_refused":
            return reject_consent("envelope_refused", alias=alias)
        return reject_consent("invalid_envelope", alias=alias)

    if not _is_strict_int(current_revision) or current_revision < 1:
        return reject_consent("invalid_revision", alias=alias)

    if not isinstance(consent, dict) or any(not isinstance(k, str) for k in consent):
        return reject_consent("invalid_consent_type", alias=alias)

    if consent.get("live_actions_allowed") is not False:
        return reject_consent("live_action_forbidden", alias=alias)
    if consent.get("scope") != ALLOWED_CONSENT_SCOPE:
        return reject_consent("live_action_forbidden", alias=alias)

    keys = set(consent.keys())
    if keys - _CONSENT_KEYS:
        return reject_consent("extra_consent_field", alias=alias)
    if _CONSENT_KEYS - keys:
        return reject_consent("missing_consent_field", alias=alias)

    if consent["consent_schema"] != CONSENT_RECORD_SCHEMA:
        return reject_consent("invalid_consent_schema", alias=alias)

    approved_rev = consent["approved_revision"]
    if not _is_strict_int(approved_rev) or approved_rev < 1:
        return reject_consent("invalid_revision", alias=alias)
    if approved_rev != current_revision:
        return reject_consent("stale_consent", alias=alias)

    approved_fp = consent["approved_fingerprint"]
    if not isinstance(approved_fp, str) or not approved_fp:
        return reject_consent("plan_order_or_content_mismatch", alias=alias)

    expected_fp = compute_plan_fingerprint(envelope)
    if not hmac.compare_digest(approved_fp, expected_fp):
        return reject_consent("plan_order_or_content_mismatch", alias=alias)

    return (
        {
            "schema": CONSENT_CHECK_SCHEMA,
            "status": "matched",
            "exit_code": 0,
            "alias": val_result["alias"],
            "skill_id": val_result["skill_id"],
            "step_count": val_result["step_count"],
            "simulated": True,
            "executed": False,
            "live_action_authorized": False,
            "reason": "none",
        },
        0,
    )


def run_consent_demo(case_name: str) -> tuple[dict[str, Any], int]:
    """Run a fixed synthetic consent-binding demo."""
    if not isinstance(case_name, str) or case_name not in CONSENT_DEMO_CASES:
        return reject_consent("unknown_demo")

    valid_env, _ = build_demo_envelope("valid")
    valid_consent = make_synthetic_consent(valid_env, revision=1)

    if case_name == "matched":
        return check_envelope_consent(valid_env, valid_consent, current_revision=1)
    if case_name == "reordered_mismatch":
        reord_env, _ = build_demo_envelope("reordered")
        return check_envelope_consent(reord_env, valid_consent, current_revision=1)
    if case_name == "stale":
        return check_envelope_consent(valid_env, valid_consent, current_revision=2)
    if case_name == "refused_plan":
        refused_env, _ = build_demo_envelope("refused_unknown_target")
        return check_envelope_consent(refused_env, valid_consent, current_revision=1)

    live_consent = dict(valid_consent)
    live_consent["live_actions_allowed"] = True
    return check_envelope_consent(valid_env, live_consent, current_revision=1)


def serialize_consent_result(payload: dict[str, Any]) -> str:
    """Serialize a consent check result deterministically."""
    return json.dumps(payload, indent=2, sort_keys=False)
