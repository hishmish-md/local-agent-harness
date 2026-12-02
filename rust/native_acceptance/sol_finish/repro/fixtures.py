"""Pure fixture controls for Stage 4; no files, product, or signer execution."""

from __future__ import annotations

from dataclasses import replace
from hashlib import sha256
from typing import Callable

from ...offline_setup import verify as v
from ...release_inventory import inventory as inv
from . import verify as q
from .build import EXE, TARGET

SOURCE = "a" * 40
APP = b"inert application bytes"
SIGNATURE = b"inert signature material; not cryptographic proof"
VERSION = "0.1.0"
ADAPTER = "1.0.0"
DEPENDENCIES = [
    {"name": "crew-native", "version": VERSION},
    {"name": "fixture-dep", "version": "1.2.3"},
]
TOOLS = {tool: "f" * 64 for tool in q.TOOL_KEYS.split()}


def digest(raw: bytes) -> str:
    return sha256(raw).hexdigest()


def manifest() -> dict[str, object]:
    return dict(
        schema_version=1,
        mode="approved_package_evidence",
        source_revision=SOURCE,
        target=TARGET,
        lock_sha256="1" * 64,
        tool_sha256=TOOLS,
        archive_sha256="2" * 64,
        inventory_sha256="3" * 64,
        sbom_sha256="4" * 64,
        adapter_version=ADAPTER,
        signer_sha256="5" * 64,
        trust_policy_sha256="6" * 64,
        notices={},
    )


def receipt(
    plan: dict[str, object], build_id: str, raw: bytes = APP
) -> dict[str, object]:
    values = {
        k: plan[k] for k in ("source_revision", "target", "lock_sha256", "tool_sha256")
    }
    return dict(
        **values,
        schema_version=1,
        mode="source_build",
        profile="release",
        build_id=build_id,
        files={EXE: dict(bytes=len(raw), sha256=digest(raw))},
        build_ms=213,
        cargo_graph=DEPENDENCIES,
    )


def attestation(plan: dict[str, object]) -> dict[str, object]:
    values = {
        k: plan[k]
        for k in ("source_revision", "target", "signer_sha256", "trust_policy_sha256")
    }
    return dict(
        **values,
        schema_version=1,
        mode="external_verification",
        artifact_sha256=plan["archive_sha256"],
        scheme="detached_archive",
        status="verified",
        signature_sha256=digest(SIGNATURE),
        trusted_chain=True,
        signed_bytes_verified=True,
    )


def sbom(members: dict[str, tuple[str, int, str, str | None]]) -> dict[str, object]:
    needs = {f"cargo:{row['name']}@{row['version']}" for row in DEPENDENCIES} | {
        f"payload:{path}"
        for path, (kind, _, _, _) in members.items()
        if kind in ("application", "adapter", "runtime_dll")
    }
    return dict(
        schema_version=1,
        source_revision=SOURCE,
        target=TARGET,
        scope="archive_members_and_target_cargo_graph",
        payload={
            path: dict(zip(("kind", "bytes", "sha256", "version"), row, strict=True))
            for path, row in members.items()
        },
        cargo_graph=DEPENDENCIES,
        notices={key: [inv.NOTICES] for key in needs},
    )


def refuse(fn: Callable[[], object], failed: str) -> None:
    try:
        fn()
    except v.Refusal as exc:
        v.require(str(exc) == failed, "fixture_control")
    else:
        raise v.Refusal("fixture_control")


def self_test() -> dict[str, object]:
    plan = manifest()
    one = q.build_record(receipt(plan, "a" * 32), plan)
    two = q.build_record(receipt(plan, "b" * 32), plan)
    v.require(
        q.compare(one, two) and not q.compare(one, replace(two, sha256="9" * 64)),
        "fixture_control",
    )
    refuse(lambda: q.compare(one, one), "duplicate_build")
    refuse(
        lambda: q.build_record(
            dict(receipt(plan, "b" * 32), tool_sha256=dict(TOOLS, gcc="9" * 64)), plan
        ),
        "build_binding",
    )
    signed = attestation(plan)
    v.require(q.signer(signed, plan) == digest(SIGNATURE), "fixture_control")
    refuse(
        lambda: q.signer(dict(signed, status="unsigned"), plan), "unsigned_or_untrusted"
    )
    refuse(
        lambda: q.signer(dict(signed, artifact_sha256="9" * 64), plan),
        "signature_binding",
    )
    refuse(
        lambda: q.signer(dict(signed, signer_sha256="9" * 64), plan),
        "signature_binding",
    )
    members = {
        EXE: ("application", len(APP), digest(APP), VERSION),
        inv.NOTICES: ("third_party_notices", 1, "2" * 64, None),
    }
    bill = sbom(members)
    q.validate_sbom(bill, SOURCE, members, one.graph, bill["notices"])
    refuse(
        lambda: q.validate_sbom(
            dict(bill, cargo_graph=DEPENDENCIES[:1]),
            SOURCE,
            members,
            one.graph,
            bill["notices"],
        ),
        "sbom_graph",
    )
    refuse(
        lambda: q.validate_sbom(
            dict(bill, notices={}), SOURCE, members, one.graph, bill["notices"]
        ),
        "notice_membership",
    )
    return dict(
        verdict="fixture_checks_passed",
        mode="synthetic",
        positive_controls=3,
        nondeterminism_controls=1,
        refusal_controls=7,
        actual_signature="not_evaluated",
        release_approved=False,
    )
