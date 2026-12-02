"""Read-only installed rollback reconciliation; never start or mutate an install."""

from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path

from ...offline_setup import verify as v
from ...upgrade_compat import verify as up


@dataclass(frozen=True)
class Rollback:
    scope: str
    prior: up.Package
    current: up.Package
    protected: dict[str, str | None]
    current_registration: str
    prior_registration: str
    exit_code: int


def parse(value: object) -> Rollback:
    row = v.obj(
        value,
        "scope_id prior current protected current_registration_sha256 prior_registration_sha256 exit_code",
    )
    prior, current = up.package(row["prior"]), up.package(row["current"])
    v.require(prior.product == current.product, "product_mismatch")
    v.require(prior.version < current.version, "rollback_direction")
    v.require(
        prior.media_sha256 != current.media_sha256
        and prior.inventory_sha256 != current.inventory_sha256,
        "package_identity",
    )
    protected = v.protected(row["protected"])
    v.require(
        protected["user_data"] != protected["shared_runtime"], "protected_invalid"
    )
    code = v.exit_code(row["exit_code"])
    if code is None:
        raise v.Refusal("rollback_exit")
    return Rollback(
        v.token(row["scope_id"], v.NONCE),
        prior,
        current,
        protected,
        v.token(row["current_registration_sha256"], v.SHA),
        v.token(row["prior_registration_sha256"], v.SHA),
        code,
    )


def authorize(
    value: object, mode: str, plan_pin: str, case: str, run: str, policy: Rollback
) -> None:
    row = v.obj(
        value, "schema_version mode plan_sha256 case_id run_id scope_id action approved"
    )
    v.version(row["schema_version"])
    v.require(
        (
            row["mode"],
            row["plan_sha256"],
            row["case_id"],
            row["run_id"],
            row["scope_id"],
            row["action"],
        )
        == (mode, plan_pin, case, run, policy.scope, "restore_approved_prior"),
        "rollback_authority",
    )
    v.require(v.flag(row["approved"]), "rollback_authority")


def snapshot(value: object, policy: Rollback, order: int) -> up.Snapshot:
    row = v.obj(
        value,
        "order scope_id boot_id product_id version registration_sha256 files protected reboot_pending",
    )
    v.require(type(row["order"]) is int and row["order"] == order, "order")
    package = policy.current if order == 1 else policy.prior
    registration = (
        policy.current_registration if order == 1 else policy.prior_registration
    )
    v.require(row["scope_id"] == policy.scope, "scope_binding")
    v.require(
        v.token(row["product_id"], v.NONCE) == package.product, "product_mismatch"
    )
    v.require(up.release(row["version"]) == package.version, "installed_version")
    v.require(
        v.token(row["registration_sha256"], v.SHA) == registration,
        "registration_changed",
    )
    v.require(not v.flag(row["reboot_pending"]), "reboot_pending")
    v.require(
        v.protected(row["protected"], allow_missing=True) == policy.protected,
        "protected_changed",
    )
    return up.Snapshot(v.token(row["boot_id"], v.NONCE), up.file_map(row["files"]))


def media_and_inventories(
    root: Path, policy: Rollback
) -> tuple[dict[str, str], dict[str, str]]:
    for label, package in (("prior", policy.prior), ("current", policy.current)):
        v.require(
            v.read_input(root / f"{label}.setup", v.MAX_MEDIA)[0]
            == package.media_sha256,
            "media_digest",
        )
    return (
        up.pinned_inventory(root / "prior.sums", policy.prior.inventory_sha256),
        up.pinned_inventory(root / "current.sums", policy.current.inventory_sha256),
    )


def finish(
    value: object,
    policy: Rollback,
    run: str,
    before: up.Snapshot,
    prior: dict[str, str],
    current: dict[str, str],
    unrelated: dict[str, str],
) -> None:
    body = v.obj(value, "process after")
    event = v.obj(
        body["process"],
        "order run_id action image_sha256 exit_code completed auto_reboot",
    )
    v.require(
        type(event["order"]) is int and event["order"] == 2 and event["run_id"] == run,
        "run_binding",
    )
    v.require(
        event["action"] == "restore_approved_prior"
        and v.token(event["image_sha256"], v.SHA) == policy.prior.media_sha256,
        "rollback_action",
    )
    v.require(
        v.exit_code(event["exit_code"]) == policy.exit_code
        and v.flag(event["completed"])
        and not v.flag(event["auto_reboot"]),
        "process_result",
    )
    after = snapshot(body["after"], policy, 3)
    v.require(before.boot == after.boot, "boot_binding")
    up.check_target(after, prior, set(current) - set(prior), unrelated)
