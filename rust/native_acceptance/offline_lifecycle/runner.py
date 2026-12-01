"""Verify portable ZIP lifecycle in a new, disposable Windows directory."""

from __future__ import annotations

import argparse
from dataclasses import dataclass
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import stat
import sys
import tempfile
from zipfile import BadZipFile, ZIP_STORED, ZipFile

INVENTORY = "SHA256SUMS"
EXE = "crew-native.exe"
LIMIT = 1024**3
LIST_LIMIT = 256 * 1024
MAX_FILES = 512
HEX = re.compile(r"[0-9a-f]{64}\Z")
COMPONENT = re.compile(r"[A-Za-z0-9_-][A-Za-z0-9_.-]{0,79}\Z")
DEVICE = re.compile(r"(?:con|prn|aux|nul|com[0-9]|lpt[0-9])\Z", re.I)


class Refused(ValueError):
    """Fixed, non-payload diagnostic code."""


@dataclass(frozen=True)
class Pin:
    archive: str
    inventory: str


def digest(path: Path) -> str:
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def safe_name(name: str) -> bool:
    return len(name) <= 180 and all(
        COMPONENT.fullmatch(p)
        and not p.endswith(".")
        and not DEVICE.fullmatch(p.split(".")[0])
        for p in name.split("/")
    )


def inventory(raw: bytes) -> dict[str, str]:
    if len(raw) > LIST_LIMIT or not raw.endswith(b"\n"):
        raise Refused("inventory_format")
    result: dict[str, str] = {}
    for line in raw.decode("ascii").split("\n")[:-1]:
        value, sep, name = line.partition("  ")
        if not sep or not HEX.fullmatch(value):
            raise Refused("inventory_format")
        if (
            name.casefold() == INVENTORY.casefold()
            or not safe_name(name)
            or name in result
        ):
            raise Refused("unsafe_name")
        result[name] = value
    if EXE not in result or len(result) >= MAX_FILES:
        raise Refused("inventory_members")
    return result


def check_paths(names: list[str]) -> None:
    aliases: dict[str, tuple[str, bool]] = {}
    for name in names:
        if not safe_name(name):
            raise Refused("unsafe_name")
        parts = name.split("/")
        for i in range(1, len(parts) + 1):
            path = "/".join(parts[:i])
            file = i == len(parts)
            prev = aliases.setdefault(path.casefold(), (path, False))
            if prev[0] != path or prev[1]:
                raise Refused("unsafe_name")
            if file:
                # A file may not replace an already-declared parent directory.
                if any(key.startswith(path.casefold() + "/") for key in aliases):
                    raise Refused("unsafe_name")
                aliases[path.casefold()] = (path, True)


def is_link(info: os.stat_result) -> bool:
    return stat.S_ISLNK(info.st_mode) or bool(
        getattr(info, "st_file_attributes", 0) & 0x400
    )


def require_regular(path: Path) -> os.stat_result:
    info = path.lstat()
    if is_link(info) or not stat.S_ISREG(info.st_mode):
        raise Refused("unsafe_local_file")
    return info


def extract_verified(archive: Path, pin: Pin, target: Path) -> None:
    if os.path.lexists(target):
        raise Refused("destination_exists")
    if require_regular(archive).st_size > LIMIT:
        raise Refused("archive_limit")
    # One open handle binds archive hashing and ZIP readback to the same file.
    with archive.open("rb") as source:
        if hashlib.file_digest(source, "sha256").hexdigest() != pin.archive:
            raise Refused("archive_digest")
        source.seek(0)
        with (
            ZipFile(source) as z,
            tempfile.TemporaryDirectory(prefix=".verify-", dir=target.parent) as temp,
        ):
            infos = z.infolist()
            if (
                not 1 < len(infos) <= MAX_FILES
                or sum(m.file_size for m in infos) > LIMIT
            ):
                raise Refused("archive_limit")
            check_paths([m.orig_filename for m in infos])
            members = {}
            for member in infos:
                mode = stat.S_IFMT(member.external_attr >> 16)
                if (
                    member.is_dir()
                    or member.flag_bits & 1
                    or member.external_attr & 0x410
                    or mode not in (0, stat.S_IFREG)
                ):
                    raise Refused("unsafe_member")
                members[member.filename] = member
            index = members.pop(INVENTORY, None)
            if index is None or index.file_size > LIST_LIMIT:
                raise Refused("inventory_members")
            raw = z.read(index)
            if hashlib.sha256(raw).hexdigest() != pin.inventory:
                raise Refused("inventory_digest")
            expected = inventory(raw)
            if expected.keys() != members.keys():
                raise Refused("inventory_members")
            payload = Path(temp) / "payload"
            payload.mkdir()
            for name, value in expected.items():
                destination = payload.joinpath(*name.split("/"))
                destination.parent.mkdir(exist_ok=True, parents=True)
                hashed = hashlib.sha256()
                seen = 0
                with (
                    z.open(members[name]) as contents,
                    destination.open("xb") as output,
                ):
                    while chunk := contents.read(1 << 20):
                        seen += len(chunk)
                        if seen > members[name].file_size:
                            raise Refused("archive_limit")
                        hashed.update(chunk)
                        output.write(chunk)
                if seen != members[name].file_size or hashed.hexdigest() != value:
                    raise Refused("payload_digest")
            (payload / INVENTORY).write_bytes(raw)
            if os.path.lexists(target):
                raise Refused("destination_exists")
            payload.rename(target)


def local_path(path: Path) -> Path:
    path = Path(os.path.abspath(path))
    # No junctions, symlinks or network/device roots on archive or mutation paths.
    if os.name == "nt":
        import ctypes

        if (
            not re.fullmatch(r"[A-Za-z]:", path.drive)
            or ctypes.windll.kernel32.GetDriveTypeW(path.anchor) != 3
        ):
            raise Refused("unsafe_workspace")
    for parent in reversed(path.parents):
        info = parent.lstat()
        if not stat.S_ISDIR(info.st_mode) or is_link(info):
            raise Refused("unsafe_workspace")
    return path


def create_workspace(path: Path) -> Path:
    if os.path.lexists(path):
        raise Refused("destination_exists")
    path = local_path(path)
    try:
        path.mkdir()
    except FileExistsError:
        raise Refused("destination_exists") from None
    return path


def corrupt(archive: Path, destination: Path, pin: Pin) -> Pin:
    # Preserve the inner inventory and all sizes, including the EXE. Re-pin
    # this *test-only* ZIP so the negative must reach the payload-hash gate.
    with (
        ZipFile(archive) as original,
        ZipFile(destination, "x", compression=ZIP_STORED) as corrupt_zip,
    ):
        for member in original.infolist():
            with (
                original.open(member) as src,
                corrupt_zip.open(member.filename, "w") as dst,
            ):
                if member.filename == EXE:
                    first = src.read(1)
                    if not first:
                        raise Refused("empty_executable")
                    dst.write(bytes([first[0] ^ 1]))
                shutil.copyfileobj(src, dst, 1 << 20)
    return Pin(digest(destination), pin.inventory)


def tree(path: Path) -> dict[str, str]:
    result = {}
    for item in path.rglob("*"):
        info = item.lstat()
        if is_link(info) or not (
            stat.S_ISREG(info.st_mode) or stat.S_ISDIR(info.st_mode)
        ):
            raise Refused("unexpected_workspace_entry")
        if stat.S_ISREG(info.st_mode):
            result[item.relative_to(path).as_posix()] = digest(item)
    return result


def expect_tree(path: Path, expected: dict[str, str]) -> None:
    if tree(path) != expected:
        raise Refused("tree_changed")


def exchange(active: Path, retained: Path, incoming: Path) -> None:
    if os.path.lexists(retained) or not active.is_dir() or not incoming.is_dir():
        raise Refused("invalid_swap_state")
    active.rename(retained)
    try:
        incoming.rename(active)
    except OSError:
        retained.rename(active)
        raise


def pin_read(path: Path) -> dict[str, Pin]:
    if require_regular(path).st_size > 4096:
        raise Refused("invalid_pins")

    def unique(pairs: list[tuple[str, object]]) -> dict[str, object]:
        values = dict(pairs)
        if len(values) != len(pairs):
            raise Refused("invalid_pins")
        return values

    value = json.loads(path.read_bytes(), object_pairs_hook=unique)
    if not isinstance(value, dict) or set(value) != {"prior", "candidate"}:
        raise Refused("invalid_pins")
    result: dict[str, Pin] = {}
    for role, row in value.items():
        if not isinstance(row, dict) or set(row) != {"archive", "inventory"}:
            raise Refused("invalid_pins")
        archive, manifest = row["archive"], row["inventory"]
        if not (
            isinstance(archive, str)
            and HEX.fullmatch(archive)
            and isinstance(manifest, str)
            and HEX.fullmatch(manifest)
        ):
            raise Refused("invalid_pins")
        result[role] = Pin(archive, manifest)
    if any(
        getattr(result["prior"], field) == getattr(result["candidate"], field)
        for field in ("archive", "inventory")
    ):
        raise Refused("identical_versions")
    return result


def journey(
    workspace: Path, prior: Path, update: Path, pins: Path
) -> dict[str, object]:
    from windows_qa import launch

    prior, update, pins = map(local_path, (prior, update, pins))
    expected = pin_read(pins)
    root = create_workspace(workspace)
    # Fixed paths inside a directory owned exclusively by this acceptance run.
    active, next_, former, replaced = (
        root / name for name in ("active", "stage", "prior", "replaced")
    )
    operator_data = root / "synthetic-user"
    operator_data.mkdir()
    marker = operator_data / "unrelated.txt"
    marker.write_bytes(b"Leave this synthetic file untouched.\n")
    marker_digest = digest(marker)
    events: list[str] = []
    extract_verified(prior, expected["prior"], active)
    baseline_tree = tree(active)
    events.append("fresh_extraction")
    launch(active / EXE, operator_data, first=True)
    prefs = tree(operator_data)
    if prefs.get("unrelated.txt") != marker_digest or not any(
        name.endswith("/workbench_prefs.json") for name in prefs
    ):
        raise Refused("settings_not_seeded")
    expect_tree(active, baseline_tree)
    events.append("first_launch_and_settings_save")

    extract_verified(update, expected["candidate"], next_)
    update_tree = tree(next_)
    if baseline_tree[EXE] == update_tree[EXE]:
        raise Refused("identical_executables")
    exchange(active, former, next_)
    expect_tree(active, update_tree)
    launch(active / EXE, operator_data)
    expect_tree(active, update_tree)
    expect_tree(operator_data, prefs)
    events.append("verified_replacement_and_relaunch")

    bad = root / "corrupt-control.zip"
    bad_pin = corrupt(update, bad, expected["candidate"])
    try:
        extract_verified(bad, bad_pin, next_)
    except Refused as error:
        if str(error) != "payload_digest" or os.path.lexists(next_):
            raise
    else:
        raise Refused("corrupt_update_accepted")
    finally:
        bad.unlink(missing_ok=True)
    expect_tree(active, update_tree)
    expect_tree(former, baseline_tree)
    expect_tree(operator_data, prefs)
    launch(active / EXE, operator_data)
    expect_tree(active, update_tree)
    expect_tree(operator_data, prefs)
    events.append("corrupted_payload_rejected_before_swap")

    expect_tree(former, baseline_tree)
    exchange(active, replaced, former)
    launch(active / EXE, operator_data)
    expect_tree(active, baseline_tree)
    expect_tree(replaced, update_tree)
    expect_tree(operator_data, prefs)
    events.append("rollback_and_relaunch")
    for package in (active, replaced):
        shutil.rmtree(package)
    if list(root.iterdir()) != [operator_data]:
        raise Refused("package_remains")
    expect_tree(root, {f"synthetic-user/{k}": v for k, v in prefs.items()})
    events.append("removal_preserved_settings_and_unrelated_file")
    return {
        "events": events,
        "prior_archive_sha256": expected["prior"].archive,
        "prior_inventory_sha256": expected["prior"].inventory,
        "candidate_archive_sha256": expected["candidate"].archive,
        "candidate_inventory_sha256": expected["candidate"].inventory,
        "prior_exe_sha256": baseline_tree[EXE],
        "candidate_exe_sha256": update_tree[EXE],
        "corrupt_refusal": "payload_digest",
        "input_origin": "programmatic_win32",
        "guest_network_isolation_verified_by_runner": False,
        "model_run": False,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    for field in ("workspace", "prior", "candidate", "pins"):
        parser.add_argument(f"--{field}", required=True, type=Path)
    parser.add_argument("--desktop", help=argparse.SUPPRESS)
    args = parser.parse_args()
    try:
        if os.name != "nt":
            raise Refused("windows_required")
        if os.path.lexists(args.workspace):
            raise Refused("destination_exists")
        # A worker verifies the private desktop name before launching a pinned EXE.
        from windows_qa import isolated, verify_desktop

        if args.desktop is None:
            return isolated()
        verify_desktop(args.desktop)
        print(
            json.dumps(journey(args.workspace, args.prior, args.candidate, args.pins)),
            flush=True,
        )
        return 0
    except Refused as error:
        print(f"Lifecycle refused: {error}.", file=sys.stderr)
        return 2
    except RuntimeError as error:
        print(f"Lifecycle execution failed: {error}.", file=sys.stderr)
        return 1
    except (BadZipFile, OSError, ValueError):
        print("Lifecycle refused: local_io_or_format.", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
