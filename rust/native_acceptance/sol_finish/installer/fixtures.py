"""In-memory controls; no native UI, media execution, or writes."""

from __future__ import annotations

from copy import deepcopy
from hashlib import sha256
from pathlib import Path
from typing import Callable

from ...offline_setup import verify as v
from ...setup_guest_evidence import collect
from ...upgrade_compat import verify as up
from . import rollback, verify

CASE = "a" * 32
RUN = "b" * 32
SCOPE = "c" * 32
BOOT = "d" * 32
PRODUCT = "e" * 32
REPAIR = "f" * 32
BEFORE = "a" * 64
PLAN = "b" * 64
PROTECTED = {"shared_runtime": "c" * 64, "user_data": "d" * 64}
REG_CURRENT, REG_PRIOR = "e" * 64, "f" * 64
MODE = "synthetic"
PRIOR_MEDIA, CURRENT_MEDIA = b"inert prior media", b"inert current media"
PRIOR_FILES = {"crew-native.exe": "1" * 64, "old.txt": "2" * 64}
CURRENT_FILES = {"crew-native.exe": "3" * 64, "new.txt": "4" * 64}
UNRELATED = {"unrelated.txt": "5" * 64}


def digest(data: bytes) -> str:
    return sha256(data).hexdigest()


def write(root: Path, name: str, value: object) -> str:
    raw = collect.encoded(value)
    (root / name).write_bytes(raw)
    return digest(raw)


def sums(value: dict[str, str]) -> bytes:
    return "".join(f"{pin}  {name}\n" for name, pin in sorted(value.items())).encode(
        "ascii"
    )


def roles() -> tuple[dict[str, str], dict[str, str]]:
    def item(version: str, media: bytes, files: dict[str, str]) -> dict[str, str]:
        return {
            "product_id": PRODUCT,
            "version": version,
            "media_sha256": digest(media),
            "inventory_sha256": digest(sums(files)),
        }

    return item("1.3.0", PRIOR_MEDIA, PRIOR_FILES), item(
        "1.4.0", CURRENT_MEDIA, CURRENT_FILES
    )


def settings_report() -> dict[str, object]:
    return dict(
        schema_version=1,
        route="settings",
        verdict="settings_removal_observed",
        action="remove",
        exact_before=1,
        exact_after=0,
        registry_before=1,
        registry_after=0,
        ui_witness=True,
        refreshed=True,
        payload_present=False,
        child_exit=None,
        marker=True,
        user_unchanged=True,
        shared_unchanged=True,
    )


def rollback_inputs() -> dict[str, object]:
    prior, current = roles()
    return dict(
        scope_id=SCOPE,
        prior=prior,
        current=current,
        protected=PROTECTED,
        current_registration_sha256=REG_CURRENT,
        prior_registration_sha256=REG_PRIOR,
        exit_code=0,
    )


def approval(pin: str) -> dict[str, object]:
    return dict(
        schema_version=1,
        mode=MODE,
        plan_sha256=pin,
        case_id=CASE,
        run_id=RUN,
        scope_id=SCOPE,
        action="restore_approved_prior",
        approved=True,
    )


def rollback_state(order: int) -> dict[str, object]:
    prior, current = roles()
    role = current if order == 1 else prior
    return dict(
        order=order,
        scope_id=SCOPE,
        boot_id=BOOT,
        product_id=role["product_id"],
        version=role["version"],
        registration_sha256=REG_CURRENT if order == 1 else REG_PRIOR,
        files={**(CURRENT_FILES if order == 1 else PRIOR_FILES), **UNRELATED},
        protected=PROTECTED,
        reboot_pending=False,
    )


def rollback_result() -> dict[str, object]:
    return dict(
        process=dict(
            order=2,
            run_id=RUN,
            action="restore_approved_prior",
            image_sha256=digest(PRIOR_MEDIA),
            exit_code=0,
            completed=True,
            auto_reboot=False,
        ),
        after=rollback_state(3),
    )


def uac_result(state: dict[str, object], before_pin: str) -> dict[str, object]:
    after = dict(state, order=3)
    return dict(
        event=dict(
            case_id=CASE,
            run_id=RUN,
            before_sha256=before_pin,
            stage="uac_denied",
            exit_code=None,
            image_sha256=None,
            elevation_witness="operator_denied",
            reboot_requested=False,
            auto_reboot=False,
            network_disabled=None,
            network_attempts=None,
            trace_sha256=None,
            launch=None,
        ),
        after=after,
    )


def upgrade_plan() -> dict[str, object]:
    prior, current = roles()
    return dict(
        schema_version=1,
        mode=MODE,
        case_id=CASE,
        upgrade_run_id=RUN,
        repair_run_id=REPAIR,
        scope_id=SCOPE,
        prior=prior,
        target=current,
        repair_file="crew-native.exe",
        protected=PROTECTED,
        upgrade_exit=0,
        repair_exit=0,
    )


def refused(fn: Callable[[], object], code: str) -> None:
    try:
        fn()
    except v.Refusal as exc:
        v.require(str(exc) == code, "fixture_verdict")
    else:
        raise v.Refusal("fixture_verdict")


def self_test() -> dict[str, object]:
    verify.interface("verifiers", verify.ROOT)
    report = settings_report()
    verify.settings(report)
    refused(
        lambda: verify.settings(
            dict(report, route="direct", verdict="direct_control_only", child_exit=0)
        ),
        "settings_route",
    )
    refused(
        lambda: verify.settings(dict(report, exact_before=True)), "settings_identity"
    )
    policy = rollback.parse(rollback_inputs())
    rollback.authorize(approval(PLAN), MODE, PLAN, CASE, RUN, policy)
    before = rollback.snapshot(rollback_state(1), policy, 1)
    unrelated = up.initial_state(before, CURRENT_FILES, PRIOR_FILES)
    result = rollback_result()
    rollback.finish(result, policy, RUN, before, PRIOR_FILES, CURRENT_FILES, unrelated)
    refused(
        lambda: rollback.authorize(
            dict(approval(PLAN), approved=False), MODE, PLAN, CASE, RUN, policy
        ),
        "rollback_authority",
    )
    stale = dict(
        result,
        after=dict(
            rollback_state(3),
            files={**PRIOR_FILES, **UNRELATED, "new.txt": CURRENT_FILES["new.txt"]},
        ),
    )
    refused(
        lambda: rollback.finish(
            stale, policy, RUN, before, PRIOR_FILES, CURRENT_FILES, unrelated
        ),
        "obsolete_owned_present",
    )
    up_plan = upgrade_plan()
    up.parse_plan(up_plan)
    prior, current = roles()
    refused(
        lambda: up.parse_plan(dict(up_plan, prior=current, target=prior)),
        "version_not_upgrade",
    )
    different = deepcopy(current)
    different["product_id"] = "9" * 32
    refused(lambda: up.parse_plan(dict(up_plan, target=different)), "product_mismatch")
    return dict(
        schema_version=1,
        mode="synthetic",
        verdict="fixture_checks_passed",
        positive_controls=3,
        refusal_controls=6,
        package_accepted=False,
        actual_guest="not_evaluated",
    )
