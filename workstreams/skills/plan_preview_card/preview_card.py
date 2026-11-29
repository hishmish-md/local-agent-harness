"""Read-only plan preview card keeping recommendations separate from execution."""

from __future__ import annotations

import json
import sys
from typing import Any

_NORM = __file__.replace("\\", "/")
_DIR = _NORM.rsplit("/", 1)[0]
_CHECKS_DIR = _DIR.rsplit("/", 1)[0] + "/plan_dryrun_checks"
if _CHECKS_DIR not in sys.path:
    sys.path.append(_CHECKS_DIR)

from consent_check import check_envelope_consent, make_synthetic_consent
from validator import DEMO_ALIASES, build_demo_envelope, validate_envelope_payload

CARD_SCHEMA = "plan_preview_card_v1"
CARD_DEMO_CASES: tuple[str, ...] = ("valid", "reordered", "stale", "refused")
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


def refuse_card(reason: str, alias: Any = None) -> tuple[dict[str, Any], int]:
    """Return a fixed refusal preview card with zero steps and zero raw echo."""
    safe_reason = reason if reason in _ALLOWED_REASONS else "invalid_argument"
    safe_alias = alias if isinstance(alias, str) and alias in DEMO_ALIASES else None
    card: dict[str, Any] = {
        "schema": CARD_SCHEMA,
        "status": "refused",
        "exit_code": 2,
        "simulated": True,
        "executed": False,
        "execution_triggered": False,
        "live_action_authorized": False,
        "advisory": "do_not_proceed_inspect_reason",
        "alias": safe_alias,
        "skill_id": None,
        "step_count": 0,
        "reason": safe_reason,
        "steps": [],
    }
    return card, 2


def build_preview_card(
    envelope: Any,
    consent: Any,
    current_revision: Any = 1,
) -> tuple[dict[str, Any], int]:
    """Build a read-only preview card from validated envelope and consent evidence."""
    val_res, val_code = validate_envelope_payload(envelope)
    alias = envelope.get("alias") if isinstance(envelope, dict) else None
    if val_code != 0:
        reason = "envelope_refused" if val_res.get("reason") == "envelope_refused" else "invalid_envelope"
        return refuse_card(reason, alias=alias)

    con_res, con_code = check_envelope_consent(envelope, consent, current_revision=current_revision)
    if con_code != 0:
        return refuse_card(str(con_res.get("reason", "invalid_argument")), alias=alias)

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
    card: dict[str, Any] = {
        "schema": CARD_SCHEMA,
        "status": "preview_ready",
        "exit_code": 0,
        "simulated": True,
        "executed": False,
        "execution_triggered": False,
        "live_action_authorized": False,
        "advisory": "review_simulated_steps_only",
        "alias": val_res["alias"],
        "skill_id": val_res["skill_id"],
        "step_count": len(steps),
        "reason": "none",
        "steps": steps,
    }
    return card, 0


def run_card_demo(case_name: str) -> tuple[dict[str, Any], int]:
    """Run a fixed synthetic preview card demo."""
    if not isinstance(case_name, str) or case_name not in CARD_DEMO_CASES:
        return refuse_card("unknown_demo")
    if case_name in ("valid", "reordered"):
        env_doc, _ = build_demo_envelope(case_name)
        consent = make_synthetic_consent(env_doc, revision=1)
        return build_preview_card(env_doc, consent, current_revision=1)
    if case_name == "stale":
        env_doc, _ = build_demo_envelope("valid")
        consent = make_synthetic_consent(env_doc, revision=1)
        return build_preview_card(env_doc, consent, current_revision=2)
    refused_env, _ = build_demo_envelope("refused_unknown_target")
    valid_env, _ = build_demo_envelope("valid")
    consent = make_synthetic_consent(valid_env, revision=1)
    return build_preview_card(refused_env, consent, current_revision=1)


def render_card_text(card: dict[str, Any]) -> str:
    """Render a deterministic fixed-label plain-text preview card."""
    if card.get("status") != "preview_ready":
        lines = [
            "Plan Preview Card (plan_preview_card_v1)",
            "Status: Preview unavailable (refused)",
            "Execution: Not triggered (live actions not authorized)",
            "Recommendation: Do not proceed; inspect refusal reason code",
            f"Reason: {card.get('reason', 'invalid_argument')}",
            "Step Count: 0",
        ]
        return "\n".join(lines)

    lines = [
        "Plan Preview Card (plan_preview_card_v1)",
        "Status: Preview ready (simulated only, not executed)",
        "Execution: Not triggered (live actions not authorized)",
        "Recommendation: Review simulated read-only steps before any separate approval",
        f"Skill: {card['skill_id']}",
        f"Alias: {card['alias']}",
        f"Step Count: {card['step_count']}",
        "Steps:",
    ]
    for step in card["steps"]:
        lines.append(
            f"  {step['order']}. {step['step_id']} | {step['kind']} | {step['target']} [{step['mode']}]"
        )
    return "\n".join(lines)


def render_card_json(card: dict[str, Any]) -> str:
    """Serialize a preview card deterministically as JSON."""
    return json.dumps(card, indent=2, sort_keys=False)
