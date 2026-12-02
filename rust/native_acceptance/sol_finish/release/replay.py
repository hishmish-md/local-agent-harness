"""Compose earlier verifiers on already captured private evidence; do not run Setup."""

from __future__ import annotations

import argparse
from pathlib import Path

from ...offline_setup import verify as v
from ...setup_guest_evidence import collect
from ..installer import rollback
from ..installer import verify as installer
from ..seats import verify as seats
from .package_gate import pin

CASES = ("fresh", "cancel", "uac_denied", "tampered", "rollback")


def guest_plan(data: object) -> tuple[dict[str, object], dict[str, str]]:
    if data is None:
        raise FileNotFoundError
    row = v.obj(
        data,
        "seats_plan_sha256 current_setup_sha256 prior_setup_sha256 rollback_approval_sha256 installer_plans",
    )
    for key in (
        "seats_plan_sha256",
        "current_setup_sha256",
        "prior_setup_sha256",
        "rollback_approval_sha256",
    ):
        pin(row[key])
    plans = {
        k: pin(x) for k, x in v.obj(row["installer_plans"], " ".join(CASES)).items()
    }
    v.require(
        row["current_setup_sha256"] != row["prior_setup_sha256"]
        and len(set(plans.values()) | {pin(row["seats_plan_sha256"])})
        == len(CASES) + 1,
        "journey_identity",
    )
    return row, plans


def bind_seats(data: object, plan: dict[str, object]) -> None:
    row = v.obj(data, "schema_version mode stage1_revision rows " + seats.SHARED)
    v.version(row["schema_version"])
    v.require(
        (
            row["mode"],
            row["source_revision"],
            row["package_sha256"],
            row["inventory_sha256"],
        )
        == (
            "observed_private",
            plan["source_revision"],
            plan["candidate_sha256"],
            plan["inventory_sha256"],
        ),
        "seat_candidate_binding",
    )


def bind_setup(case: installer.Case, scenario: str, journey: dict[str, object]) -> None:
    v.require(case.scenario == scenario, "installer_case_binding")
    if scenario == "rollback":
        policy = rollback.parse(case.inputs)
        v.require(
            (policy.current.media_sha256, policy.prior.media_sha256)
            == (journey["current_setup_sha256"], journey["prior_setup_sha256"]),
            "setup_media_binding",
        )
    else:
        row = v.obj(case.inputs, "upstream_plan_sha256 layout_sha256 candidate_sha256")
        v.require(
            row["candidate_sha256"] == journey["current_setup_sha256"],
            "setup_media_binding",
        )


def check(
    root: Path, plan: dict[str, object], plan_sha: str, witness_sha: str
) -> dict[str, object]:
    journey, plans = guest_plan(plan["journeys"])
    captures = collect.local_directory(root / "guest")
    witness = v.obj(
        v.pinned_json(captures / "replay.json", witness_sha, "replay_digest"),
        "schema_version mode release_plan_sha256 download_sha256 seats_witness_sha256 installer_cases",
    )
    v.version(witness["schema_version"])
    v.require(
        (witness["mode"], witness["release_plan_sha256"], witness["download_sha256"])
        == ("observed_private", plan_sha, plan["candidate_sha256"]),
        "replay_binding",
    )
    records = v.obj(witness["installer_cases"], " ".join(CASES))
    seats_root = collect.local_directory(captures / "seats")
    seat_pin = pin(journey["seats_plan_sha256"])
    bind_seats(
        v.pinned_json(seats_root / "plan.json", seat_pin, "seat_plan_digest"), plan
    )
    seat_witness = pin(witness["seats_witness_sha256"])
    calls: dict[str, argparse.Namespace] = {}
    ids: set[str] = set()
    for name in CASES:
        folder = collect.local_directory(captures / name)
        row = v.obj(records[name], "before_sha256 observation_sha256")
        call = argparse.Namespace(
            root=str(folder),
            guest_opt_in=True,
            preflight=False,
            plan_sha256=plans[name],
            before_sha256=pin(row["before_sha256"]),
            observation_sha256=pin(row["observation_sha256"]),
            repair_sha256=None,
            approval_sha256=journey["rollback_approval_sha256"]
            if name == "rollback"
            else None,
        )
        case = installer.read_case(call, folder, "observed_private")
        v.require(not ids.intersection((case.case, case.run)), "journey_identity")
        ids.update((case.case, case.run))
        bind_setup(case, name, journey)
        calls[name] = call
    results = {
        name: installer.evaluate(call)["verdict"] for name, call in calls.items()
    }
    seat = seats.private(
        argparse.Namespace(
            root=str(seats_root),
            guest_opt_in=True,
            plan_sha256=seat_pin,
            witness_sha256=seat_witness,
        )
    )
    v.require(
        seat["verdict"] == "private_observations_consistent"
        and seat["bound_seats"] == 4,
        "seat_replay",
    )
    return {
        "installer_cases": results,
        "windows_setup_media": "separately_approved_not_the_zip",
        "normal_seats_bound": 4,
        "receipt_reopen": "exact_bytes_and_witness_bound",
        "actual_guest": "not_attested",
        "live_adverse_operator": "not_evaluated",
    }
