"""Synthetic operator-journey pack for NEON-B23-RETURN-PACK-06 Stage C."""

from __future__ import annotations

import copy
import json
from pathlib import Path
import sys
from typing import Any

_DIR = Path(__file__).resolve().parent
_SKILLS_DIR = _DIR.parent
for _sub in ("plan_dryrun_checks", "plan_preview_card", "plan_controller_contract"):
    _p = str(_SKILLS_DIR / _sub)
    if _p not in sys.path:
        sys.path.append(_p)

from consent_check import make_synthetic_consent  # noqa: E402
from contract import build_controller_input  # noqa: E402
from preview_card import build_preview_card, render_card_text  # noqa: E402
from validator import build_demo_envelope  # noqa: E402

JOURNEY_SCHEMA = "neon_operator_journey_pack_v1"
OUTPUT_PATH = _DIR / "fixtures" / "operator_journey_v1.json"


def _eval_step(
    env_doc: Any,
    consent_doc: Any,
    rev: int,
) -> dict[str, Any]:
    p_doc, p_code = build_preview_card(env_doc, consent_doc, current_revision=rev)
    k_doc, k_code = build_controller_input(env_doc, consent_doc, current_revision=rev)
    return {
        "preview_exit": p_code,
        "preview_status": p_doc["status"],
        "preview_text": render_card_text(p_doc),
        "contract_exit": k_code,
        "contract_status": k_doc["status"],
        "contract_reason": k_doc["reason"],
        "controller_eligible": k_doc["controller_eligible"],
        "admitted_step_aliases": [s["step_id"] for s in k_doc["steps"]],
        "simulated": k_doc["simulated"],
        "executed": k_doc["executed"],
        "execution_triggered": k_doc["execution_triggered"],
        "live_action_authorized": k_doc["live_action_authorized"],
    }


def build_journeys() -> list[dict[str, Any]]:
    valid_env, _ = build_demo_envelope("valid")
    reord_env, _ = build_demo_envelope("reordered")
    valid_consent = make_synthetic_consent(valid_env, revision=1)

    seat_b_env = copy.deepcopy(valid_env)
    seat_b_env["steps"][2]["step_id"] = "step-preview-seat-b"

    return [
        {
            "journey_id": "preview_then_cancel",
            "seat_id": "seat-alpha",
            "run_id": "run-001",
            "transition_authority": "proposed_integration_safety_check",
            "note": "Preview readiness is reference semantics; UI cancel clearing consent before submission is a proposed integration safety check.",
            "expected_visible_state": "cancelled_no_approval",
            "input": {"envelope": valid_env, "consent": None, "current_revision": 1},
            "observed": _eval_step(valid_env, None, 1),
        },
        {
            "journey_id": "preview_edit_stale_refused",
            "seat_id": "seat-alpha",
            "run_id": "run-002",
            "transition_authority": "reference_semantics",
            "note": "Editing the plan increments current_revision to 2; prior rev-1 consent is refused as stale_consent.",
            "expected_visible_state": "refused_stale_consent",
            "input": {"envelope": valid_env, "consent": valid_consent, "current_revision": 2},
            "observed": _eval_step(valid_env, valid_consent, 2),
        },
        {
            "journey_id": "unchanged_repreview_explicit_approval",
            "seat_id": "seat-alpha",
            "run_id": "run-003",
            "transition_authority": "reference_semantics",
            "note": "Unchanged re-preview with explicit matching consent is eligible for simulated dry-run only and never executes.",
            "expected_visible_state": "eligible_simulated_not_executed",
            "input": {"envelope": valid_env, "consent": valid_consent, "current_revision": 1},
            "observed": _eval_step(valid_env, valid_consent, 1),
        },
        {
            "journey_id": "seat_switch_original_consent_refused_reordered",
            "seat_id": "seat-beta",
            "run_id": "run-004",
            "transition_authority": "proposed_integration_safety_check",
            "note": "Switching selected seat/run to a different ordered proposal rejects prior seat consent (fingerprint mismatch).",
            "expected_visible_state": "refused_cross_seat_mismatch",
            "input": {"envelope": reord_env, "consent": valid_consent, "current_revision": 1},
            "observed": _eval_step(reord_env, valid_consent, 1),
        },
        {
            "journey_id": "seat_switch_original_consent_refused_same_count",
            "seat_id": "seat-beta",
            "run_id": "run-005",
            "transition_authority": "proposed_integration_safety_check",
            "note": "Switching selected seat/run to a same-count substituted proposal rejects prior seat consent with zero admitted steps.",
            "expected_visible_state": "refused_cross_seat_same_count",
            "input": {"envelope": seat_b_env, "consent": valid_consent, "current_revision": 1},
            "observed": _eval_step(seat_b_env, valid_consent, 1),
        },
        {
            "journey_id": "close_reopen_no_auto_approval",
            "seat_id": "seat-alpha",
            "run_id": "run-006",
            "transition_authority": "proposed_integration_safety_check",
            "note": "Closing and reopening a preview without fresh explicit consent must never auto-approve or admit steps.",
            "expected_visible_state": "reopened_awaiting_fresh_consent",
            "input": {"envelope": valid_env, "consent": None, "current_revision": 1},
            "observed": _eval_step(valid_env, None, 1),
        },
    ]


def verify_journeys(journeys: list[dict[str, Any]]) -> list[str]:
    errs: list[str] = []
    for j in journeys:
        obs = j["observed"]
        if obs["executed"] or obs["execution_triggered"] or obs["live_action_authorized"] or not obs["simulated"]:
            errs.append(f"{j['journey_id']}: non-execution invariant failed")
        if j["journey_id"] == "unchanged_repreview_explicit_approval":
            if obs["contract_exit"] != 0 or obs["admitted_step_aliases"] != ["step-inspect", "step-validate", "step-preview"]:
                errs.append("unchanged_repreview_explicit_approval: expected eligible 3 steps")
        else:
            if obs["contract_exit"] != 2 or obs["controller_eligible"] or obs["admitted_step_aliases"] != []:
                errs.append(f"{j['journey_id']}: expected refusal with zero admitted steps")
    return errs


def main() -> int:
    mode = sys.argv[1:] or ["--verify"]
    if mode not in (["--write"], ["--verify"]):
        print("invalid_argument")
        return 2
    payload = {
        "schema": JOURNEY_SCHEMA,
        "schema_version": 1,
        "source_assignment": "7262769480",
        "journeys": build_journeys(),
    }
    errs = verify_journeys(payload["journeys"])
    if errs:
        print(json.dumps({"errors": errs}, indent=2))
        return 2
    if mode == ["--write"]:
        OUTPUT_PATH.parent.mkdir(parents=True, exist_ok=True)
        OUTPUT_PATH.write_text(json.dumps(payload, indent=2, sort_keys=False) + "\n", encoding="utf-8", newline="\n")
        print(f"WROTE_JOURNEYS count={len(payload['journeys'])}")
        return 0
    on_disk = json.loads(OUTPUT_PATH.read_text(encoding="utf-8"))
    if on_disk != payload:
        print("FAIL: operator_journey_v1.json drifted from live reference")
        return 2
    print(f"JOURNEY_PACK_OK count={len(payload['journeys'])}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
