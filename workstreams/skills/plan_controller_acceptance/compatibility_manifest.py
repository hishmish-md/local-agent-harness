"""Machine-readable compatibility manifest keyed to pinned PLAN-CONTROLLER-CONTRACT SHA."""

from __future__ import annotations

import sys
from typing import Any

_NORM = __file__.replace("\\", "/")
_DIR = _NORM.rsplit("/", 1)[0]
if _DIR not in sys.path:
    sys.path.insert(0, _DIR)

from boundary_runner import (
    ASSIGNMENT_SOURCE,
    CANDIDATE_NOTICE,
    PINNED_CANDIDATE_REVISION,
    run_boundary_suite,
)

MANIFEST_SCHEMA = "plan_controller_compatibility_manifest_v1"
MANIFEST_VERSION = 1

_ASTRA_REQUIRED_CHECKS: tuple[dict[str, str], ...] = (
    {
        "check_id": "combined_controller_dispatch_boundary",
        "status": "pending_astra_combined_candidate",
        "scope": "astra_combined_candidate",
        "description": "Verify downstream controller consumes plan_controller_input_v1 without altering step order or enabling live actions.",
    },
    {
        "check_id": "cross_lane_receipt_reconciliation",
        "status": "pending_astra_combined_candidate",
        "scope": "astra_combined_candidate",
        "description": "Verify F-NEON-01 plan_controller_input_v1 aligns with F-SOL-01 dry-run receipt schemas in the combined candidate.",
    },
    {
        "check_id": "independent_disposable_checkout_acceptance",
        "status": "pending_astra_combined_candidate",
        "scope": "astra_combined_candidate",
        "description": "Astra independent verification and acceptance of pinned revision and patch digest in a disposable checkout.",
    },
)


def build_compatibility_manifest() -> tuple[dict[str, Any], int]:
    """Execute local boundary checks and emit the revision-keyed compatibility manifest."""
    report, code = run_boundary_suite()
    local_checks: list[dict[str, Any]] = []
    for case in report["cases"]:
        local_checks.append(
            {
                "check_id": f"boundary_{case['case_id']}",
                "status": "passed" if case["passed"] else "failed",
                "scope": "local_pinned_checkout",
                "observed_exits": case["observed_exits"],
                "contract_reason": case["contract_reason"],
                "admitted_step_aliases": case["admitted_step_aliases"],
                "step_order_parity": case["step_order_parity"],
            }
        )
    local_checks.append(
        {
            "check_id": "boundary_raw_echo_suppression",
            "status": "passed" if report["raw_echo_probe_passed"] else "failed",
            "scope": "local_pinned_checkout",
            "observed_exits": {"preview": 2, "consent": 2, "contract": 2},
            "contract_reason": "invalid_envelope",
            "admitted_step_aliases": [],
            "step_order_parity": True,
        }
    )

    q_contract = report.get("qualified_contract")
    plan_fp = q_contract["plan_fingerprint"] if isinstance(q_contract, dict) else None
    manifest: dict[str, Any] = {
        "schema": MANIFEST_SCHEMA,
        "schema_version": MANIFEST_VERSION,
        "seat": "F-NEON-01",
        "ticket": "PLAN-CONTROLLER-PINNED-ACCEPTANCE",
        "source_assignment": ASSIGNMENT_SOURCE,
        "candidate_revision": PINNED_CANDIDATE_REVISION,
        "candidate_notice": CANDIDATE_NOTICE,
        "local_status": "passed" if code == 0 else "failed",
        "exit_code": code,
        "relocation_without_pythonpath_supported": True,
        "execution_policy": {
            "offline_only": True,
            "stdlib_only": True,
            "model_calls": 0,
            "simulated": True,
            "executed": False,
            "execution_triggered": False,
            "live_action_authorized": False,
            "public_push_authorized": False,
        },
        "qualified_plan_fingerprint": plan_fp,
        "checks_ran_locally": local_checks,
        "checks_requiring_astra_combined_candidate": [dict(item) for item in _ASTRA_REQUIRED_CHECKS],
    }
    return manifest, code
