"""Reconcile a disposable Build 23 QAT staging directory without launching it."""

import argparse
import ast
from dataclasses import asdict, dataclass
from hashlib import file_digest, sha256
import json
import os
from pathlib import Path
import re
import stat
import subprocess
import sys
import tomllib
from typing import NoReturn, TypeGuard


class Refused(ValueError):
    """Fixed diagnostic, never raw input."""


class Arguments(argparse.ArgumentParser):
    def error(self, message: str) -> NoReturn:
        raise Refused("arguments")


HEX64 = r"[0-9a-f]{64}"
HEX40 = r"[0-9a-f]{40}"
TOKEN = r"[A-Za-z0-9][A-Za-z0-9_.+-]{0,127}"
SUM = re.compile(rb"([0-9a-f]{64})  ([A-Za-z0-9_.-]+(?:/[A-Za-z0-9_.-]+)?)\n")
DLLS = frozenset({"llama.dll", "ggml.dll", "ggml-base.dll", "ggml-cpu-x64.dll"})
LICENSE = "runtime/LICENSE-llama.cpp.txt"
NOTICES = "runtime/THIRD_PARTY_LICENSES.txt"
MODEL = "MODEL-PIN.json"
KINDS = {
    "crew-native.exe": "application",
    "runtime/crew_qat_adapter.dll": "adapter",
    LICENSE: "license_notice",
    NOTICES: "third_party_notices",
    "runtime/RELEASE.txt": "runtime_release_note",
    "START-HERE.txt": "operator_guide",
    MODEL: "external_model_descriptor",
    **{f"runtime/{name}": "runtime_dll" for name in DLLS},
}
MODEL_KEYS = {"repository", "snapshot", "file", "bytes", "sha256"}
MODEL_REPO = "unsloth/gemma-4-E4B-it-qat-GGUF"
MODEL_REV = "8c5a9e4fd5482e2be20fe0bf013b4c262a8f4265"
LLAMA_NOTICE_SHA = "94f29bbed6a22c35b992c5c6ebf0e7c92f13b836b90f36f461c9cf2f0f1d010d"
LLAMA_ARCHIVE_SHA = "3815cb8853e9731009da5414c0168b2262d8240604a345912a44ac56f4443b6d"
LLAMA_REV = "41ac6318ba0dac214b10a3bcabe09567149d49ff"
LLAMA_TAG = "b12823-mix-034de92"
CRATES_IO = "registry+https://github.com/rust-lang/crates.io-index"
LOCK = "rust/app/Cargo.lock"
STAGER = "rust/stage_qat.py"
ADAPTER = "rust/app/native/qat_adapter.cpp"
MAX_METADATA = 1024 * 1024
HOST = ("Windows x64", "Microsoft Visual C++ x64 runtime including VCOMP140")
GAPS = (
    "Confirm distribution authorization for the app, adapter and authored docs.",
    "Bind the app and adapter hashes to source and toolchain build receipts.",
    "Identify the exact DLL build and verify complete third-party notice coverage.",
    "Determine linked Cargo dependencies and verify their license notices and host prerequisites.",
    "If shipping the external weights, review exact snapshot terms and required materials separately.",
)


@dataclass(frozen=True)
class Staging:
    runtime: dict[str, str]
    revision: str
    tag: str
    model: dict[str, object]


@dataclass(frozen=True)
class Component:
    path: str
    kind: str
    bytes: int
    sha256: str
    version: str | None
    provenance: dict[str, object]
    license: dict[str, object]


@dataclass(frozen=True)
class Report:
    schema_version: int
    source_revision: str
    inventory_sha256: str
    staging_source_sha256: str
    payload: list[Component]
    external_model: dict[str, object]
    cargo_lock: dict[str, object]
    host_prerequisites: dict[str, object]
    redistribution_clearance: str
    open_review_items: tuple[str, ...]


def matches(pattern: str, value: object) -> TypeGuard[str]:
    return isinstance(value, str) and re.fullmatch(pattern, value) is not None


def source_token(pattern: str, value: object) -> str:
    if isinstance(value, str) and re.fullmatch(pattern, value) is not None:
        return value
    raise Refused("source_format")


def model_valid(value: object) -> TypeGuard[dict[str, object]]:
    if not isinstance(value, dict) or value.keys() != MODEL_KEYS | {
        "contains_weights",
        "verification_source",
    }:
        return False
    name = value["file"]
    return (
        matches(r"[A-Za-z0-9_-]+/[A-Za-z0-9_.-]+", value["repository"])
        and matches(TOKEN, name)
        and name.endswith(".gguf")
        and matches(HEX40, value["snapshot"])
        and matches(HEX64, value["sha256"])
        and type(value["bytes"]) is int
        and value["bytes"] > 0
        and value["contains_weights"] is False
        and isinstance(value["verification_source"], str)
    )


def blob(rev: str, name: str) -> bytes:
    env = dict(
        os.environ,
        GIT_NO_REPLACE_OBJECTS="1",
        GIT_NO_LAZY_FETCH="1",
        GIT_TERMINAL_PROMPT="0",
    )
    try:
        data = subprocess.run(
            ["git", "cat-file", "blob", f"{rev}:{name}"],
            env=env,
            capture_output=True,
            check=True,
            timeout=15,
        ).stdout
    except (OSError, subprocess.SubprocessError) as exc:
        raise Refused("source_unavailable") from exc
    if not data or len(data) > MAX_METADATA:
        raise Refused("source_format")
    return data


def stage_constants(raw: bytes) -> Staging:
    names = {"RUNTIME", "SOURCE_COMMIT", "RELEASE", "MODEL"}
    found: dict[str, object] = {}
    for node in ast.parse(raw).body:
        if (
            isinstance(node, ast.Assign)
            and len(node.targets) == 1
            and isinstance(node.targets[0], ast.Name)
        ):
            name = node.targets[0].id
            if name in names:
                if name in found:
                    raise Refused("source_format")
                found[name] = ast.literal_eval(node.value)
    if found.keys() != names:
        raise Refused("source_format")
    runtime, rev, tag, model = (
        found[k] for k in ("RUNTIME", "SOURCE_COMMIT", "RELEASE", "MODEL")
    )
    if (
        not isinstance(runtime, dict)
        or runtime.keys() != DLLS
        or not all(matches(HEX64, item) for item in runtime.values())
        or not model_valid(model)
    ):
        raise Refused("source_format")
    return Staging(runtime, source_token(HEX40, rev), source_token(TOKEN, tag), model)


def locked_packages(raw: bytes) -> tuple[str, list[dict[str, object]]]:
    lock = tomllib.loads(raw.decode("utf-8"))
    rows = lock.get("package")
    if (
        type(lock.get("version")) is not int
        or lock["version"] != 4
        or not isinstance(rows, list)
    ):
        raise Refused("source_format")
    packages: list[dict[str, object]] = []
    seen: set[tuple[str, str, bool]] = set()
    app: list[str] = []
    for row in rows:
        if not isinstance(row, dict):
            raise Refused("source_format")
        name = source_token(TOKEN, row.get("name"))
        version = source_token(TOKEN, row.get("version"))
        src, digest = row.get("source"), row.get("checksum")
        if (src, digest) != (None, None) and (
            src != CRATES_IO or not matches(HEX64, digest)
        ):
            raise Refused("source_format")
        key = (name, version, src is None)
        if key in seen:
            raise Refused("source_format")
        seen.add(key)
        if name == "crew-native" and src is None:
            app.append(version)
        packages.append(
            dict(
                name=name,
                version=version,
                source=src,
                checksum=digest,
                license="unknown",
                binary_linkage="unknown",
            )
        )
    if len(app) != 1:
        raise Refused("source_format")
    return app[0], packages


def check_type(path: Path, *, directory: bool = False) -> os.stat_result:
    info = path.lstat()
    if getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT:
        raise Refused("unsafe_path")
    predicate = stat.S_ISDIR if directory else stat.S_ISREG
    if not predicate(info.st_mode) or (not directory and info.st_nlink != 1):
        raise Refused("unsafe_path")
    return info


def metadata(path: Path) -> bytes:
    if check_type(path).st_size > MAX_METADATA:
        raise Refused("metadata_size")
    with path.open("rb") as stream:
        data = stream.read(MAX_METADATA + 1)
    if len(data) > MAX_METADATA:
        raise Refused("metadata_size")
    return data


def sums(raw: bytes) -> dict[str, str]:
    listed: dict[str, str] = {}
    end = 0
    for match in SUM.finditer(raw):
        name = match[2].decode("ascii")
        if match.start() != end or name in listed:
            raise Refused("inventory_format")
        if name not in KINDS:
            raise Refused("unexpected_payload")
        listed[name] = match[1].decode("ascii")
        end = match.end()
    if end != len(raw) or not listed:
        raise Refused("inventory_format")
    if listed.keys() != KINDS.keys():
        raise Refused("missing_payload")
    return listed


def payload_files(root: Path) -> set[str]:
    paths: set[str] = set()
    for item in root.iterdir():
        if item.name == "runtime":
            check_type(item, directory=True)
            for member in item.iterdir():
                name = f"runtime/{member.name}"
                if name not in KINDS:
                    raise Refused("unexpected_payload")
                check_type(member)
                paths.add(name)
        elif item.name != "SHA256SUMS":
            if item.name not in KINDS:
                raise Refused("unexpected_payload")
            check_type(item)
            paths.add(item.name)
    return paths


def unique_json(pairs: list[tuple[str, object]]) -> dict[str, object]:
    result: dict[str, object] = {}
    for key, value in pairs:
        if key in result:
            raise Refused("model_pin")
        result[key] = value
    return result


def read_model(
    root: Path, declared: dict[str, object]
) -> tuple[dict[str, object], str]:
    raw = metadata(root / MODEL)
    try:
        model = json.loads(raw, object_pairs_hook=unique_json)
    except (ValueError, RecursionError) as exc:
        raise Refused("model_pin") from exc
    if not model_valid(model) or model != declared:
        raise Refused("model_pin")
    result = {key: model[key] for key in MODEL_KEYS}
    terms: dict[str, object] = {"status": "unknown"}
    if model["repository"] == MODEL_REPO and model["snapshot"] == MODEL_REV:
        terms = {
            "status": "publisher_card_declaration_not_clearance",
            "declared": "Apache-2.0",
            "evidence": f"https://huggingface.co/{MODEL_REPO}/tree/{MODEL_REV}",
        }
    result.update(
        shipped=False,
        verification="declared_pin_only_no_weights_inspected",
        license=terms,
        declared_terms=terms.get("declared", "unknown"),
    )
    return result, sha256(raw).hexdigest()


def inspect(candidate: Path, rev: str, pin: str) -> Report:
    if not matches(HEX40, rev) or not matches(HEX64, pin):
        raise Refused("bad_pin")
    root = candidate.absolute()
    if ".." in root.parts or (
        os.name == "nt" and not matches(r"[A-Za-z]:", root.drive)
    ):
        raise Refused("unsafe_path")
    for item in (*reversed(root.parents), root):
        check_type(item, directory=True)
    try:
        raw = metadata(root / "SHA256SUMS")
    except FileNotFoundError as exc:
        raise Refused("missing_payload") from exc
    if sha256(raw).hexdigest() != pin:
        raise Refused("inventory_digest")
    listing = sums(raw)
    if payload_files(root) != listing.keys():
        raise Refused("missing_payload")
    source, lock, adapter = (blob(rev, path) for path in (STAGER, LOCK, ADAPTER))
    try:
        staged, (app_version, packages) = stage_constants(source), locked_packages(lock)
    except (ValueError, SyntaxError, RecursionError) as exc:
        raise Refused("source_format") from exc
    external, model_digest = read_model(root, staged.model)
    payload = []
    for name, expected in sorted(listing.items()):
        path = root / name
        size = check_type(path).st_size
        if not 0 < size <= 1024**3:
            raise Refused("payload_size")
        with path.open("rb") as stream:
            digest = file_digest(stream, "sha256").hexdigest()
        if digest != expected or (name == MODEL and digest != model_digest):
            raise Refused("payload_digest")
        kind = KINDS[name]
        version: str | None = None
        provenance: dict[str, object] = {"status": "unknown"}
        terms: dict[str, object] = {"status": "unknown"}
        if kind == "runtime_dll":
            if digest != staged.runtime[path.name]:
                raise Refused("runtime_pin")
            version = staged.tag
            provenance = dict(
                status="staging_pin_matched",
                source_revision_declared=staged.revision,
                evidence=f"{STAGER}:RUNTIME",
                independent_build_receipt=False,
            )
            terms["notice_paths"] = [LICENSE, NOTICES]
        elif kind == "application":
            version = app_version
            provenance = dict(
                status="source_version_only",
                evidence=f"{LOCK}:crew-native",
                independent_build_receipt=False,
            )
        elif kind == "adapter":
            provenance = dict(
                status="source_identified_binary_build_unverified",
                evidence=ADAPTER,
                source_sha256=sha256(adapter).hexdigest(),
            )
        elif kind == "license_notice" and (digest, staged.revision, staged.tag) == (
            LLAMA_NOTICE_SHA,
            LLAMA_REV,
            LLAMA_TAG,
        ):
            terms = dict(
                status="source_notice_hash_matched",
                declared="MIT",
                member="LICENSE",
                source_archive_sha256=LLAMA_ARCHIVE_SHA,
            )
        elif kind == "third_party_notices":
            terms = {"status": "notice_present_coverage_unknown"}
        elif kind == "external_model_descriptor":
            provenance = {
                "status": "source_descriptor_matched",
                "evidence": f"{STAGER}:MODEL",
            }
        payload.append(Component(name, kind, size, digest, version, provenance, terms))
    return Report(
        1,
        rev,
        pin,
        sha256(source).hexdigest(),
        payload,
        external,
        dict(
            path=LOCK,
            sha256=sha256(lock).hexdigest(),
            packages=packages,
            scope="source_lock_only_not_binary_dependency_inventory",
        ),
        dict(status="declared_not_probed", items=HOST),
        "not_assessed",
        GAPS,
    )


def render_notices(data: Report) -> str:
    model = data.external_model
    lines = [
        "Build 23 QAT notices index",
        "Redistribution clearance: not assessed.",
        f"SHA256SUMS SHA-256: {data.inventory_sha256}",
        f"Source revision: {data.source_revision}",
        "",
        "Bundled files (no model weights):",
    ]
    for row in data.payload:
        version = row.version or "unknown"
        status = str(row.license["status"]).replace("_", " ")
        if "declared" in row.license:
            status += f" ({row.license['declared']})"
        lines.append(f"  {row.path} | {row.kind} | version {version} | {status}")
    lines.extend(
        [
            "",
            f"External, not shipped: {model['file']} ({model['repository']} @ {model['snapshot']})",
            f"  Declared SHA-256: {model['sha256']}",
            f"  Weights not inspected. Publisher terms: {model['declared_terms']}",
            "",
            f"Declared host prerequisites (not bundled): {'; '.join(HOST)}.",
            "Cargo lock records source dependencies, not proof of linkage or bundled notices.",
            "",
            "Open review:",
            *(f"  - {gap}" for gap in GAPS),
        ]
    )
    return "\n".join(lines) + "\n"


def main() -> int:
    parser = Arguments(description=__doc__, allow_abbrev=False)
    parser.add_argument("--candidate", type=Path, required=True)
    parser.add_argument("--source-revision", required=True)
    parser.add_argument("--inventory-sha256", required=True)
    parser.add_argument("--format", choices=("json", "notices"), required=True)
    try:
        args = parser.parse_args()
        result = inspect(args.candidate, args.source_revision, args.inventory_sha256)
        out = (
            json.dumps(asdict(result), indent=2, sort_keys=True) + "\n"
            if args.format == "json"
            else render_notices(result)
        )
    except Refused as exc:
        sys.stderr.buffer.write(f"Inventory refused: {exc}.\n".encode("ascii"))
        return 2
    except (OSError, ValueError):
        sys.stderr.buffer.write(b"Inventory refused: unreadable_input.\n")
        return 2
    sys.stdout.buffer.write(out.encode("utf-8"))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
