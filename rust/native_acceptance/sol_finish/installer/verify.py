"""Compose pinned Windows lifecycle observations; never perform an action."""

from __future__ import annotations

import argparse
from dataclasses import dataclass
import json
from pathlib import Path
import sys

from ...offline_setup import verify as v
from ...setup_guest_evidence import collect
from ...upgrade_compat import verify as up
from . import rollback

ROOT = Path(__file__).resolve().parents[2]
UPGRADE = "594a45f96c84e3c0d7207ba55d40275796712f8d"
SETTINGS = "f4bca774748e9d93a564729c017a12e89b6a34b1"
SETUP = ("fresh", "repair", "cancel", "uac_denied", "tampered", "reboot_required")
CASES = (*SETUP, "settings_removal", "upgrade", "rollback")
VERIFIER_FILES = (
    "offline_setup/verify.py",
    "setup_guest_evidence/collect.py",
    "upgrade_compat/verify.py",
    "offline_lifecycle/runner.py",
)
SETTINGS_FILES = (
    "settings_removal/Guest.ps1",
    "settings_removal/Contract.ps1",
    "settings_removal/SettingsUI.ps1",
)
REPORT_KEYS = "schema_version route verdict action exact_before exact_after registry_before registry_after ui_witness refreshed payload_present child_exit marker user_unchanged shared_unchanged"
SETTINGS_BLOCKED = frozenset(
    {
        "blocked_guest_required",
        "guest_environment_unavailable",
        "settings_ui_unavailable",
        "guest_probe_inconclusive",
        "guest_network_present",
    }
)


@dataclass(frozen=True)
class Case:
    mode: str
    scenario: str
    case: str
    run: str
    pin: str
    inputs: object


def file_digest(path: Path, expected: object, reason: str, limit: int) -> None:
    v.require(v.read_input(path, limit)[0] == v.token(expected, v.SHA), reason)


def interface(group: str, base: Path) -> dict[str, object]:
    _, raw = v.read_input(
        Path(__file__).with_name("interfaces.json"), v.MAX_JSON, capture=True
    )
    metadata = v.obj(json.loads(raw, object_pairs_hook=v.unique), "settings verifiers")
    selected = v.obj(metadata[group], "revision files")
    names, revision = (
        (SETTINGS_FILES, SETTINGS) if group == "settings" else (VERIFIER_FILES, UPGRADE)
    )
    v.require(selected["revision"] == revision, "interface_revision")
    pins = v.obj(selected["files"], " ".join(names))
    for name, pin in pins.items():
        file_digest(base / name, pin, "interface_digest", v.MAX_JSON)
    return pins


def read_case(args: argparse.Namespace, root: Path, mode: str) -> Case:
    pin = v.token(args.plan_sha256, v.SHA)
    plan = v.obj(
        v.pinned_json(root / "plan.json", pin, "plan_digest"),
        "schema_version mode scenario case_id run_id inputs",
    )
    v.version(plan["schema_version"])
    v.require(plan["mode"] == mode, "evidence_mode")
    case, run = (v.token(plan[key], v.NONCE) for key in ("case_id", "run_id"))
    v.require(case != run, "run_binding")
    return Case(mode, v.pick(plan["scenario"], CASES), case, run, pin, plan["inputs"])


def pinned_before(root: Path, case: Case, pin: str) -> object:
    value = v.pinned_json(root / "before.json", pin, "before_digest")
    if case.scenario != "rollback":
        return value
    row = v.obj(value, "schema_version mode plan_sha256 case_id run_id state")
    v.version(row["schema_version"])
    v.require(
        (row["mode"], row["plan_sha256"], row["case_id"], row["run_id"])
        == (case.mode, case.pin, case.case, case.run),
        "before_binding",
    )
    return row["state"]


def setup_arguments(
    root: Path, case: Case, before_pin: str
) -> tuple[argparse.Namespace, v.Plan, object]:
    row = v.obj(case.inputs, "upstream_plan_sha256 layout_sha256 candidate_sha256")
    command = argparse.Namespace(
        plan=root / "upstream-plan.json",
        plan_sha256=v.token(row["upstream_plan_sha256"], v.SHA),
        candidate=root / "current.setup",
        candidate_sha256=v.token(row["candidate_sha256"], v.SHA),
        media=root / "altered.setup" if case.scenario == "tampered" else None,
        scenario="fresh" if case.scenario == "uac_denied" else case.scenario,
        run_id=case.run,
    )
    plan = v.parse_plan(
        v.pinned_json(command.plan, command.plan_sha256, "upstream_plan_digest")
    )
    v.require(
        (plan.mode, plan.run, plan.scenario, plan.candidate)
        == (case.mode, case.run, command.scenario, command.candidate_sha256),
        "upstream_plan_binding",
    )
    file_digest(command.candidate, plan.candidate, "candidate_digest", v.MAX_MEDIA)
    if command.media is not None:
        file_digest(command.media, plan.media, "media_digest", v.MAX_MEDIA)
    item = v.obj(
        pinned_before(root, case, before_pin),
        "schema_version mode binding media_sha256 root_id before",
    )
    v.version(item["schema_version"])
    v.token(item["root_id"], v.SHA)
    expected = dict(
        case_id=case.case,
        run_id=case.run,
        scenario=plan.scenario,
        plan_sha256=command.plan_sha256,
        layout_sha256=v.token(row["layout_sha256"], v.SHA),
    )
    v.require(
        item["mode"] == case.mode
        and item["binding"] == expected
        and item["media_sha256"] == plan.media,
        "before_binding",
    )
    before = v.snapshot(item["before"], 1)
    v.require(
        not before.pending
        and before.launch is None
        and before.retained == plan.retained,
        "before_state",
    )
    if plan.scenario == "repair":
        damaged = [k for k, h in before.files.items() if plan.files.get(k) != h]
        v.require(
            before.registered
            and before.files.keys() == plan.files.keys()
            and damaged == [plan.repair]
            and before.scope not in (plan.clean, plan.healthy),
            "before_state",
        )
    else:
        v.require(v.clean(before, plan), "before_state")
    return command, plan, item["before"]


def uac(
    value: object,
    case: Case,
    plan: v.Plan,
    before_raw: object,
    before_pin: str,
    trace_pin: str | None,
) -> None:
    row = v.obj(value, "event after")
    e = v.obj(row["event"], collect.EVENT)
    v.require(
        (e["case_id"], e["run_id"], e["before_sha256"])
        == (case.case, case.run, before_pin),
        "run_binding",
    )
    v.require(
        e["stage"] == "uac_denied"
        and e["image_sha256"] is None
        and e["exit_code"] is None
        and e["launch"] is None
        and e["reboot_requested"] is False
        and e["auto_reboot"] is False,
        "uac_conflict",
    )
    if e["elevation_witness"] == "not_observed":
        raise FileNotFoundError
    v.require(e["elevation_witness"] == "operator_denied", "uac_conflict")
    if case.mode == "observed_private":
        v.require(
            e["trace_sha256"] == trace_pin
            and e["network_disabled"] is True
            and type(e["network_attempts"]) is int
            and e["network_attempts"] == 0,
            "isolation_binding",
        )
    else:
        v.require(
            all(
                e[k] is None
                for k in ("trace_sha256", "network_disabled", "network_attempts")
            ),
            "isolation_binding",
        )
    before, after = v.snapshot(before_raw, 1), v.snapshot(row["after"], 3)
    v.require(before == after and v.clean(after, plan), "uac_state_changed")


def settings(value: object) -> None:
    if isinstance(value, dict) and value.keys() == {
        "schema_version",
        "route",
        "verdict",
    }:
        v.version(value["schema_version"])
        if (
            value["route"] == "settings"
            and isinstance(value["verdict"], str)
            and value["verdict"] in SETTINGS_BLOCKED
        ):
            raise FileNotFoundError
    row = v.obj(value, REPORT_KEYS)
    v.version(row["schema_version"])
    v.require(
        row["route"] == "settings" and row["action"] == "remove", "settings_route"
    )
    v.require(
        row["verdict"] == "settings_removal_observed" and row["child_exit"] is None,
        "settings_verdict",
    )
    for key, expected in (
        ("exact_before", 1),
        ("exact_after", 0),
        ("registry_before", 1),
        ("registry_after", 0),
    ):
        v.require(type(row[key]) is int and row[key] == expected, "settings_identity")
    for key in (
        "ui_witness",
        "refreshed",
        "marker",
        "user_unchanged",
        "shared_unchanged",
    ):
        v.require(v.flag(row[key]), "settings_state")
    v.require(not v.flag(row["payload_present"]), "settings_state")


def setup_result(
    root: Path,
    case: Case,
    before_pin: str,
    result_pin: str,
    trace: Path | None,
    trace_pin: str | None,
) -> str:
    args, plan, before = setup_arguments(root, case, before_pin)
    value = v.pinned_json(root / "result.json", result_pin, "result_digest")
    if case.scenario == "uac_denied":
        uac(value, case, plan, before, before_pin, trace_pin)
        return "uac_denial_witness_consistent_outside_setup_v1"
    row = v.obj(
        value,
        "schema_version mode scenario run_id plan_sha256 before process after isolation",
    )
    v.require(
        collect.encoded(row["before"]) == collect.encoded(before), "before_binding"
    )
    iso = v.obj(row["isolation"], "kind network_disabled network_attempts trace_sha256")
    v.require(iso["trace_sha256"] == trace_pin, "isolation_binding")
    args.evidence, args.evidence_sha256, args.trace = (
        root / "result.json",
        result_pin,
        trace,
    )
    verdict = v.verify(args)["verdict"]
    return (
        "reboot_pending"
        if verdict == "reboot_pending"
        else "setup_observations_consistent"
    )


def upgrade_arguments(root: Path, case: Case, before_pin: str) -> argparse.Namespace:
    row = v.obj(case.inputs, "upstream_plan_sha256")
    pin = v.token(row["upstream_plan_sha256"], v.SHA)
    source = root / "upstream-plan.json"
    plan = up.parse_plan(v.pinned_json(source, pin, "upstream_plan_digest"))
    v.require(
        (plan.case, plan.upgrade_run, plan.mode) == (case.case, case.run, case.mode),
        "upstream_plan_binding",
    )
    return argparse.Namespace(
        command="preflight",
        guest_opt_in=case.mode == "observed_private",
        case_id=case.case,
        plan=source,
        plan_sha256=pin,
        prior_media=root / "prior.setup",
        target_media=root / "current.setup",
        prior_inventory=root / "prior.sums",
        target_inventory=root / "current.sums",
        before=root / "before.json",
        before_sha256=before_pin,
        repair_checkpoint=None,
        repair_checkpoint_sha256=None,
        receipt=None,
        receipt_sha256=None,
        trace=None,
    )


def required(value: object) -> str:
    if value is None:
        raise FileNotFoundError
    return v.token(value, v.SHA)


def observation(
    root: Path, case: Case, pin: str, before_pin: str | None
) -> tuple[str, Path | None, str | None]:
    row = v.obj(
        v.pinned_json(root / "observation.json", pin, "observation_digest"),
        "schema_version mode scenario case_id run_id plan_sha256 before_sha256 result_sha256 isolation_sha256 network_disabled network_attempts",
    )
    v.version(row["schema_version"])
    v.require(
        (
            row["mode"],
            row["scenario"],
            row["case_id"],
            row["run_id"],
            row["plan_sha256"],
            row["before_sha256"],
        )
        == (case.mode, case.scenario, case.case, case.run, case.pin, before_pin),
        "observation_binding",
    )
    result = v.token(row["result_sha256"], v.SHA)
    if case.mode == "synthetic":
        v.require(
            all(
                row[k] is None
                for k in ("isolation_sha256", "network_disabled", "network_attempts")
            ),
            "isolation_binding",
        )
        return result, None, None
    if row["network_disabled"] is None or row["network_attempts"] is None:
        raise FileNotFoundError
    v.require(
        v.flag(row["network_disabled"])
        and type(row["network_attempts"]) is int
        and row["network_attempts"] == 0,
        "isolation_binding",
    )
    trace_pin = required(row["isolation_sha256"])
    trace = root / "isolation.trace"
    file_digest(trace, trace_pin, "isolation_digest", v.MAX_TRACE)
    return result, trace, trace_pin


def settings_sources(root: Path, case: Case) -> None:
    row = v.obj(case.inputs, "settings_revision nonce")
    v.require(
        row["settings_revision"] == SETTINGS and row["nonce"] == case.run,
        "settings_source",
    )
    if case.mode == "observed_private":
        interface("settings", root)


def evaluate(
    args: argparse.Namespace, *, mode: str = "observed_private"
) -> dict[str, object]:
    if (
        (mode == "observed_private" and not args.guest_opt_in)
        or args.root is None
        or args.plan_sha256 is None
    ):
        raise FileNotFoundError
    root = collect.local_directory(Path(args.root))
    interface("verifiers", ROOT)
    case = read_case(args, root, mode)
    v.require(args.approval_sha256 is None or case.scenario == "rollback", "arguments")
    v.require(
        args.repair_sha256 is None
        or (case.scenario == "upgrade" and not args.preflight),
        "arguments",
    )
    v.require(not args.preflight or args.observation_sha256 is None, "arguments")
    before_pin = None
    if case.scenario == "settings_removal":
        v.require(args.before_sha256 is None, "arguments")
    else:
        before_pin = required(args.before_sha256)
    if case.scenario == "rollback":
        if before_pin is None:
            raise FileNotFoundError
        policy = rollback.parse(case.inputs)
        v.require(policy.scope not in (case.case, case.run), "scope_binding")
        approval = v.pinned_json(
            root / "rollback-approval.json",
            required(args.approval_sha256),
            "approval_digest",
        )
        rollback.authorize(approval, case.mode, case.pin, case.case, case.run, policy)
        prior, current = rollback.media_and_inventories(root, policy)
        before = rollback.snapshot(pinned_before(root, case, before_pin), policy, 1)
        unrelated = up.initial_state(before, current, prior)
        if not args.preflight:
            result_pin, _, _ = observation(
                root, case, required(args.observation_sha256), before_pin
            )
            rollback.finish(
                v.pinned_json(root / "result.json", result_pin, "result_digest"),
                policy,
                case.run,
                before,
                prior,
                current,
                unrelated,
            )
        verdict = "authorized_rollback_observations_consistent"
    elif case.scenario == "settings_removal":
        settings_sources(root, case)
        if not args.preflight:
            result_pin, _, _ = observation(
                root, case, required(args.observation_sha256), before_pin
            )
            settings(v.pinned_json(root / "result.json", result_pin, "result_digest"))
        verdict = "settings_fixture_observations_consistent"
    else:
        if before_pin is None:
            raise FileNotFoundError
        if case.scenario == "upgrade":
            call = upgrade_arguments(root, case, before_pin)
            if not args.preflight:
                result_pin, trace, trace_pin = observation(
                    root, case, required(args.observation_sha256), before_pin
                )
                if trace_pin is not None:
                    row = v.pinned_json(
                        root / "result.json", result_pin, "result_digest"
                    )
                    v.require(isinstance(row, dict), "schema")
                    assert isinstance(row, dict)
                    iso = v.obj(
                        row.get("isolation"), "kind network_disabled trace_sha256"
                    )
                    v.require(iso["trace_sha256"] == trace_pin, "isolation_binding")
                call.command = "verify"
                call.repair_checkpoint, call.repair_checkpoint_sha256 = (
                    root / "repair.json",
                    required(args.repair_sha256),
                )
                call.receipt, call.receipt_sha256, call.trace = (
                    root / "result.json",
                    result_pin,
                    trace,
                )
            up.evaluate(call)
            verdict = "upgrade_repair_observations_consistent"
        else:
            if args.preflight:
                setup_arguments(root, case, before_pin)
                verdict = "preflight_consistent"
            else:
                result_pin, trace, trace_pin = observation(
                    root, case, required(args.observation_sha256), before_pin
                )
                verdict = setup_result(
                    root, case, before_pin, result_pin, trace, trace_pin
                )
    return {
        "schema_version": 1,
        "mode": case.mode,
        "scenario": case.scenario,
        "verdict": "preflight_consistent" if args.preflight else verdict,
        "actual_guest": "not_attested",
        "package_accepted": False,
    }


def main() -> int:
    parser = v.Parser(allow_abbrev=False, add_help=False)
    for name in (
        "root",
        "plan-sha256",
        "before-sha256",
        "observation-sha256",
        "approval-sha256",
        "repair-sha256",
    ):
        parser.add_argument("--" + name)
    for name in ("guest-opt-in", "preflight", "self-test"):
        parser.add_argument("--" + name, action="store_true")
    try:
        args = parser.parse_args()
        if args.self_test:
            from . import fixtures

            v.require(
                all(
                    val is False or val is None
                    for key, val in vars(args).items()
                    if key != "self_test"
                ),
                "arguments",
            )
            result = fixtures.self_test()
        else:
            result = evaluate(args)
        code = 0
    except FileNotFoundError:
        result, code = (
            {"verdict": "not_evaluated", "reason": "missing_prerequisites"},
            3,
        )
    except v.Refusal as exc:
        result, code = {"verdict": "refused", "reason": str(exc)}, 2
    except (OSError, ValueError, RecursionError):
        result, code = {"verdict": "refused", "reason": "input_unavailable"}, 2
    sys.stdout.buffer.write(collect.encoded(result))
    return code


if __name__ == "__main__":
    raise SystemExit(main())
