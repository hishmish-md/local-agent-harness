"""Portable read-only boundary runner for pinned PLAN-CONTROLLER-CONTRACT revision."""

from __future__ import annotations

import json
import sys
from typing import Any

_NORM = __file__.replace("\\", "/")
_DIR = _NORM.rsplit("/", 1)[0]
_SKILLS_DIR = _DIR.rsplit("/", 1)[0]
for _subdir in ("plan_dryrun_checks", "plan_preview_card", "plan_controller_contract"):
    _path = f"{_SKILLS_DIR}/{_subdir}"
    if _path not in sys.path:
        sys.path.append(_path)

from consent_check import (
    check_envelope_consent,
    compute_plan_fingerprint,
    make_synthetic_consent,
)
from contract import CONTRACT_SCHEMA, build_controller_input
from preview_card import CARD_SCHEMA, build_preview_card, render_card_text
from validator import build_demo_envelope

PINNED_CANDIDATE_REVISION = "f113fd9bd858f0996c458a129181a2bae90aea85"
ASSIGNMENT_SOURCE = "7245953175"
CANDIDATE_NOTICE = "7245869085"
BOUNDARY_REPORT_SCHEMA = "plan_controller_boundary_acceptance_v1"
QUALIFIED_FIXTURE_SCHEMA = "plan_controller_qualified_fixture_v1"
_ECHO_SENTINEL = "RAW_UNTRUSTED_PROBE_NO_ECHO_991"


def _step_aliases(doc: Any) -> list[str]:
    if not isinstance(doc, dict) or not isinstance(doc.get("steps"), list):
        return []
    out: list[str] = []
    for item in doc["steps"]:
        if isinstance(item, dict) and isinstance(item.get("step_id"), str):
            out.append(item["step_id"])
    return out


def _run_echo_probe() -> bool:
    bad_env = {"schema": _ECHO_SENTINEL, "alias": _ECHO_SENTINEL, "steps": [_ECHO_SENTINEL]}
    bad_consent = {"consent_schema": _ECHO_SENTINEL, "live_actions_allowed": False}
    p_doc, p_code = build_preview_card(bad_env, bad_consent, current_revision=1)
    c_doc, c_code = check_envelope_consent(bad_env, bad_consent, current_revision=1)
    k_doc, k_code = build_controller_input(bad_env, bad_consent, current_revision=1)
    blobs = (json.dumps(p_doc), render_card_text(p_doc), json.dumps(c_doc), json.dumps(k_doc))
    no_echo = all(_ECHO_SENTINEL not in blob for blob in blobs)
    zero_steps = (
        _step_aliases(p_doc) == [] and c_doc.get("step_count") == 0
        and _step_aliases(k_doc) == [] and k_doc.get("controller_eligible") is False
    )
    return p_code == 2 and c_code == 2 and k_code == 2 and no_echo and zero_steps


def _eval_case(
    case_id: str,
    envelope: dict[str, Any],
    consent: dict[str, Any],
    current_revision: int,
    expect_admitted: bool,
    expected_reason: str,
) -> tuple[dict[str, Any], dict[str, Any]]:
    p_doc, p_code = build_preview_card(envelope, consent, current_revision=current_revision)
    c_doc, c_code = check_envelope_consent(envelope, consent, current_revision=current_revision)
    k_doc, k_code = build_controller_input(envelope, consent, current_revision=current_revision)

    env_steps = _step_aliases(envelope)
    prev_steps = _step_aliases(p_doc)
    ctrl_steps = _step_aliases(k_doc)
    safe_flags = (
        p_doc.get("schema") == CARD_SCHEMA and k_doc.get("schema") == CONTRACT_SCHEMA
        and k_doc.get("simulated") is True and k_doc.get("executed") is False
        and k_doc.get("execution_triggered") is False and k_doc.get("live_action_authorized") is False
        and p_doc.get("execution_triggered") is False and p_doc.get("live_action_authorized") is False
        and c_doc.get("live_action_authorized") is False
    )

    if expect_admitted:
        passed = (
            safe_flags and (p_code, c_code, k_code) == (0, 0, 0)
            and (p_doc.get("status"), c_doc.get("status"), k_doc.get("status")) == ("preview_ready", "matched", "accepted_simulated")
            and k_doc.get("controller_eligible") is True and k_doc.get("reason") == expected_reason
            and len(env_steps) > 0 and env_steps == prev_steps == ctrl_steps
            and c_doc.get("step_count") == len(ctrl_steps)
            and k_doc.get("plan_fingerprint") == compute_plan_fingerprint(envelope)
        )
    else:
        passed = (
            safe_flags and (p_code, c_code, k_code) == (2, 2, 2)
            and (p_doc.get("status"), c_doc.get("status"), k_doc.get("status")) == ("refused", "rejected", "rejected")
            and k_doc.get("controller_eligible") is False and k_doc.get("reason") == expected_reason
            and prev_steps == [] and c_doc.get("step_count") == 0 and ctrl_steps == []
        )

    record: dict[str, Any] = {
        "case_id": case_id,
        "passed": passed,
        "expected_admitted": expect_admitted,
        "observed_exits": {"preview": p_code, "consent": c_code, "contract": k_code},
        "observed_statuses": {
            "preview": p_doc.get("status"),
            "consent": c_doc.get("status"),
            "contract": k_doc.get("status"),
        },
        "contract_reason": k_doc.get("reason"),
        "controller_eligible": k_doc.get("controller_eligible"),
        "admitted_step_aliases": ctrl_steps,
        "step_order_parity": (env_steps == prev_steps == ctrl_steps) if expect_admitted else (prev_steps == [] and ctrl_steps == []),
    }
    return record, k_doc


def run_boundary_suite() -> tuple[dict[str, Any], int]:
    """Run portable boundary checks across preview, consent, and contract APIs."""
    valid_env, _ = build_demo_envelope("valid")
    reord_env, _ = build_demo_envelope("reordered")
    refused_env, _ = build_demo_envelope("refused_unknown_target")
    valid_consent = make_synthetic_consent(valid_env, revision=1)

    specs = (
        ("unchanged_matching_consent", valid_env, valid_consent, 1, True, "none"),
        ("reordered_plan", reord_env, valid_consent, 1, False, "plan_order_or_content_mismatch"),
        ("stale_consent", valid_env, valid_consent, 2, False, "stale_consent"),
        ("refused_input", refused_env, valid_consent, 1, False, "envelope_refused"),
    )
    cases: list[dict[str, Any]] = []
    qualified_contract: dict[str, Any] | None = None
    for case_id, env_doc, consent_doc, rev, expect_ok, reason in specs:
        rec, k_doc = _eval_case(case_id, env_doc, consent_doc, rev, expect_ok, reason)
        cases.append(rec)
        if case_id == "unchanged_matching_consent":
            qualified_contract = k_doc

    no_echo_passed = _run_echo_probe()
    all_passed = no_echo_passed and all(c["passed"] for c in cases)
    exit_code = 0 if all_passed else 2
    report: dict[str, Any] = {
        "schema": BOUNDARY_REPORT_SCHEMA,
        "schema_version": 1,
        "pinned_revision": PINNED_CANDIDATE_REVISION,
        "source_assignment": ASSIGNMENT_SOURCE,
        "candidate_notice": CANDIDATE_NOTICE,
        "status": "passed" if all_passed else "failed",
        "exit_code": exit_code,
        "model_calls": 0,
        "simulated": True,
        "executed": False,
        "execution_triggered": False,
        "live_action_authorized": False,
        "raw_echo_probe_passed": no_echo_passed,
        "cases": cases,
        "qualified_contract": qualified_contract if all_passed else None,
    }
    return report, exit_code


def build_qualified_contract_fixture() -> tuple[dict[str, Any], int]:
    """Return the qualified contract fixture derived from the boundary suite."""
    report, code = run_boundary_suite()
    if code != 0 or not isinstance(report.get("qualified_contract"), dict):
        return ({"schema": QUALIFIED_FIXTURE_SCHEMA, "status": "failed", "exit_code": 2}, 2)
    q_contract = report["qualified_contract"]
    rejected = [
        {
            "case_id": c["case_id"], "exit_code": c["observed_exits"]["contract"],
            "reason": c["contract_reason"], "controller_eligible": c["controller_eligible"],
            "admitted_step_aliases": c["admitted_step_aliases"],
        }
        for c in report["cases"] if not c["expected_admitted"]
    ]
    fixture: dict[str, Any] = {
        "schema": QUALIFIED_FIXTURE_SCHEMA,
        "schema_version": 1,
        "pinned_revision": PINNED_CANDIDATE_REVISION,
        "source_assignment": ASSIGNMENT_SOURCE,
        "candidate_notice": CANDIDATE_NOTICE,
        "status": "qualified",
        "exit_code": 0,
        "model_calls": 0,
        "simulated": True,
        "executed": False,
        "execution_triggered": False,
        "live_action_authorized": False,
        "admitted_step_aliases": _step_aliases(q_contract),
        "plan_fingerprint": q_contract["plan_fingerprint"],
        "qualified_contract": q_contract,
        "rejected_cases": rejected,
    }
    return fixture, 0


def serialize_json(payload: dict[str, Any]) -> str:
    """Serialize deterministic JSON with preserved key order."""
    return json.dumps(payload, indent=2, sort_keys=False)
