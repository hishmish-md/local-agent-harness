"""Reconcile read-only Setup observations; never execute an installer."""

import argparse
import ctypes
from dataclasses import dataclass
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import stat
import sys
from typing import NoReturn


SCENARIOS = ("fresh", "repair", "cancel", "tampered", "reboot_required", "uninstall")
MODES = ("synthetic", "observed_private")
RESULT = {
    "fresh": "completed",
    "repair": "completed",
    "cancel": "cancelled",
    "tampered": "media_refused",
    "reboot_required": "reboot_required",
    "uninstall": "completed",
}
SHA = re.compile(r"[0-9a-f]{64}")
NONCE = re.compile(r"[0-9a-f]{32}")
ALIAS = re.compile(r"[a-z][a-z0-9-]{0,39}")
MAX_JSON = 256 * 1024
MAX_MEDIA = 8 * 1024**3
MAX_TRACE = 1024**3


class Refusal(ValueError):
    """An allowlisted status code, never raw input."""


class Parser(argparse.ArgumentParser):
    def error(self, message: str) -> NoReturn:
        raise Refusal("arguments")


def require(condition: bool, reason: str = "schema") -> None:
    if not condition:
        raise Refusal(reason)


def token(value: object, pattern: re.Pattern[str]) -> str:
    if isinstance(value, str) and pattern.fullmatch(value):
        return value
    raise Refusal("schema")


def pick(value: object, choices: tuple[str, ...]) -> str:
    if isinstance(value, str) and value in choices:
        return value
    raise Refusal("schema")


def obj(value: object, keys: str) -> dict[str, object]:
    if not isinstance(value, dict) or value.keys() != set(keys.split()):
        raise Refusal("schema")
    return value


def version(value: object) -> None:
    require(type(value) is int and value == 1)


def flag(value: object) -> bool:
    if type(value) is not bool:
        raise Refusal("schema")
    return value


def exit_code(value: object) -> int | None:
    if value is None:
        return None
    if type(value) is not int or not 0 <= value <= 0xFFFFFFFF:
        raise Refusal("schema")
    return value


def unique(pairs: list[tuple[str, object]]) -> dict[str, object]:
    result: dict[str, object] = {}
    for key, value in pairs:
        require(key not in result)
        result[key] = value
    return result


def read_input(path: Path, limit: int, *, capture: bool = False) -> tuple[str, bytes]:
    full = path.absolute()
    require(".." not in full.parts, "unsafe_input")
    if sys.platform == "win32":
        require(
            bool(re.fullmatch(r"[A-Za-z]:", full.drive))
            and not any(":" in p for p in full.parts[1:]),
            "unsafe_input",
        )
        require(
            ctypes.windll.kernel32.GetDriveTypeW(ctypes.c_wchar_p(full.anchor)) == 3,
            "unsafe_input",
        )
    for part in (*reversed(full.parents), full):
        info = part.lstat()
        type_check = stat.S_ISREG if part == full else stat.S_ISDIR
        require(
            type_check(info.st_mode)
            and not getattr(info, "st_file_attributes", 0)
            & stat.FILE_ATTRIBUTE_REPARSE_POINT,
            "unsafe_input",
        )
    hashobj = sha256()
    data = bytearray()
    with full.open("rb") as stream:
        initial = os.fstat(stream.fileno())
        remaining = initial.st_size
        require(stat.S_ISREG(initial.st_mode) and 0 < remaining <= limit, "input_size")
        while remaining:
            chunk = stream.read(min(remaining, 1024 * 1024))
            require(bool(chunk), "changed_input")
            hashobj.update(chunk)
            if capture:
                data.extend(chunk)
            remaining -= len(chunk)
        require(not stream.read(1), "changed_input")
        current = os.fstat(stream.fileno())
        require(
            (initial.st_size, initial.st_mtime_ns)
            == (current.st_size, current.st_mtime_ns),
            "changed_input",
        )
    return hashobj.hexdigest(), bytes(data)


def pinned_json(path: Path, pin: str, label: str) -> object:
    digest, data = read_input(path, MAX_JSON, capture=True)
    require(digest == pin, label)
    try:
        return json.loads(data.decode("utf-8"), object_pairs_hook=unique)
    except (ValueError, RecursionError) as exc:
        raise Refusal("schema") from exc


def owned(value: object) -> dict[str, str]:
    if not isinstance(value, dict) or len(value) > 256:
        raise Refusal("schema")
    return {token(k, ALIAS): token(v, SHA) for k, v in value.items()}


def protected(value: object, *, allow_missing: bool = False) -> dict[str, str | None]:
    return {
        key: None if allow_missing and item is None else token(item, SHA)
        for key, item in obj(value, "shared_runtime user_data").items()
    }


@dataclass(frozen=True)
class Plan:
    mode: str
    scenario: str
    run: str
    candidate: str
    media: str
    files: dict[str, str]
    retained: dict[str, str | None]
    clean: str
    healthy: str
    repair: str | None
    exit_code: int | None


def parse_plan(value: object) -> Plan:
    row = obj(
        value,
        "schema_version mode scenario run_id candidate_sha256 media_sha256 owned protected clean_scope_sha256 installed_scope_sha256 repair_target exit_code",
    )
    version(row["schema_version"])
    mode, scenario = pick(row["mode"], MODES), pick(row["scenario"], SCENARIOS)
    candidate, media = (
        token(row["candidate_sha256"], SHA),
        token(row["media_sha256"], SHA),
    )
    files, retained = owned(row["owned"]), protected(row["protected"])
    clean_scope, healthy_scope = (
        token(row["clean_scope_sha256"], SHA),
        token(row["installed_scope_sha256"], SHA),
    )
    require(clean_scope != healthy_scope)
    repair = (
        None if row["repair_target"] is None else token(row["repair_target"], ALIAS)
    )
    code = exit_code(row["exit_code"])
    tampered = scenario == "tampered"
    require(
        "app" in files
        and (candidate != media) == tampered
        and (code is None) == tampered
    )
    require(scenario != "uninstall" or "uninstaller" in files)
    require(
        (scenario == "repair" and repair in files)
        or (scenario != "repair" and repair is None)
    )
    return Plan(
        mode,
        scenario,
        token(row["run_id"], NONCE),
        candidate,
        media,
        files,
        retained,
        clean_scope,
        healthy_scope,
        repair,
        code,
    )


@dataclass(frozen=True)
class Snapshot:
    boot: str
    files: dict[str, str]
    retained: dict[str, str | None]
    registered: bool
    pending: bool
    scope: str
    launch: tuple[str, bool] | None


def snapshot(value: object, position: int) -> Snapshot:
    row = obj(
        value,
        "order boot_id owned protected registered reboot_pending scope_sha256 launch",
    )
    require(type(row["order"]) is int and row["order"] == position, "order")
    launch = None
    if row["launch"] is not None:
        app = obj(row["launch"], "exe_sha256 window_observed")
        launch = token(app["exe_sha256"], SHA), flag(app["window_observed"])
    return Snapshot(
        token(row["boot_id"], NONCE),
        owned(row["owned"]),
        protected(row["protected"], allow_missing=True),
        flag(row["registered"]),
        flag(row["reboot_pending"]),
        token(row["scope_sha256"], SHA),
        launch,
    )


def isolation(value: object, mode: str, trace: Path | None) -> None:
    row = obj(value, "kind network_disabled network_attempts trace_sha256")
    if mode == "synthetic":
        require(
            row["kind"] == "fixture"
            and trace is None
            and all(row[k] is None for k in row if k != "kind"),
            "isolation",
        )
        return
    require(
        row["kind"] == "disposable_windows_guest"
        and row["network_disabled"] is True
        and type(row["network_attempts"]) is int
        and row["network_attempts"] == 0,
        "isolation",
    )
    if trace is None:
        raise Refusal("isolation")
    expected = token(row["trace_sha256"], SHA)
    require(read_input(trace, MAX_TRACE)[0] == expected, "trace_digest")


def process(value: object, plan: Plan) -> None:
    row = obj(
        value,
        "order media_sha256 image_sha256 started exit_code result auto_reboot media_gate",
    )
    require(type(row["order"]) is int and row["order"] == 2, "order")
    started, restart = flag(row["started"]), flag(row["auto_reboot"])
    result = pick(row["result"], tuple(sorted(set(RESULT.values()))))
    code = exit_code(row["exit_code"])
    gate = pick(
        row["media_gate"], ("matched_before_execution", "rejected_before_execution")
    )
    expected_gate = (
        "rejected_before_execution"
        if plan.scenario == "tampered"
        else "matched_before_execution"
    )
    require(token(row["media_sha256"], SHA) == plan.media, "process_media")
    image = None if row["image_sha256"] is None else token(row["image_sha256"], SHA)
    expected_image = (
        None
        if plan.scenario == "tampered"
        else plan.files["uninstaller"]
        if plan.scenario == "uninstall"
        else plan.candidate
    )
    require(image == expected_image, "process_image")
    require(
        started == (plan.scenario != "tampered")
        and not restart
        and result == RESULT[plan.scenario]
        and code == plan.exit_code
        and gate == expected_gate,
        "process_outcome",
    )


def clean(state: Snapshot, plan: Plan) -> bool:
    return not state.files and not state.registered and state.scope == plan.clean


def installed(state: Snapshot, plan: Plan) -> bool:
    return (
        state.files == plan.files and state.registered and state.scope == plan.healthy
    )


def assert_states(before: Snapshot, after: Snapshot, plan: Plan) -> None:
    scenario = plan.scenario
    require(before.retained == plan.retained == after.retained, "protected_changed")
    require(before.boot == after.boot, "boot_changed")
    require(
        not before.pending and after.pending == (scenario == "reboot_required"),
        "reboot_state",
    )
    require(
        before.launch is None and (scenario == "fresh" or after.launch is None),
        "launch_state",
    )
    if scenario == "fresh":
        require(
            clean(before, plan)
            and installed(after, plan)
            and after.launch == (plan.files["app"], True),
            "fresh_state",
        )
    elif scenario == "repair":
        damaged = [
            key for key, digest in before.files.items() if plan.files.get(key) != digest
        ]
        require(
            before.registered
            and before.files.keys() == plan.files.keys()
            and damaged == [plan.repair]
            and before.scope not in (plan.clean, after.scope)
            and installed(after, plan),
            "repair_state",
        )
    elif scenario in ("cancel", "tampered"):
        require(clean(before, plan) and clean(after, plan), f"{scenario}_state")
    elif scenario == "reboot_required":
        require(
            clean(before, plan)
            and all(plan.files.get(k) == v for k, v in after.files.items())
            and (
                after.scope != plan.clean or (not after.files and not after.registered)
            ),
            "reboot_state",
        )
    elif scenario == "uninstall":
        require(installed(before, plan) and clean(after, plan), "uninstall_state")
    else:
        raise Refusal("schema")


def verify(args: argparse.Namespace) -> dict[str, object]:
    require(
        bool(
            SHA.fullmatch(args.candidate_sha256)
            and SHA.fullmatch(args.plan_sha256)
            and SHA.fullmatch(args.evidence_sha256)
            and NONCE.fullmatch(args.run_id)
        ),
        "arguments",
    )
    plan = parse_plan(pinned_json(args.plan, args.plan_sha256, "plan_digest"))
    require((plan.scenario, plan.run) == (args.scenario, args.run_id), "run_binding")
    require(plan.candidate == args.candidate_sha256, "candidate_binding")
    require((args.media is not None) == (plan.scenario == "tampered"), "arguments")
    require(
        read_input(args.candidate, MAX_MEDIA)[0] == plan.candidate, "candidate_digest"
    )
    if args.media is not None:
        require(read_input(args.media, MAX_MEDIA)[0] == plan.media, "media_digest")
    value = pinned_json(args.evidence, args.evidence_sha256, "evidence_digest")
    row = obj(
        value,
        "schema_version mode scenario run_id plan_sha256 before process after isolation",
    )
    version(row["schema_version"])
    require(
        (row["mode"], row["scenario"], row["run_id"], row["plan_sha256"])
        == (plan.mode, plan.scenario, plan.run, args.plan_sha256),
        "run_binding",
    )
    isolation(row["isolation"], plan.mode, args.trace)
    before, after = snapshot(row["before"], 1), snapshot(row["after"], 3)
    process(row["process"], plan)
    assert_states(before, after, plan)
    return dict(
        schema_version=1,
        scenario=plan.scenario,
        mode=plan.mode,
        package_accepted=False,
        verdict="reboot_pending"
        if plan.scenario == "reboot_required"
        else "observations_consistent",
    )


def main() -> int:
    parser = Parser(prog="verify.py", description=__doc__, allow_abbrev=False)
    for key in ("candidate", "plan", "evidence"):
        parser.add_argument(f"--{key}", type=Path, required=True)
    for key in ("candidate-sha256", "plan-sha256", "evidence-sha256", "run-id"):
        parser.add_argument(f"--{key}", required=True)
    parser.add_argument("--scenario", choices=SCENARIOS, required=True)
    parser.add_argument("--media", type=Path)
    parser.add_argument("--trace", type=Path)
    try:
        report = verify(parser.parse_args())
    except Refusal as exc:
        sys.stderr.buffer.write(f"Setup evidence refused: {exc}.\n".encode("ascii"))
        return 2
    except (OSError, ValueError):
        sys.stderr.buffer.write(b"Setup evidence refused: input_unavailable.\n")
        return 2
    sys.stdout.buffer.write((json.dumps(report, sort_keys=True) + "\n").encode("ascii"))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
