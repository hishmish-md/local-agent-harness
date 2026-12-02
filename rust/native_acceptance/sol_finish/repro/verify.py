"""Read-only reconciliation of independently pinned Windows build/package evidence."""

from __future__ import annotations

import argparse
from dataclasses import dataclass
from hashlib import file_digest, sha256
from pathlib import Path
import re
import stat
import sys

from zipfile import BadZipFile, ZIP_DEFLATED, ZIP_STORED, ZipFile

from ...offline_setup import verify as v
from ...release_inventory import inventory as inv
from ...setup_guest_evidence import collect
from .build import EXE, LOCK, REV, TARGET

TOOL_KEYS = "cargo rustc gcc windres ld"
CRATE = re.compile(r"[A-Za-z0-9_-]{1,100}")
VERSION = re.compile(r"[A-Za-z0-9][A-Za-z0-9.+_-]{0,95}")
PLAN_FIELDS = "schema_version mode source_revision target lock_sha256 tool_sha256 archive_sha256 inventory_sha256 sbom_sha256 adapter_version signer_sha256 trust_policy_sha256 notices"
BUILD_FIELDS = "schema_version mode source_revision target profile lock_sha256 tool_sha256 build_id files build_ms cargo_graph"
SIGNER_FIELDS = "schema_version mode source_revision target artifact_sha256 scheme status signer_sha256 trust_policy_sha256 signature_sha256 trusted_chain signed_bytes_verified"
NOTICE_FILES = (inv.LICENSE, inv.NOTICES)


@dataclass(frozen=True)
class Built:
    build_id: str
    size: int
    sha256: str
    millis: int
    graph: frozenset[tuple[str, str]]


def bounded_int(value: object, lower: int, limit: int) -> int:
    if type(value) is not int or not lower <= value <= limit:
        raise v.Refusal("numeric_field")
    return value


def tool_pins(value: object) -> dict[str, str]:
    return {key: v.token(pin, v.SHA) for key, pin in v.obj(value, TOOL_KEYS).items()}


def graph(value: object) -> frozenset[tuple[str, str]]:
    if not isinstance(value, list) or not 0 < len(value) <= 2048:
        raise v.Refusal("cargo_graph")
    rows = [v.obj(item, "name version") for item in value]
    keys = frozenset(
        (v.token(row["name"], CRATE), v.token(row["version"], VERSION)) for row in rows
    )
    v.require(len(keys) == len(rows), "cargo_graph")
    return keys


def build_record(value: object, plan: dict[str, object]) -> Built:
    row = v.obj(value, BUILD_FIELDS)
    v.version(row["schema_version"])
    fields = ("source_revision", "target", "lock_sha256")
    v.require(
        row["mode"] == "source_build"
        and row["profile"] == "release"
        and all(row[k] == plan[k] for k in fields)
        and tool_pins(row["tool_sha256"]) == tool_pins(plan["tool_sha256"]),
        "build_binding",
    )
    data = v.obj(v.obj(row["files"], EXE)[EXE], "bytes sha256")
    return Built(
        v.token(row["build_id"], v.NONCE),
        bounded_int(data["bytes"], 1, 1024**3),
        v.token(data["sha256"], v.SHA),
        bounded_int(row["build_ms"], 0, 24 * 60 * 60 * 1000),
        graph(row["cargo_graph"]),
    )


def compare(one: Built, two: Built) -> bool:
    v.require(one.build_id != two.build_id, "duplicate_build")
    v.require(one.graph == two.graph, "graph_changed")
    return (one.size, one.sha256) == (two.size, two.sha256)


def approved_graph(
    lock: bytes, actual: frozenset[tuple[str, str]], app_version: str
) -> None:
    version, rows = inv.locked_packages(lock)
    keys = {
        (v.token(row["name"], CRATE), v.token(row["version"], VERSION)) for row in rows
    }
    v.require(
        version == app_version
        and ("crew-native", app_version) in actual
        and actual <= keys,
        "lock_graph",
    )


def packages(
    report: inv.Report, adapter: str
) -> dict[str, tuple[str, int, str, str | None]]:
    return {
        row.path: (
            row.kind,
            row.bytes,
            row.sha256,
            adapter if row.kind == "adapter" else row.version,
        )
        for row in report.payload
    }


def notices(value: object, expected_keys: set[str]) -> dict[str, list[str]]:
    if not isinstance(value, dict) or set(value) != expected_keys:
        raise v.Refusal("notice_membership")
    result: dict[str, list[str]] = {}
    for key, paths in value.items():
        if not isinstance(paths, list) or not 0 < len(paths) <= len(NOTICE_FILES):
            raise v.Refusal("notice_binding")
        choices = [v.pick(path, NOTICE_FILES) for path in paths]
        v.require(choices == sorted(set(choices)), "notice_binding")
        result[key] = choices
    return result


def validate_sbom(
    value: object,
    source: str,
    members: dict[str, tuple[str, int, str, str | None]],
    resolved: frozenset[tuple[str, str]],
    notice_plan: object,
) -> None:
    sbom = v.obj(
        value, "schema_version source_revision target scope payload cargo_graph notices"
    )
    v.version(sbom["schema_version"])
    v.require(
        (sbom["source_revision"], sbom["target"], sbom["scope"])
        == (source, TARGET, "archive_members_and_target_cargo_graph"),
        "sbom_binding",
    )
    v.require(graph(sbom["cargo_graph"]) == resolved, "sbom_graph")
    rows = v.obj(sbom["payload"], " ".join(members))
    for path, item in rows.items():
        row = v.obj(item, "kind bytes sha256 version")
        observed = (
            row["kind"],
            bounded_int(row["bytes"], 1, 1024**3),
            v.token(row["sha256"], v.SHA),
            row["version"],
        )
        v.require(observed == members[path], "sbom_component")
    needed = {f"cargo:{name}@{version}" for name, version in resolved} | {
        f"payload:{path}"
        for path, (kind, _, _, _) in members.items()
        if kind in ("application", "adapter", "runtime_dll")
    }
    expected = notices(notice_plan, needed)
    v.require(notices(sbom["notices"], needed) == expected, "notice_binding")


def signer(value: object, plan: dict[str, object]) -> str:
    row = v.obj(value, SIGNER_FIELDS)
    v.version(row["schema_version"])
    v.require(
        row["mode"] == "external_verification" and row["scheme"] == "detached_archive",
        "signature_binding",
    )
    v.require(
        row["status"] == "verified"
        and v.flag(row["trusted_chain"])
        and v.flag(row["signed_bytes_verified"]),
        "unsigned_or_untrusted",
    )
    v.require(
        row["artifact_sha256"] == plan["archive_sha256"]
        and all(
            row[k] == plan[k]
            for k in (
                "source_revision",
                "target",
                "signer_sha256",
                "trust_policy_sha256",
            )
        ),
        "signature_binding",
    )
    return v.token(row["signature_sha256"], v.SHA)


def archive_members(
    path: Path, expected_archive: str, expected: dict[str, tuple[int, str]]
) -> None:
    # No extraction or execution. Confirm regular/local path before reading; use one
    # handle for the archive hash and the ZIP view of the signed bytes.
    info = path.lstat()
    v.require(
        stat.S_ISREG(info.st_mode)
        and not getattr(info, "st_file_attributes", 0)
        & stat.FILE_ATTRIBUTE_REPARSE_POINT
        and 0 < info.st_size <= v.MAX_MEDIA,
        "unsafe_archive",
    )
    with path.open("rb") as stream:
        v.require(
            file_digest(stream, "sha256").hexdigest() == expected_archive,
            "archive_digest",
        )
        with ZipFile(stream) as z:
            rows = z.infolist()
            v.require(
                len(rows) == len(expected)
                and {item.filename for item in rows} == expected.keys(),
                "archive_membership",
            )
            for item in rows:
                count, pin = expected[item.filename]
                kind = (item.external_attr >> 16) & 0o170000
                v.require(
                    item.file_size == count
                    and 0 < count <= 1024**3
                    and not item.is_dir()
                    and kind in (0, stat.S_IFREG)
                    and not item.flag_bits & 1
                    and item.compress_type in (ZIP_STORED, ZIP_DEFLATED),
                    "archive_member_shape",
                )
                with z.open(item) as member:
                    digest = sha256()
                    for chunk in iter(lambda: member.read(1024 * 1024), b""):
                        digest.update(chunk)
                    v.require(digest.hexdigest() == pin, "archive_member_bytes")


def known_pin(value: object) -> str:
    return v.token(value, v.SHA)


def evaluate(args: argparse.Namespace) -> tuple[int, dict[str, object]]:
    required = (
        "root",
        "plan_sha256",
        "build_a_sha256",
        "build_b_sha256",
        "signer_report_sha256",
    )
    if any(getattr(args, key) is None for key in required):
        raise FileNotFoundError
    root = collect.local_directory(Path(args.root))
    plan = v.obj(
        v.pinned_json(root / "plan.json", known_pin(args.plan_sha256), "plan_digest"),
        PLAN_FIELDS,
    )
    v.version(plan["schema_version"])
    v.require(
        plan["mode"] == "approved_package_evidence" and plan["target"] == TARGET,
        "plan_binding",
    )
    source = v.token(plan["source_revision"], REV)
    for key in (
        "archive_sha256",
        "inventory_sha256",
        "lock_sha256",
        "sbom_sha256",
        "signer_sha256",
        "trust_policy_sha256",
    ):
        known_pin(plan[key])
    lock = inv.blob(source, LOCK)
    v.require(sha256(lock).hexdigest() == plan["lock_sha256"], "lock_digest")
    records = [
        build_record(
            v.pinned_json(root / name, known_pin(pin), "build_report_digest"), plan
        )
        for name, pin in (
            ("build-a.json", args.build_a_sha256),
            ("build-b.json", args.build_b_sha256),
        )
    ]
    one, two = records
    v.require(
        not (root / "build-a.exe").samefile(root / "build-b.exe")
        and not (root / "build-a.json").samefile(root / "build-b.json"),
        "duplicate_build",
    )
    for row, name in ((one, "build-a.exe"), (two, "build-b.exe")):
        path = root / name
        v.require(
            v.read_input(path, 1024**3)[0] == row.sha256
            and path.stat().st_size == row.size,
            "build_bytes",
        )
    if not compare(one, two):
        return 1, {
            "verdict": "nondeterministic_bytes",
            "target": TARGET,
            "changed_files": [EXE],
            "build_ms": [one.millis, two.millis],
            "byte_count": [one.size, two.size],
            "package": "not_evaluated",
        }
    signed = v.pinned_json(
        root / "signer-report.json",
        known_pin(args.signer_report_sha256),
        "signer_report_digest",
    )
    signature_pin = signer(signed, plan)
    v.require(
        v.read_input(root / "artifact.sig", v.MAX_JSON)[0] == signature_pin,
        "signature_bytes",
    )
    staged = collect.local_directory(root / "staged")
    stage = inv.inspect(staged, source, known_pin(plan["inventory_sha256"]))
    members = packages(stage, v.token(plan["adapter_version"], VERSION))
    v.require(
        EXE in members and all(n in members for n in NOTICE_FILES), "required_payload"
    )
    app = members[EXE]
    app_version = v.token(app[3], VERSION)
    v.require(app[1:3] == (one.size, one.sha256), "packaged_app_build_mismatch")
    approved_graph(lock, one.graph, app_version)
    archive = {name: (size, pin) for name, (_, size, pin, _) in members.items()}
    sums_pin, sums_bytes = v.read_input(staged / "SHA256SUMS", v.MAX_JSON, capture=True)
    v.require(sums_pin == plan["inventory_sha256"], "inventory_digest")
    archive["SHA256SUMS"] = len(sums_bytes), sums_pin
    archive_members(root / "artifact.zip", known_pin(plan["archive_sha256"]), archive)
    validate_sbom(
        v.pinned_json(
            root / "sbom.json", known_pin(plan["sbom_sha256"]), "sbom_digest"
        ),
        source,
        members,
        one.graph,
        plan["notices"],
    )
    return 0, {
        "verdict": "package_evidence_consistent",
        "target": TARGET,
        "build_ms": [one.millis, two.millis],
        "payload_members_checked": len(members),
        "cargo_graph_members_checked": len(one.graph),
        "signature": "external_verification_bound",
        "notice_coverage": "approved_mapping_reconciled",
        "linked_components": "not_attested",
        "distribution_rights": "not_assessed",
        "release_approved": False,
    }


def main() -> int:
    parser = v.Parser(allow_abbrev=False, add_help=False)
    for name in (
        "root",
        "plan-sha256",
        "build-a-sha256",
        "build-b-sha256",
        "signer-report-sha256",
    ):
        parser.add_argument("--" + name)
    parser.add_argument("--self-test", action="store_true")
    try:
        args = parser.parse_args()
        if args.self_test:
            from . import fixtures

            v.require(
                all(x is None for k, x in vars(args).items() if k != "self_test"),
                "arguments",
            )
            code, result = 0, fixtures.self_test()
        else:
            code, result = evaluate(args)
    except FileNotFoundError:
        result, code = (
            {"verdict": "not_evaluated", "reason": "missing_independent_inputs"},
            3,
        )
    except (v.Refusal, inv.Refused) as exc:
        result, code = {"verdict": "refused", "reason": str(exc)}, 2
    except (
        OSError,
        ValueError,
        TypeError,
        KeyError,
        RecursionError,
        RuntimeError,
        BadZipFile,
    ):
        result, code = {"verdict": "refused", "reason": "invalid_evidence"}, 2
    sys.stdout.buffer.write(collect.encoded(result))
    return code


if __name__ == "__main__":
    raise SystemExit(main())
