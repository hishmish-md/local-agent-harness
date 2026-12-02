"""Reconcile pinned installed upgrade and repair evidence; never run Setup."""

from __future__ import annotations

import argparse
from dataclasses import dataclass
import json
from pathlib import Path
import re
import sys

from ..offline_lifecycle import runner as inventories
from ..offline_setup import verify as evidence

SHA = evidence.SHA
ID = evidence.NONCE
VERSION = re.compile(r"(?:0|[1-9][0-9]{0,4})(?:\.(?:0|[1-9][0-9]{0,4})){2}")
Refusal = evidence.Refusal
require = evidence.require
obj = evidence.obj
token = evidence.token


@dataclass(frozen=True)
class Package:
    product: str
    version: tuple[int, ...]
    media_sha256: str
    inventory_sha256: str


@dataclass(frozen=True)
class Plan:
    mode: str
    case: str
    upgrade_run: str
    repair_run: str
    scope: str
    prior: Package
    target: Package
    repair_file: str
    protected: dict[str, str | None]
    upgrade_exit: int
    repair_exit: int


@dataclass(frozen=True)
class Snapshot:
    boot: str
    files: dict[str, str]


def release(value: object) -> tuple[int, ...]:
    return tuple(int(part) for part in token(value, VERSION).split("."))


def package(value: object) -> Package:
    row = obj(value, "product_id version media_sha256 inventory_sha256")
    if row["product_id"] is None:
        raise Refusal("product_unproven")
    return Package(
        token(row["product_id"], ID),
        release(row["version"]),
        token(row["media_sha256"], SHA),
        token(row["inventory_sha256"], SHA),
    )


def parse_plan(value: object) -> Plan:
    row = obj(
        value,
        "schema_version mode case_id upgrade_run_id repair_run_id scope_id prior target repair_file protected upgrade_exit repair_exit",
    )
    evidence.version(row["schema_version"])
    mode = evidence.pick(row["mode"], ("synthetic", "observed_private"))
    case, upgrade, repair, scope = (
        token(row[key], ID)
        for key in ("case_id", "upgrade_run_id", "repair_run_id", "scope_id")
    )
    require(len({case, upgrade, repair, scope}) == 4, "run_binding")
    prior, target = package(row["prior"]), package(row["target"])
    require(prior.product == target.product, "product_mismatch")
    require(prior.version < target.version, "version_not_upgrade")
    require(prior.media_sha256 != target.media_sha256, "media_identity")
    upgrade_exit, repair_exit = (
        evidence.exit_code(row["upgrade_exit"]),
        evidence.exit_code(row["repair_exit"]),
    )
    require(upgrade_exit is not None and repair_exit is not None)
    assert upgrade_exit is not None and repair_exit is not None
    repair_file = row["repair_file"]
    require(
        isinstance(repair_file, str) and inventories.safe_name(repair_file),
        "unsafe_name",
    )
    assert isinstance(repair_file, str)
    protected = evidence.protected(row["protected"])
    require(protected["user_data"] != protected["shared_runtime"], "protected_invalid")
    return Plan(
        mode,
        case,
        upgrade,
        repair,
        scope,
        prior,
        target,
        repair_file,
        protected,
        upgrade_exit,
        repair_exit,
    )


def check_paths(files: set[str]) -> None:
    try:
        inventories.check_paths(sorted(files))
    except inventories.Refused as exc:
        raise Refusal("unsafe_name") from exc


def file_map(value: object) -> dict[str, str]:
    require(isinstance(value, dict) and len(value) <= 1024, "scope_inventory")
    assert isinstance(value, dict)
    result = {
        name: token(digest, SHA)
        for name, digest in value.items()
        if isinstance(name, str)
    }
    require(len(result) == len(value), "scope_inventory")
    check_paths(set(result))
    return result


def pinned_inventory(path: Path, pin: str) -> dict[str, str]:
    digest, raw = evidence.read_input(path, inventories.LIST_LIMIT, capture=True)
    require(digest == pin, "inventory_digest")
    try:
        result = inventories.inventory(raw)
    except (inventories.Refused, UnicodeError) as exc:
        raise Refusal("inventory_format") from exc
    check_paths(set(result))
    return result


def bind(row: dict[str, object], plan: Plan, run: str, order: int) -> None:
    require(
        token(row["case_id"], ID) == plan.case
        and token(row["run_id"], ID) == run
        and type(row["order"]) is int
        and row["order"] == order,
        "run_binding",
    )


def snapshot(
    value: object, plan: Plan, role: Package, run: str, order: int
) -> Snapshot:
    row = obj(
        value,
        "case_id run_id order scope_id boot_id product_id version files protected reboot_pending",
    )
    bind(row, plan, run, order)
    require(token(row["scope_id"], ID) == plan.scope, "scope_binding")
    require(row["product_id"] is not None, "product_unproven")
    require(token(row["product_id"], ID) == role.product, "product_mismatch")
    require(release(row["version"]) == role.version, "installed_version")
    require(not evidence.flag(row["reboot_pending"]), "reboot_pending")
    protected = evidence.protected(row["protected"], allow_missing=True)
    require(protected == plan.protected, "protected_changed")
    return Snapshot(token(row["boot_id"], ID), file_map(row["files"]))


def action(value: object, plan: Plan, run: str, order: int, expected_exit: int) -> None:
    row = obj(
        value, "case_id run_id order image_sha256 exit_code completed reboot_pending"
    )
    bind(row, plan, run, order)
    require(
        token(row["image_sha256"], SHA) == plan.target.media_sha256, "process_image"
    )
    require(
        evidence.exit_code(row["exit_code"]) == expected_exit
        and evidence.flag(row["completed"]),
        "process_result",
    )
    require(not evidence.flag(row["reboot_pending"]), "reboot_pending")


def initial_state(
    before: Snapshot, prior: dict[str, str], target: dict[str, str]
) -> dict[str, str]:
    check_paths(set(before.files) | set(prior) | set(target))
    require(
        all(before.files.get(name) == pin for name, pin in prior.items()),
        "prior_owned_mismatch",
    )
    require(
        not (before.files.keys() & (target.keys() - prior.keys())),
        "preexisting_target_file",
    )
    unrelated = {name: pin for name, pin in before.files.items() if name not in prior}
    require(bool(unrelated), "unrelated_scope_empty")
    return unrelated


def check_target(
    state: Snapshot,
    target: dict[str, str],
    obsolete: set[str],
    unrelated: dict[str, str],
    *,
    damage: str | None = None,
) -> None:
    check_paths(set(state.files) | set(target) | obsolete | set(unrelated))
    require(not (state.files.keys() & obsolete), "obsolete_owned_present")
    require(
        all(
            state.files.get(name) == pin
            for name, pin in target.items()
            if name != damage
        ),
        "target_owned_mismatch",
    )
    require(
        {name: pin for name, pin in state.files.items() if name not in target}
        == unrelated,
        "unrelated_changed",
    )
    if damage is not None:
        require(state.files.get(damage) != target[damage], "repair_damage_unproven")


COMMON = (
    "plan",
    "plan_sha256",
    "case_id",
    "prior_media",
    "target_media",
    "prior_inventory",
    "target_inventory",
    "before",
    "before_sha256",
)
REPAIR = ("repair_checkpoint", "repair_checkpoint_sha256")
FINAL = ("receipt", "receipt_sha256")


def arguments(argv: list[str]) -> argparse.Namespace:
    parser = evidence.Parser(add_help=False, allow_abbrev=False)
    parser.add_argument(
        "command",
        nargs="?",
        choices=("preflight", "preflight-repair", "verify"),
        default="verify",
    )
    for name in (*COMMON, *REPAIR, *FINAL, "trace"):
        parser.add_argument("--" + name.replace("_", "-"))
    parser.add_argument("--guest-opt-in", action="store_true")
    return parser.parse_args(argv)


def pinned_before(args: argparse.Namespace, plan: Plan) -> Snapshot:
    pin = token(args.before_sha256, SHA)
    outer = obj(
        evidence.pinned_json(Path(args.before), pin, "before_digest"),
        "schema_version plan_sha256 mode state",
    )
    evidence.version(outer["schema_version"])
    require(
        token(outer["plan_sha256"], SHA) == args.plan_sha256
        and outer["mode"] == plan.mode,
        "plan_binding",
    )
    return snapshot(outer["state"], plan, plan.prior, plan.upgrade_run, 1)


def checkpoint_binding(
    row: dict[str, object], args: argparse.Namespace, plan: Plan
) -> None:
    evidence.version(row["schema_version"])
    require(
        row["mode"] == plan.mode and token(row["plan_sha256"], SHA) == args.plan_sha256,
        "plan_binding",
    )
    require(token(row["before_sha256"], SHA) == args.before_sha256, "before_binding")


def receipt_binding(
    row: dict[str, object], args: argparse.Namespace, plan: Plan
) -> None:
    checkpoint_binding(row, args, plan)
    require(
        token(row["repair_checkpoint_sha256"], SHA) == args.repair_checkpoint_sha256,
        "repair_binding",
    )
    isolated = obj(row["isolation"], "kind network_disabled trace_sha256")
    if plan.mode == "synthetic":
        require(
            isolated
            == {"kind": "fixture", "network_disabled": None, "trace_sha256": None}
            and args.trace is None,
            "isolation_binding",
        )
    else:
        if args.trace is None or isolated["trace_sha256"] is None:
            raise FileNotFoundError
        require(
            isolated["kind"] == "disposable_windows_guest"
            and evidence.flag(isolated["network_disabled"]),
            "isolation_binding",
        )
        require(
            evidence.read_input(Path(args.trace), evidence.MAX_TRACE)[0]
            == token(isolated["trace_sha256"], SHA),
            "trace_digest",
        )


def evaluate(args: argparse.Namespace) -> dict[str, object]:
    keys = (
        COMMON
        + (REPAIR if args.command != "preflight" else ())
        + (FINAL if args.command == "verify" else ())
    )
    if any(getattr(args, key) is None for key in keys):
        raise FileNotFoundError
    require(
        all(getattr(args, key) is None for key in (*REPAIR, *FINAL) if key not in keys),
        "arguments",
    )
    require(args.command == "verify" or args.trace is None, "arguments")
    pin = token(args.plan_sha256, SHA)
    plan = parse_plan(evidence.pinned_json(Path(args.plan), pin, "plan_digest"))
    require(plan.case == token(args.case_id, ID), "run_binding")
    if plan.mode == "observed_private" and not args.guest_opt_in:
        raise FileNotFoundError
    require(
        not args.guest_opt_in or plan.mode == "observed_private", "isolation_binding"
    )
    # Version and product mismatches stop before opening packages or snapshots.
    prior = pinned_inventory(Path(args.prior_inventory), plan.prior.inventory_sha256)
    target = pinned_inventory(Path(args.target_inventory), plan.target.inventory_sha256)
    require(plan.repair_file in target, "repair_target")
    for name, role in (
        (args.prior_media, plan.prior),
        (args.target_media, plan.target),
    ):
        digest, _ = evidence.read_input(Path(name), evidence.MAX_MEDIA)
        require(digest == role.media_sha256, "media_digest")
    before = pinned_before(args, plan)
    unrelated = initial_state(before, prior, target)
    if args.command == "preflight":
        return {"verdict": "preflight_consistent", "mode": plan.mode}
    checkpoint = obj(
        evidence.pinned_json(
            Path(args.repair_checkpoint),
            token(args.repair_checkpoint_sha256, SHA),
            "repair_checkpoint_digest",
        ),
        "schema_version mode plan_sha256 before_sha256 upgrade after_upgrade before_repair",
    )
    checkpoint_binding(checkpoint, args, plan)
    action(checkpoint["upgrade"], plan, plan.upgrade_run, 2, plan.upgrade_exit)
    upgraded = snapshot(
        checkpoint["after_upgrade"], plan, plan.target, plan.upgrade_run, 3
    )
    damaged = snapshot(
        checkpoint["before_repair"], plan, plan.target, plan.repair_run, 4
    )
    require(before.boot == upgraded.boot == damaged.boot, "boot_binding")
    obsolete = set(prior) - set(target)
    check_target(upgraded, target, obsolete, unrelated)
    check_target(damaged, target, obsolete, unrelated, damage=plan.repair_file)
    if args.command == "preflight-repair":
        return {"verdict": "repair_preflight_consistent", "mode": plan.mode}
    row = obj(
        evidence.pinned_json(
            Path(args.receipt), token(args.receipt_sha256, SHA), "receipt_digest"
        ),
        "schema_version mode plan_sha256 before_sha256 repair_checkpoint_sha256 repair after_repair isolation",
    )
    receipt_binding(row, args, plan)
    action(row["repair"], plan, plan.repair_run, 5, plan.repair_exit)
    repaired = snapshot(row["after_repair"], plan, plan.target, plan.repair_run, 6)
    require(repaired.boot == before.boot, "boot_binding")
    check_target(repaired, target, obsolete, unrelated)
    return {
        "verdict": "observations_consistent",
        "mode": plan.mode,
        "actions_checked": 2,
        "obsolete_paths_checked": len(obsolete),
        "unrelated_files_checked": len(unrelated),
        "protected_sentinels_checked": len(plan.protected),
    }


def main() -> int:
    try:
        result = evaluate(arguments(sys.argv[1:]))
        code = 0
    except FileNotFoundError:
        result, code = (
            {"verdict": "not_evaluated", "reason": "missing_prerequisites"},
            3,
        )
    except Refusal as exc:
        result, code = {"verdict": "refused", "reason": str(exc)}, 2
    except (OSError, UnicodeError, ValueError, RecursionError):
        result, code = {"verdict": "refused", "reason": "input_unavailable"}, 2
    sys.stdout.buffer.write(
        (json.dumps(result, sort_keys=True, separators=(",", ":")) + "\n").encode(
            "ascii"
        )
    )
    return code


if __name__ == "__main__":
    raise SystemExit(main())
