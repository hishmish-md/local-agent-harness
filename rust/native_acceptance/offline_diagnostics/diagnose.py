"""Read-only support report for an offline Build 23 QAT stage."""

import argparse
import ctypes
from dataclasses import dataclass
from hashlib import sha256
import json
from pathlib import Path
import re
import stat
import sys
from typing import Literal, NoReturn


BUNDLED = (
    "runtime/crew_qat_adapter.dll",
    "runtime/llama.dll",
    "runtime/ggml.dll",
    "runtime/ggml-base.dll",
    "runtime/ggml-cpu-x64.dll",
)
DESCRIPTOR = "MODEL-PIN.json"
OTHER = (
    "crew-native.exe",
    "START-HERE.txt",
    DESCRIPTOR,
    "runtime/RELEASE.txt",
    "runtime/LICENSE-llama.cpp.txt",
    "runtime/THIRD_PARTY_LICENSES.txt",
)
HOST_DLLS = ("msvcp140.dll", "vcruntime140.dll", "vcomp140.dll")
MAX_METADATA = 16 * 1024
MAX_PAYLOAD = 1024**3
MAX_MODEL = 16 * 1024**3
HEX = re.compile(r"[a-f0-9]{64}")
LINE = re.compile(rb"([a-f0-9]{64})  ([A-Za-z0-9_.-]+(?:/[A-Za-z0-9_.-]+)?)\n")
AMD64 = 0x8664
HostState = Literal["windows_x64_detected", "unsupported", "unknown"]
RuntimeState = Literal["files_present", "missing", "unknown", "not_checked"]
FileState = Literal["matched", "mismatch", "missing", "unreadable"]
FIX = {
    "host_unsupported": "Use an operator-approved Windows x64 host. Do not bypass the platform requirement.",
    "host_unknown": "Ask support to confirm the native Windows architecture.",
    "host_runtime_missing": "Ask for a host with the approved Visual C++ runtime, including VCOMP140.",
    "host_runtime_unknown": "Check from native x64 Python or ask support to inspect the host runtime.",
    "inventory_checksum_mismatch": "Stop. Obtain the approved stage and independent inventory digest. Do not re-pin suspect bytes.",
    "inventory_unavailable": "Ask for a readable local copy of the approved stage and its independently recorded inventory digest.",
    "inventory_invalid": "Obtain an approved Build 23 stage. Do not edit the manifest to make it pass.",
    "bundled_runtime_missing": "Ask for the complete approved stage. Do not mix DLLs from other builds.",
    "bundled_runtime_checksum_mismatch": "Stop using this stage. Ask for the approved runtime bytes, not an alternative prebuild.",
    "bundled_runtime_unreadable": "Ask for a readable local stage. Do not relax permissions or use linked inputs.",
    "payload_missing": "Ask for a complete stage, including the app, notices and model descriptor.",
    "payload_checksum_mismatch": "Stop using this stage. Ask the operator to restore the approved bytes.",
    "payload_unreadable": "Ask for a readable local stage without changing security settings.",
    "external_model_pin_invalid": "Ask for the approved model descriptor bound to the independently pinned inventory.",
    "external_model_pin_unavailable": "Resolve package verification before trusting the model.",
    "external_model_not_provided": "If testing inference, rerun with --model set to the approved local file. Weights are not bundled.",
    "external_model_missing": "Ask for the separately approved local model. Do not substitute another model.",
    "external_model_checksum_mismatch": "Do not use this model. Ask the operator to confirm the approved size and restore the pinned bytes.",
    "external_model_unreadable": "Ask for a readable local model without changing security settings or using a linked input.",
}


class Refused(ValueError):
    """Use a fixed diagnostic instead of echoing invalid arguments."""


class Parser(argparse.ArgumentParser):
    def error(self, message: str) -> NoReturn:
        raise Refused


@dataclass(frozen=True)
class Host:
    platform: HostState
    runtime: RuntimeState


@dataclass(frozen=True)
class Probe:
    state: FileState
    data: bytes | None = None


def meta(path: Path, directory: bool = False) -> int:
    info = path.lstat()
    predicate = stat.S_ISDIR if directory else stat.S_ISREG
    if (
        not predicate(info.st_mode)
        or getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT
    ):
        raise OSError
    return info.st_size


def local(path: Path) -> Path:
    path = path.absolute()
    if ".." in path.parts:
        raise OSError
    if sys.platform == "win32":
        if not re.fullmatch(r"[A-Za-z]:", path.drive) or any(
            ":" in part for part in path.parts[1:]
        ):
            raise OSError
        if ctypes.windll.kernel32.GetDriveTypeW(ctypes.c_wchar_p(path.anchor)) != 3:
            raise OSError
    for parent in reversed(path.parents):
        meta(parent, directory=True)
    return path


def classify_host(system: str, native: int | None, system_dir: Path | None) -> Host:
    if system != "win32":
        return Host("unsupported", "not_checked")
    if not native:
        return Host("unknown", "not_checked")
    if native != AMD64:
        return Host("unsupported", "not_checked")
    if system_dir is None:
        return Host("windows_x64_detected", "unknown")
    states = []
    for name in HOST_DLLS:
        try:
            meta(system_dir / name)
            states.append("present")
        except FileNotFoundError:
            states.append("missing")
        except OSError:
            states.append("unknown")
    if "missing" in states:
        return Host("windows_x64_detected", "missing")
    if "unknown" in states:
        return Host("windows_x64_detected", "unknown")
    return Host("windows_x64_detected", "files_present")


def probe_host() -> Host:
    if sys.platform != "win32":
        return classify_host(sys.platform, None, None)
    native, process = ctypes.c_ushort(), ctypes.c_ushort()
    try:
        api = ctypes.WinDLL("kernel32", use_last_error=True)
        current = api.GetCurrentProcess
        current.restype = ctypes.c_void_p
        machine = api.IsWow64Process2
        machine.argtypes = [
            ctypes.c_void_p,
            ctypes.POINTER(ctypes.c_ushort),
            ctypes.POINTER(ctypes.c_ushort),
        ]
        if not machine(current(), ctypes.byref(process), ctypes.byref(native)):
            return classify_host("win32", None, None)
    except (AttributeError, OSError):
        return classify_host("win32", None, None)
    directory = None
    if native.value == AMD64 and process.value == 0:
        buf = ctypes.create_unicode_buffer(32768)
        length = api.GetSystemDirectoryW(buf, len(buf))
        if 0 < length < len(buf):
            directory = Path(buf.value)
    return classify_host("win32", native.value, directory)


def verified(
    path: Path,
    expected: str,
    bound: int,
    *,
    collect: bool = False,
    size: int | None = None,
) -> Probe:
    try:
        target = local(path)
        count = meta(target)
        if size is not None and count != size:
            return Probe("mismatch")
        if count > bound:
            return Probe("unreadable")
        with target.open("rb") as stream:
            digest = sha256()
            data = bytearray()
            pending = count
            while pending:
                block = stream.read(min(pending, 1024 * 1024))
                if not block:
                    return Probe("unreadable")
                digest.update(block)
                if collect:
                    data.extend(block)
                pending -= len(block)
            if stream.read(1):
                return Probe("unreadable")
        if digest.hexdigest() != expected:
            return Probe("mismatch")
        return Probe("matched", bytes(data) if collect else None)
    except FileNotFoundError:
        return Probe("missing")
    except (OSError, ValueError):
        return Probe("unreadable")


def manifest(raw: bytes) -> dict[str, str] | None:
    required = set(BUNDLED + OTHER)
    entries: dict[str, str] = {}
    end = 0
    for match in LINE.finditer(raw):
        name = match[2].decode("ascii")
        if match.start() != end or name not in required or name in entries:
            return None
        entries[name] = match[1].decode("ascii")
        end = match.end()
    return entries if end == len(raw) and entries.keys() == required else None


def unique(pairs: list[tuple[str, object]]) -> dict[str, object]:
    result: dict[str, object] = {}
    for key, value in pairs:
        if key in result:
            raise ValueError
        result[key] = value
    return result


def model_pin(raw: bytes) -> tuple[int, str] | None:
    try:
        row: object = json.loads(raw.decode("utf-8"), object_pairs_hook=unique)
    except (ValueError, RecursionError):
        return None
    if not isinstance(row, dict) or row.get("contains_weights") is not False:
        return None
    size, digest = row.get("bytes"), row.get("sha256")
    if (
        type(size) is int
        and 0 < size <= MAX_MODEL
        and isinstance(digest, str)
        and HEX.fullmatch(digest)
    ):
        return size, digest
    return None


def issue(group: str, state: FileState) -> str:
    suffix = "checksum_mismatch" if state == "mismatch" else state
    return f"{group}_{suffix}"


def verify_model(path: Path, pin: tuple[int, str]) -> FileState:
    if path.suffix.casefold() != ".gguf":
        return "unreadable"
    return verified(path, pin[1], MAX_MODEL, size=pin[0]).state


def inspect(
    stage: Path, sums_hash: str, model: Path | None, host: Host
) -> dict[str, object]:
    checks: dict[str, str] = dict(
        host=host.platform,
        host_runtime=host.runtime,
        inventory="not_checked",
        bundled_runtime="not_checked",
        other_payload="not_checked",
        external_model="not_checked",
    )
    findings: list[str] = []
    if host.platform in ("unsupported", "unknown"):
        findings.append(f"host_{host.platform}")
    if host.runtime in ("missing", "unknown"):
        findings.append(f"host_runtime_{host.runtime}")
    sums = verified(stage / "SHA256SUMS", sums_hash, MAX_METADATA, collect=True)
    checks["inventory"] = sums.state
    records = manifest(sums.data) if sums.data is not None else None
    if sums.state != "matched":
        findings.append(
            "inventory_checksum_mismatch"
            if sums.state == "mismatch"
            else "inventory_unavailable"
        )
    elif records is None:
        checks["inventory"] = "invalid"
        findings.append("inventory_invalid")
    else:
        descriptor = None
        for label, group, names in (
            ("bundled_runtime", "bundled_runtime", BUNDLED),
            ("other_payload", "payload", OTHER),
        ):
            group_issues = set[str]()
            for name in names:
                capture = name == DESCRIPTOR
                item = verified(
                    stage / name,
                    records[name],
                    MAX_METADATA if capture else MAX_PAYLOAD,
                    collect=capture,
                )
                if capture:
                    descriptor = item.data
                if item.state != "matched":
                    group_issues.add(issue(group, item.state))
            checks[label] = "problems" if group_issues else "matched"
            findings.extend(sorted(group_issues))
        if model is None:
            checks["external_model"] = "not_provided"
            findings.append("external_model_not_provided")
        elif descriptor is None:
            checks["external_model"] = "pin_unavailable"
            findings.append("external_model_pin_unavailable")
        elif (pin := model_pin(descriptor)) is None:
            checks["external_model"] = "pin_invalid"
            findings.append("external_model_pin_invalid")
        else:
            status = verify_model(model, pin)
            checks["external_model"] = status
            if status != "matched":
                findings.append(issue("external_model", status))
    return dict(
        schema_version=1,
        status="action_required" if findings else "checks_passed",
        checks=checks,
        findings=findings,
        next_steps=[FIX[code] for code in findings],
    )


def main() -> int:
    parser = Parser(prog="diagnose.py", description=__doc__, allow_abbrev=False)
    parser.add_argument("--package", type=Path, required=True)
    parser.add_argument("--inventory-sha256", required=True)
    parser.add_argument("--model", type=Path)
    try:
        args = parser.parse_args()
        if not HEX.fullmatch(args.inventory_sha256):
            raise Refused
    except Refused:
        sys.stderr.buffer.write(b"Diagnostics refused: invalid arguments.\n")
        return 2
    report = inspect(args.package, args.inventory_sha256, args.model, probe_host())
    sys.stdout.buffer.write((json.dumps(report, indent=2) + "\n").encode("utf-8"))
    return 0 if report["status"] == "checks_passed" else 1


if __name__ == "__main__":
    raise SystemExit(main())
