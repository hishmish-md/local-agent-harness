"""Build the pinned native Windows probe twice; never run or publish the outputs."""

from __future__ import annotations

import argparse
from hashlib import file_digest, sha1, sha256
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
from time import perf_counter_ns
from typing import TypedDict
from uuid import uuid4
from zipfile import ZipFile

from ...offline_setup import verify as v
from ...setup_guest_evidence import collect

TARGET = "x86_64-pc-windows-gnu"
TOOLCHAIN = "1.87.0-x86_64-pc-windows-gnu"
RUST_COMMIT = "17067e9ac6d7ecb70e50f92c1944e545188d2359"
CARGO_VERSION = "cargo 1.87.0 (99624be96 2025-05-06)"
LOCK = "rust/app/Cargo.lock"
MANIFEST = "rust/app/Cargo.toml"
EXE = "crew-native.exe"
REV = re.compile(r"[a-f0-9]{40}")


class Entry(TypedDict):
    bytes: int
    sha256: str


class Inventory(TypedDict):
    schema_version: int
    mode: str
    source_revision: str
    lock_sha256: str
    target: str
    profile: str
    tool_sha256: dict[str, str]
    build_id: str
    files: dict[str, Entry]
    cargo_graph: list[dict[str, str]]
    build_ms: int


def out(data: object) -> bytes:
    return collect.encoded(data)


def capture(
    argv: list[str], cwd: Path, reason: str, *, env: dict[str, str] | None = None
) -> bytes:
    result = subprocess.run(
        argv, cwd=cwd, env=env, check=False, capture_output=True, timeout=120
    )
    v.require(result.returncode == 0, reason)
    return result.stdout


def digest(path: Path) -> str:
    with path.open("rb") as stream:
        return file_digest(stream, "sha256").hexdigest()


def source_check(repo: Path, revision: str) -> str:
    def git(*argv: str) -> bytes:
        return capture(["git", *argv], repo, "source_unavailable")

    v.require(
        Path(os.fsdecode(git("rev-parse", "--show-toplevel").strip())).resolve()
        == repo,
        "repo_root_required",
    )
    v.require(
        git("rev-parse", "HEAD").strip().decode("ascii") == revision, "source_revision"
    )
    v.require(
        not git(
            "-c",
            "core.quotepath=false",
            "status",
            "--porcelain",
            "--untracked-files=all",
        ),
        "dirty_source",
    )
    return sha256(git("show", f"{revision}:{LOCK}")).hexdigest()


def source_files(repo: Path, revision: str) -> dict[str, str]:
    raw = capture(["git", "ls-tree", "-r", "-z", revision], repo, "source_unavailable")
    rows = raw.decode("utf-8").split("\0")
    v.require(rows[-1] == "", "source_archive")
    files: dict[str, str] = {}
    for raw_row in rows[:-1]:
        meta, name = raw_row.split("\t", 1)
        mode, kind, oid = meta.split(" ")
        v.require(
            kind == "blob" and mode in ("100644", "100755") and name not in files,
            "source_archive",
        )
        files[name] = v.token(oid, REV)
    return files


def toolchain(repo: Path, binary: Path) -> tuple[dict[str, Path], dict[str, str]]:
    tools = {
        name: Path(
            os.fsdecode(
                capture(
                    ["rustup", "which", "--toolchain", TOOLCHAIN, name],
                    repo,
                    "toolchain_unavailable",
                ).strip()
            )
        )
        for name in ("cargo", "rustc")
    }
    tools |= {name: binary / f"{name}.exe" for name in ("gcc", "windres", "ld")}
    for value in tools.values():
        v.require(value.is_file(), "toolchain_unavailable")
    versions = (
        capture([str(tools["rustc"]), "-vV"], repo, "toolchain_unavailable")
        .decode("ascii")
        .splitlines()
    )
    v.require(
        f"commit-hash: {RUST_COMMIT}" in versions and f"host: {TARGET}" in versions,
        "tool_version",
    )
    for name, flag, expected in (
        ("cargo", "--version", CARGO_VERSION),
        ("gcc", "-dumpfullversion", "15.2.0"),
        ("windres", "--version", "GNU windres (GNU Binutils) 2.46"),
        ("ld", "--version", "GNU ld (GNU Binutils) 2.46"),
    ):
        actual = (
            capture([str(tools[name]), flag], repo, "toolchain_unavailable")
            .decode("ascii")
            .splitlines()[0]
        )
        v.require(actual == expected, "tool_version")
    return tools, {name: digest(path) for name, path in sorted(tools.items())}


def build_environment(
    tools: dict[str, Path], home: Path, target_dir: Path, temp: Path
) -> dict[str, str]:
    allowed = (
        "SystemRoot",
        "SYSTEMDRIVE",
        "WINDIR",
        "COMSPEC",
        "PATHEXT",
        "USERPROFILE",
        "ProgramData",
    )
    env = {key: os.environ[key] for key in allowed if key in os.environ}
    system = Path(os.environ["SystemRoot"]) / "System32"
    env.update(
        PATH=os.pathsep.join(
            map(str, (tools["gcc"].parent, tools["rustc"].parent, system))
        ),
        RUSTC=str(tools["rustc"]),
        CARGO_HOME=str(home),
        CARGO_TARGET_DIR=str(target_dir),
        CARGO_NET_OFFLINE="true",
        CARGO_INCREMENTAL="0",
        CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=str(tools["gcc"]),
        TMP=str(temp),
        TEMP=str(temp),
        TMPDIR=str(temp),
    )
    return env


def clean_cargo_ancestors(path: Path) -> None:
    for parent in (path, *path.parents):
        for name in ("config", "config.toml"):
            v.require(
                not os.path.lexists(parent / ".cargo" / name), "ambient_cargo_config"
            )


def one_build(
    root: Path,
    archive: Path,
    blobs: dict[str, str],
    cache: Path,
    tools: dict[str, Path],
    tool_pins: dict[str, str],
    revision: str,
    lock_pin: str,
    index: int,
) -> Inventory:
    root.mkdir()
    source, home, target, temp = (
        root / name for name in ("source", "cargo-home", "target", "temp")
    )
    source.mkdir()
    temp.mkdir()
    with ZipFile(archive) as z:
        # Git's archive is only used from the exact trusted clean source; refuse links and special entries.
        names: set[str] = set()
        for info in z.infolist():
            parts = info.filename.rstrip("/").split("/")
            v.require(
                all(
                    re.fullmatch(r"[A-Za-z0-9_. -]+", p) and p not in (".", "..")
                    for p in parts
                )
                and ((info.external_attr >> 16) & 0o170000) != 0o120000,
                "source_archive",
            )
            if not info.is_dir():
                v.require(
                    info.filename not in names
                    and info.filename in blobs
                    and info.file_size <= 8 * 1024**2,
                    "source_archive",
                )
                raw = z.read(info)
                oid = sha1(
                    f"blob {len(raw)}\0".encode("ascii") + raw, usedforsecurity=False
                ).hexdigest()
                v.require(oid == blobs[info.filename], "source_archive")
                names.add(info.filename)
        v.require(names == blobs.keys(), "source_archive")
        z.extractall(source)
    clean_cargo_ancestors(source / "rust" / "app")
    v.require(digest(source / LOCK) == lock_pin, "lock_bytes")
    for name in ("cache", "index"):
        shutil.copytree(cache / "registry" / name, home / "registry" / name)
    env = build_environment(tools, home, target, temp)
    cargo = str(tools["cargo"])
    flags = ["--locked", "--offline", "--manifest-path", MANIFEST]
    start = perf_counter_ns()
    with (root / "build.log").open("xb") as log:
        result = subprocess.run(
            [cargo, "build", "--release", *flags, "--target", TARGET],
            cwd=source,
            env=env,
            stdout=log,
            stderr=subprocess.STDOUT,
            check=False,
            timeout=900,
        )
    elapsed = (perf_counter_ns() - start) // 1_000_000
    v.require(result.returncode == 0, f"build_{index}_failed")
    actual = target / TARGET / "release" / EXE
    v.require(
        actual.is_file()
        and actual.stat().st_size > 0
        and digest(source / LOCK) == lock_pin,
        "build_output",
    )
    raw = capture(
        [
            cargo,
            "metadata",
            *flags,
            "--filter-platform",
            TARGET,
            "--format-version",
            "1",
        ],
        source,
        "cargo_graph",
        env=env,
    )
    doc = json.loads(raw)
    name_format = re.compile(r"[A-Za-z0-9_-]{1,100}")
    version_format = re.compile(r"[0-9][A-Za-z0-9.+-]{0,63}")
    graph = sorted(
        {
            (
                v.token(item["name"], name_format),
                v.token(item["version"], version_format),
            )
            for item in doc["packages"]
        }
    )
    record = Inventory(
        schema_version=1,
        mode="source_build",
        source_revision=revision,
        lock_sha256=lock_pin,
        target=TARGET,
        profile="release",
        tool_sha256=tool_pins,
        build_id=uuid4().hex,
        files={EXE: {"bytes": actual.stat().st_size, "sha256": digest(actual)}},
        cargo_graph=[{"name": name, "version": version} for name, version in graph],
        build_ms=elapsed,
    )
    (root / "report.json").write_bytes(out(record))
    return record


def build(args: argparse.Namespace) -> tuple[int, dict[str, object]]:
    if sys.platform != "win32" or any(
        getattr(args, k) is None
        for k in ("repo", "source", "workspace", "cargo_cache", "gnu_bin")
    ):
        raise FileNotFoundError
    source = v.token(args.source, REV)
    repo = collect.local_directory(Path(args.repo))
    scratch = Path(args.workspace).absolute()
    parent = collect.local_directory(scratch.parent)
    v.require(
        scratch.parent == parent
        and not scratch.is_relative_to(repo)
        and not os.path.lexists(scratch),
        "unsafe_workspace",
    )
    cache = collect.local_directory(Path(args.cargo_cache))
    binary = collect.local_directory(Path(args.gnu_bin))
    lock_pin = source_check(repo, source)
    tools, pins = toolchain(repo, binary)
    clean_cargo_ancestors(scratch)
    scratch.mkdir()
    archive = scratch / "source.zip"
    blobs = source_files(repo, source)
    result = subprocess.run(
        [
            "git",
            "-c",
            "core.autocrlf=false",
            "-c",
            "core.eol=lf",
            "archive",
            "--format=zip",
            f"--output={archive}",
            source,
        ],
        cwd=repo,
        capture_output=True,
        check=False,
        timeout=120,
    )
    v.require(result.returncode == 0, "source_archive")
    first, second = (
        one_build(
            scratch / f"build-{i}",
            archive,
            blobs,
            cache,
            tools,
            pins,
            source,
            lock_pin,
            i,
        )
        for i in (1, 2)
    )
    v.require(source_check(repo, source) == lock_pin, "dirty_source")
    v.require(first["cargo_graph"] == second["cargo_graph"], "graph_changed")
    same = first["files"] == second["files"]
    report = {
        "schema_version": 1,
        "mode": "observed_source_build",
        "source_revision": source,
        "target": TARGET,
        "verdict": "byte_identical" if same else "nondeterministic_bytes",
        "files_per_build": 1,
        "changed_files": [] if same else [EXE],
        "build_ms": [first["build_ms"], second["build_ms"]],
        "byte_count": [first["files"][EXE]["bytes"], second["files"][EXE]["bytes"]],
        "package_reproducibility": "not_evaluated",
        "signature": "not_evaluated",
        "hardware_support": "not_evaluated",
    }
    return (0 if same else 1), report


def main() -> int:
    parser = v.Parser(allow_abbrev=False, add_help=False)
    for name in ("repo", "source", "workspace", "cargo-cache", "gnu-bin"):
        parser.add_argument("--" + name)
    try:
        code, result = build(parser.parse_args())
    except FileNotFoundError:
        code, result = (
            3,
            {"verdict": "not_evaluated", "reason": "missing_build_prerequisites"},
        )
    except v.Refusal as exc:
        code, result = 2, {"verdict": "refused", "reason": str(exc)}
    except (OSError, TypeError, ValueError, KeyError, subprocess.SubprocessError):
        code, result = 2, {"verdict": "refused", "reason": "build_input_unavailable"}
    sys.stdout.buffer.write(out(result))
    return code


if __name__ == "__main__":
    raise SystemExit(main())
