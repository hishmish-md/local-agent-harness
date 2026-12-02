"""In-memory release controls; no download, Git, files, or guest actions."""

from ...offline_setup import verify as v
from ..repro import fixtures as rf
from ..repro import verify as repro
from ..seats import verify as seats
from . import package_gate as pkg, replay


def plan(stage: dict[str, object]) -> dict[str, object]:
    return dict(
        schema_version=1,
        mode="approved_release_plan",
        tag="v0.0.0-fixture",
        tag_object="b" * 40,
        source_revision=stage["source_revision"],
        asset="fixture.zip",
        candidate_sha256=stage["archive_sha256"],
        inventory_sha256=stage["inventory_sha256"],
        signer_sha256=stage["signer_sha256"],
        **{k: "a" * 64 for k in pkg.STAGE4.split()},
        journeys=None,
    )


def download(approved: dict[str, object], signer_pin: str) -> dict[str, object]:
    return dict(
        schema_version=1,
        mode="post_download_observed",
        download_signer_report_sha256=signer_pin,
        **{k: approved[k] for k in pkg.IDENTITY.split()},
    )


def seat_plan(approved: dict[str, object]) -> dict[str, object]:
    return dict(
        schema_version=1,
        mode="observed_private",
        stage1_revision=seats.STAGE1,
        rows=[],
        **dict.fromkeys(seats.SHARED.split(), "a" * 64),
    ) | {
        "source_revision": approved["source_revision"],
        "package_sha256": approved["candidate_sha256"],
        "inventory_sha256": approved["inventory_sha256"],
    }


def self_test() -> dict[str, object]:
    stage = rf.manifest()
    approved = pkg.approval(plan(stage))
    pin = "d" * 64
    obs = download(approved, pin)
    signed = rf.attestation(stage)
    bill = pkg.check_candidate_plan(stage, approved)
    v.require(
        pkg.download_report(obs, approved) == pin
        and repro.signer(signed, bill) == rf.digest(rf.SIGNATURE),
        "fixture_control",
    )
    seat = seat_plan(approved)
    replay.bind_seats(seat, approved)
    for key in ("tag", "tag_object", "source_revision", "asset", "candidate_sha256"):
        rf.refuse(
            lambda: pkg.download_report(dict(obs, **{key: None}), approved),
            "release_identity",
        )
    rf.refuse(
        lambda: pkg.check_candidate_plan(
            dict(stage, inventory_sha256="e" * 64), approved
        ),
        "candidate_binding",
    )
    rf.refuse(
        lambda: repro.signer(dict(signed, status="unsigned"), bill),
        "unsigned_or_untrusted",
    )
    rf.refuse(
        lambda: replay.bind_seats(dict(seat, inventory_sha256="f" * 64), approved),
        "seat_candidate_binding",
    )
    return dict(
        schema_version=1,
        mode="synthetic",
        verdict="fixture_checks_passed",
        positive_controls=2,
        refusal_controls=8,
        real_download="not_run",
        guest_replay="not_run",
        release_approved=False,
    )
