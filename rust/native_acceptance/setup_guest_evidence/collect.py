"""Collect scoped file observations without launching Setup or changing state."""

import argparse
from hashlib import sha256
import json
from pathlib import Path
import re
import sys

# Explicit sibling, including when this command runs under python -I.
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "offline_setup"))
import verify as v  # noqa: E402


PREREQUISITES = (
    "plan",
    "plan_sha256",
    "candidate_sha256",
    "case_id",
    "run_id",
    "scenario",
)
MAX_ITEMS = 1024
PART = re.compile(r"[A-Za-z0-9_-][A-Za-z0-9_. -]{0,100}")
DEVICE = re.compile(r"(?:con|prn|aux|nul|com[0-9]|lpt[0-9])", re.I)


def encoded(value: object) -> bytes:
    return (json.dumps(value, sort_keys=True, separators=(",", ":")) + "\n").encode(
        "ascii"
    )


def digest(value: object) -> str:
    return sha256(encoded(value)).hexdigest()


def scoped_path(root: Path, value: object) -> Path:
    if not isinstance(value, str):
        raise v.Refusal("layout")
    parts = value.split("/")
    v.require(
        len(parts) <= 12
        and all(
            PART.fullmatch(p)
            and not p.endswith((".", " "))
            and not DEVICE.fullmatch(p.split(".")[0])
            for p in parts
        ),
        "layout",
    )
    return root.joinpath(*parts)


def local_directory(root: Path) -> Path:
    # Match the pinned reader's fixed-drive/no-reparse policy for directories.
    import ctypes
    import stat

    root = root.absolute()
    v.require(".." not in root.parts, "unsafe_input")
    if sys.platform == "win32":
        v.require(
            bool(re.fullmatch(r"[A-Za-z]:", root.drive))
            and not any(":" in p for p in root.parts[1:]),
            "unsafe_input",
        )
        v.require(
            ctypes.windll.kernel32.GetDriveTypeW(ctypes.c_wchar_p(root.anchor)) == 3,
            "unsafe_input",
        )
    v.require(root.parent != root, "unsafe_input")
    for part in (*reversed(root.parents), root):
        info = part.lstat()
        v.require(
            stat.S_ISDIR(info.st_mode)
            and not getattr(info, "st_file_attributes", 0)
            & stat.FILE_ATTRIBUTE_REPARSE_POINT,
            "unsafe_input",
        )
    return root


def root_id(root: Path) -> str:
    info = root.stat()
    return digest([str(root), info.st_dev, info.st_ino])


def file_hash(path: Path) -> str | None:
    try:
        return v.read_input(path, v.MAX_MEDIA)[0]
    except FileNotFoundError:
        return None


def scope_tree(directory: Path) -> list[tuple[str, str, str | None]]:
    # Hash regular file bytes (including empty files) and account for empty
    # directories; never follow links or return filenames in the report.
    import stat

    records: list[tuple[str, str, str | None]] = []
    pending = [directory]
    while pending:
        path = pending.pop()
        key = path.relative_to(directory).as_posix()
        try:
            info = path.lstat()
        except FileNotFoundError:
            v.require(path == directory, "changed_input")
            return [(".", "absent", None)]
        v.require(
            not stat.S_ISLNK(info.st_mode)
            and not getattr(info, "st_file_attributes", 0)
            & stat.FILE_ATTRIBUTE_REPARSE_POINT,
            "unsafe_input",
        )
        if stat.S_ISDIR(info.st_mode):
            records.append((key, "dir", None))
            for child in path.iterdir():
                v.require(len(records) + len(pending) < MAX_ITEMS, "scope_limit")
                pending.append(child)
        elif stat.S_ISREG(info.st_mode) and path != directory:
            # An empty extra file is still residue. Its existence is captured by lstat.
            value = sha256(b"").hexdigest() if info.st_size == 0 else file_hash(path)
            v.require(value is not None, "changed_input")
            records.append((key, "file", value))
        else:
            raise v.Refusal("unsafe_input")
    return sorted(records)


def snapshot(
    root: Path, layout: object, plan: v.Plan, facts: dict[str, object], order: int
) -> dict[str, object]:
    row = v.obj(layout, "owned protected watch")
    owned = v.obj(row["owned"], " ".join(plan.files))
    protected = v.obj(row["protected"], "shared_runtime user_data")
    watch = row["watch"]
    if not isinstance(watch, list) or not 1 <= len(watch) <= 12:
        raise v.Refusal("layout")
    trees = [scoped_path(root, name) for name in watch]
    files = {key: scoped_path(root, path) for key, path in owned.items()}
    sentinels = {key: scoped_path(root, path) for key, path in protected.items()}
    v.require(
        all(
            not parent.is_relative_to(other)
            for i, parent in enumerate(trees)
            for j, other in enumerate(trees)
            if i != j
        ),
        "layout",
    )
    v.require(
        len(set((*files.values(), *sentinels.values()))) == len(files) + len(sentinels),
        "layout",
    )
    v.require(
        all(
            any(path != tree and path.is_relative_to(tree) for tree in trees)
            for path in files.values()
        ),
        "layout",
    )
    v.require(
        all(
            not path.is_relative_to(tree) and not tree.is_relative_to(path)
            for path in sentinels.values()
            for tree in trees
        ),
        "layout",
    )

    # Inspect topology before following any nested paths, with validated ancestors.
    def tree(parent: Path) -> list[tuple[str, str, str | None]]:
        try:
            local_directory(parent.parent)
        except FileNotFoundError:
            return [(".", "absent", None)]
        return scope_tree(parent)

    trees_observed = [tree(path) for path in trees]
    found = {
        key: value
        for key, path in files.items()
        if (value := file_hash(path)) is not None
    }
    retained = {key: file_hash(path) for key, path in sentinels.items()}
    registered = v.flag(facts["registered"])
    registration = facts["registration_sha256"]
    if registered:
        registration = v.token(registration, v.SHA)
    else:
        v.require(registration is None, "snapshot_facts")
    return dict(
        order=order,
        boot_id=v.token(facts["boot_id"], v.NONCE),
        owned=found,
        protected=retained,
        registered=registered,
        reboot_pending=v.flag(facts["reboot_pending"]),
        scope_sha256=digest([trees_observed, registered, registration]),
        launch=None,
    )


def preflight(args: argparse.Namespace) -> tuple[v.Plan, dict[str, str], str]:
    plan_pin = v.token(args.plan_sha256, v.SHA)
    expected = v.token(args.candidate_sha256, v.SHA)
    case_id = v.token(args.case_id, v.NONCE)
    run_id = v.token(args.run_id, v.NONCE)
    plan = v.parse_plan(v.pinned_json(args.plan, plan_pin, "plan_digest"))
    v.require(
        (plan.run, plan.scenario, plan.candidate) == (run_id, args.scenario, expected),
        "run_binding",
    )
    v.require(
        plan.mode == "synthetic" or (sys.platform == "win32" and args.guest_confirmed),
        "guest_opt_in",
    )
    v.require((args.media is not None) == (plan.scenario == "tampered"), "arguments")
    v.require(
        v.read_input(args.candidate, v.MAX_MEDIA)[0] == expected, "candidate_digest"
    )
    media = expected if args.media is None else v.read_input(args.media, v.MAX_MEDIA)[0]
    v.require(media == plan.media, "media_digest")
    binding = dict(
        case_id=case_id,
        run_id=run_id,
        scenario=plan.scenario,
        plan_sha256=plan_pin,
        layout_sha256=v.token(args.layout_sha256, v.SHA),
    )
    return plan, binding, media


FACTS = "case_id run_id phase boot_id registered registration_sha256 reboot_pending"
EVENT = (
    "case_id run_id before_sha256 stage exit_code image_sha256 elevation_witness "
    "reboot_requested auto_reboot network_disabled network_attempts trace_sha256 launch"
)
STAGES = (
    "completed",
    "onboarding_cancelled",
    "preflight_refused",
    "reboot_requested",
    "uac_denied",
    "launch_unknown",
)


def not_evaluated(reason: str, **detail: object) -> dict[str, object]:
    return dict(status="not_evaluated", cases_evaluated=0, reason=reason, **detail)


def collect(args: argparse.Namespace) -> tuple[int, dict[str, object]]:
    missing = [key for key in PREREQUISITES if getattr(args, key) is None]
    if missing:
        return 3, not_evaluated("missing_prerequisites", missing=missing)
    required: tuple[str, ...] = (
        "candidate",
        "layout",
        "layout_sha256",
        "root",
        "facts",
        "facts_sha256",
    )
    if args.phase == "finish":
        required += ("before", "before_sha256", "event", "event_sha256")
    missing = [key for key in required if getattr(args, key) is None]
    if missing:
        return 3, not_evaluated("missing_inputs", missing=missing)
    plan, binding, media = preflight(args)
    layout = v.pinned_json(args.layout, binding["layout_sha256"], "layout_digest")
    facts = v.obj(
        v.pinned_json(args.facts, v.token(args.facts_sha256, v.SHA), "facts_digest"),
        FACTS,
    )
    v.require(
        (facts["case_id"], facts["run_id"], facts["phase"])
        == (binding["case_id"], binding["run_id"], args.phase),
        "run_binding",
    )
    if args.phase == "begin":
        v.require(
            all(
                getattr(args, k) is None
                for k in ("before", "before_sha256", "event", "event_sha256", "trace")
            ),
            "arguments",
        )
        root = local_directory(args.root)
        before = snapshot(root, layout, plan, facts, 1)
        observed = v.snapshot(before, 1)
        v.require(
            not observed.pending and observed.retained == plan.retained, "before_state"
        )
        if plan.scenario in ("fresh", "cancel", "tampered", "reboot_required"):
            v.require(v.clean(observed, plan), "before_state")
        elif plan.scenario == "uninstall":
            v.require(v.installed(observed, plan), "before_state")
        else:
            changed = [k for k, h in observed.files.items() if plan.files.get(k) != h]
            v.require(
                observed.registered
                and observed.files.keys() == plan.files.keys()
                and changed == [plan.repair]
                and observed.scope not in (plan.clean, plan.healthy),
                "before_state",
            )
        return 0, dict(
            schema_version=1,
            mode=plan.mode,
            binding=binding,
            media_sha256=media,
            root_id=root_id(root),
            before=before,
        )

    before_pin = v.token(args.before_sha256, v.SHA)
    checkpoint = v.obj(
        v.pinned_json(args.before, before_pin, "before_digest"),
        "schema_version mode binding media_sha256 root_id before",
    )
    v.version(checkpoint["schema_version"])
    v.require(
        checkpoint["binding"] == binding
        and checkpoint["mode"] == plan.mode
        and checkpoint["media_sha256"] == media,
        "run_binding",
    )
    before_state = v.snapshot(checkpoint["before"], 1)
    event = v.obj(
        v.pinned_json(args.event, v.token(args.event_sha256, v.SHA), "event_digest"),
        EVENT,
    )
    v.require(
        (event["case_id"], event["run_id"], event["before_sha256"])
        == (binding["case_id"], binding["run_id"], before_pin),
        "run_binding",
    )
    stage = v.pick(event["stage"], STAGES)
    witness = v.pick(event["elevation_witness"], ("operator_denied", "not_observed"))
    code = v.exit_code(event["exit_code"])
    image = (
        None if event["image_sha256"] is None else v.token(event["image_sha256"], v.SHA)
    )
    launched = image is not None
    v.require(launched == (code is not None), "process_conflict")
    restart = v.flag(event["reboot_requested"])
    automatic = v.flag(event["auto_reboot"])
    v.require(restart == (stage == "reboot_requested"), "process_conflict")
    if stage == "uac_denied" or witness == "operator_denied":
        v.require(
            stage == "uac_denied"
            and not launched
            and not restart
            and not automatic
            and event["launch"] is None,
            "process_conflict",
        )
        reason = (
            "uac_denial_not_in_v1"
            if witness == "operator_denied"
            else "uac_denial_not_established"
        )
        return 3, not_evaluated(reason)
    if stage == "launch_unknown":
        return 3, not_evaluated("launch_outcome_inconclusive")
    expected_image = (
        plan.files.get("uninstaller") if plan.scenario == "uninstall" else media
    )
    v.require(
        (stage == "preflight_refused" and not launched and media != plan.candidate)
        or (
            stage != "preflight_refused"
            and launched
            and image == expected_image
            and media == plan.candidate
        ),
        "process_conflict",
    )
    if plan.mode == "synthetic":
        v.require(
            args.trace is None
            and all(
                event[key] is None
                for key in ("network_disabled", "network_attempts", "trace_sha256")
            ),
            "isolation",
        )
        isolation: dict[str, object] = dict(
            kind="fixture",
            network_disabled=None,
            network_attempts=None,
            trace_sha256=None,
        )
    else:
        isolation = dict(
            kind="disposable_windows_guest",
            network_disabled=event["network_disabled"],
            network_attempts=event["network_attempts"],
            trace_sha256=event["trace_sha256"],
        )
        v.isolation(isolation, plan.mode, args.trace)
    observed_boot = v.token(facts["boot_id"], v.NONCE)
    if observed_boot != before_state.boot or automatic:
        return 3, not_evaluated(
            "reboot_outside_v1",
            reboot_requested=restart,
            reboot_observed=observed_boot != before_state.boot,
            post_reboot_checks_pending=True,
        )
    root = local_directory(args.root)
    v.require(checkpoint["root_id"] == root_id(root), "run_binding")
    after = snapshot(root, layout, plan, facts, 3)
    after["launch"] = event["launch"]
    v.snapshot(after, 3)
    normalized = {
        "completed": "completed",
        "onboarding_cancelled": "cancelled",
        "preflight_refused": "media_refused",
        "reboot_requested": "reboot_required",
    }
    process = dict(
        order=2,
        started=launched,
        image_sha256=image,
        exit_code=code,
        media_sha256=media,
        result=normalized[stage],
        auto_reboot=False,
        media_gate="rejected_before_execution"
        if stage == "preflight_refused"
        else "matched_before_execution",
    )
    return 0, dict(
        schema_version=1,
        mode=plan.mode,
        run_id=plan.run,
        scenario=plan.scenario,
        plan_sha256=binding["plan_sha256"],
        before=checkpoint["before"],
        process=process,
        after=after,
        isolation=isolation,
    )


def main() -> int:
    parser = v.Parser(prog="collect.py", description=__doc__, allow_abbrev=False)
    parser.add_argument("phase", choices=("begin", "finish"))
    for key in (
        "plan",
        "candidate",
        "layout",
        "root",
        "facts",
        "before",
        "event",
        "trace",
        "media",
    ):
        parser.add_argument(f"--{key}", type=Path)
    for key in (
        "plan-sha256",
        "candidate-sha256",
        "case-id",
        "run-id",
        "layout-sha256",
        "facts-sha256",
        "before-sha256",
        "event-sha256",
    ):
        parser.add_argument(f"--{key}")
    parser.add_argument("--scenario", choices=v.SCENARIOS)
    parser.add_argument("--guest-confirmed", action="store_true")
    try:
        code, report = collect(parser.parse_args())
    except v.Refusal as exc:
        sys.stderr.buffer.write(f"Collection refused: {exc}.\n".encode("ascii"))
        return 2
    except (OSError, ValueError):
        sys.stderr.buffer.write(b"Collection refused: input_unavailable.\n")
        return 2
    sys.stdout.buffer.write(encoded(report))
    return code


if __name__ == "__main__":
    raise SystemExit(main())
