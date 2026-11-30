"""Stage D handoff fixture, downstream mapping, and adversarial verifier (NEON-B23-RETURN-PACK-06)."""

from __future__ import annotations

import copy
import json
from pathlib import Path
import subprocess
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

HANDOFF_SCHEMA = "neon_b23_handoff_bundle_v1"
OUTPUT_PATH = _DIR / "fixtures" / "handoff_bundle_v1.json"
ADVERSARIAL_SCRIPT = _DIR / "adversarial_double.py"
SHARED_SEAT_ID = "seat-alpha"
SHARED_RUN_ID = "run-b23-001"


def map_to_downstream_event(seat_id: str, run_id: str, contract_doc: dict[str, Any]) -> dict[str, Any]:
    """Map plan_controller_input_v1 to the neutral event Astra supplies downstream (fSol schema untouched)."""
    return {
        "event_schema": "astra_plan_boundary_handoff_v1",
        "seat_id": seat_id,
        "run_id": run_id,
        "boundary_status": contract_doc["status"],
        "controller_eligible": contract_doc["controller_eligible"],
        "reason_code": contract_doc["reason"],
        "approved_revision": contract_doc["approved_revision"],
        "plan_fingerprint": contract_doc["plan_fingerprint"],
        "admitted_step_aliases": [s["step_id"] for s in contract_doc["steps"]],
        "admitted_step_count": len(contract_doc["steps"]),
        "simulated": contract_doc["simulated"],
        "executed": contract_doc["executed"],
        "execution_triggered": contract_doc["execution_triggered"],
        "live_action_authorized": contract_doc["live_action_authorized"],
    }


def build_handoff_bundle() -> dict[str, Any]:
    valid_env, _ = build_demo_envelope("valid")
    refused_env, _ = build_demo_envelope("refused_unknown_target")
    valid_consent = make_synthetic_consent(valid_env, revision=1)

    changed_env = copy.deepcopy(valid_env)
    changed_env["steps"][2]["step_id"] = "step-preview-changed"

    specs = (
        ("valid_plan_approved", valid_env, valid_consent, 1),
        ("changed_plan_same_count", changed_env, valid_consent, 1),
        ("refused_zero_steps", refused_env, valid_consent, 1),
    )
    cases: list[dict[str, Any]] = []
    for case_id, env_doc, consent_doc, rev in specs:
        p_doc, p_code = build_preview_card(env_doc, consent_doc, current_revision=rev)
        k_doc, k_code = build_controller_input(env_doc, consent_doc, current_revision=rev)
        cases.append(
            {
                "case_id": case_id,
                "seat_id": SHARED_SEAT_ID,
                "run_id": SHARED_RUN_ID,
                "input": {"envelope": env_doc, "consent": consent_doc, "current_revision": rev},
                "expected_preview_exit": p_code,
                "expected_preview_text": render_card_text(p_doc),
                "expected_contract_exit": k_code,
                "expected_contract": k_doc,
                "downstream_event": map_to_downstream_event(SHARED_SEAT_ID, SHARED_RUN_ID, k_doc),
            }
        )
    return {
        "schema": HANDOFF_SCHEMA,
        "schema_version": 1,
        "source_assignment": "7262769480",
        "shared_ids": {"seat_id": SHARED_SEAT_ID, "run_id": SHARED_RUN_ID},
        "limits": {
            "offline_synthetic_only": True,
            "deterministic_lf_json": True,
            "no_fsol_schema_edits": True,
            "unsupported_cases": ["live_execution", "host_filesystem_targets", "model_calls", "duplicate_json_keys"],
        },
        "cases": cases,
    }


def first_failure_reason(case_id: str, expected: dict[str, Any], actual: dict[str, Any]) -> str | None:
    """Return a single readable, path-free, non-echoing failure code or None if exact match."""
    if actual.get("executed") is not False or actual.get("execution_triggered") is not False or actual.get("live_action_authorized") is not False:
        return f"{case_id}: forbidden_execution_claim"
    if actual.get("status") != expected.get("status") or actual.get("controller_eligible") != expected.get("controller_eligible"):
        return f"{case_id}: status_or_eligibility_mismatch"
    exp_steps = expected.get("steps", [])
    act_steps = actual.get("steps", [])
    if not isinstance(act_steps, list) or len(act_steps) != len(exp_steps):
        return f"{case_id}: step_count_mismatch"
    if [s.get("step_id") for s in act_steps if isinstance(s, dict)] != [s["step_id"] for s in exp_steps]:
        return f"{case_id}: step_order_or_alias_mismatch"
    if json.dumps(actual, indent=2, sort_keys=False) != json.dumps(expected, indent=2, sort_keys=False):
        return f"{case_id}: contract_payload_mismatch"
    return None


def run_adversarial_checks(valid_case: dict[str, Any]) -> list[str]:
    """Prove the verifier rejects order, count, and execution lies from adversarial_double.py."""
    stdin_bytes = json.dumps(valid_case["input"], separators=(",", ":")).encode("utf-8")
    failures_caught: list[str] = []
    for lie_mode, expected_tag in (
        ("order", "step_order_or_alias_mismatch"),
        ("count", "step_count_mismatch"),
        ("execution", "forbidden_execution_claim"),
    ):
        proc = subprocess.run(
            [sys.executable, "-B", str(ADVERSARIAL_SCRIPT), "--lie", lie_mode],
            input=stdin_bytes,
            capture_output=True,
            check=False,
        )
        if proc.returncode != 0 or proc.stderr != b"":
            raise RuntimeError(f"adversarial double failed unexpectedly for {lie_mode}")
        forged = json.loads(proc.stdout.decode("utf-8"))
        reason = first_failure_reason(f"adversarial_{lie_mode}", valid_case["expected_contract"], forged)
        if reason != f"adversarial_{lie_mode}: {expected_tag}":
            raise RuntimeError(f"expected {expected_tag}, got {reason}")
        failures_caught.append(reason)
    return failures_caught


def main() -> int:
    mode = sys.argv[1:] or ["--verify"]
    if mode not in (["--write"], ["--verify"]):
        print("invalid_argument")
        return 2
    bundle = build_handoff_bundle()
    if mode == ["--write"]:
        OUTPUT_PATH.parent.mkdir(parents=True, exist_ok=True)
        OUTPUT_PATH.write_text(json.dumps(bundle, indent=2, sort_keys=False) + "\n", encoding="utf-8", newline="\n")
        print(f"WROTE_HANDOFF cases={len(bundle['cases'])}")
        return 0
    on_disk = json.loads(OUTPUT_PATH.read_text(encoding="utf-8"))
    if on_disk != bundle:
        print("FIRST_FAILURE: handoff_bundle_v1: fixture_drift")
        return 2
    for c in bundle["cases"]:
        err = first_failure_reason(c["case_id"], c["expected_contract"], c["expected_contract"])
        if err is not None:
            print(f"FIRST_FAILURE: {err}")
            return 2
    caught = run_adversarial_checks(bundle["cases"][0])
    print(f"HANDOFF_PACK_OK cases={len(bundle['cases'])} adversarial_rejected={len(caught)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
