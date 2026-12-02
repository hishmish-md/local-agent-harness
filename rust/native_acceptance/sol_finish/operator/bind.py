"""Read-only binding of Astra's independently pinned Stage 1 evidence."""

from __future__ import annotations

import argparse
from hashlib import sha256
import json
from pathlib import Path
import re
import subprocess
import sys

from ...offline_setup import verify as v
from ...release_inventory import inventory
from ...setup_guest_evidence import collect

REV = re.compile(r"[0-9a-f]{40}")
SHAPE = re.compile(rb"([0-9]{1,12}) ([a-z0-9_]{1,64})\r?\n")
SEATS = ("Coder", "Chief", "Researcher", "Auditor")
ROOT = Path(__file__).resolve().parents[4]
NEEDED = (
    "generation_started",
    "model_hash_ok",
    "native_runtime_ready",
    "model_load_ok",
    "model_generate_ok",
    "native_validation_ok",
    "ready_received",
    "preview_shown",
    "first_simulated_dispatch",
    "second_simulated_dispatch",
    "receipt_saved",
)
FORBIDDEN = frozenset(
    {
        "receipt_save_failed",
        "preview_cancelled",
        "preview_refused",
        "stop_requested",
        "native_validation_refused",
    }
)
RECEIPT_LIMIT = 32_768


def digest_file(
    path: Path,
    pin: object,
    reason: str,
    limit: int = v.MAX_MEDIA,
    *,
    retain: bool = False,
) -> bytes:
    expected = v.token(pin, v.SHA)
    actual, raw = v.read_input(path, limit, capture=retain)
    v.require(actual == expected, reason)
    return raw


def check_trace(raw: bytes) -> None:
    seen = 0
    position = -1
    offset = 0
    last = -1
    required = {code: index for index, code in enumerate(NEEDED)}
    while offset < len(raw):
        match = SHAPE.match(raw, offset)
        v.require(match is not None, "trace_format")
        assert match is not None
        stamp = int(match[1])
        v.require(stamp >= last, "trace_order")
        last = stamp
        code = match[2].decode("ascii")
        v.require(code not in FORBIDDEN, "trace_conflict")
        if code in required:
            v.require(required[code] > position, "trace_order")
            position = required[code]
            seen += 1
        offset = match.end()
    if seen != len(NEEDED):
        raise FileNotFoundError


def check_contracts(expected: str, source: str | None = None) -> None:
    raw = (Path(__file__).parent / "contracts.json").read_bytes()
    document = v.obj(json.loads(raw, object_pairs_hook=v.unique), "revision files")
    v.require(v.token(document["revision"], REV) == expected, "contract_revision")
    files = document["files"]
    if not isinstance(files, dict) or len(files) != 14:
        raise v.Refusal("contract_revision")
    for name, pin in files.items():
        if (
            not isinstance(name, str)
            or not re.fullmatch(r"rust/(?:[a-zA-Z0-9_.-]+/)*[a-zA-Z0-9_.-]+", name)
            or any(x in ("..", ".") for x in name.split("/"))
        ):
            raise v.Refusal("contract_revision")
        digest_file(ROOT / name, pin, "contract_bytes", v.MAX_JSON)
        if source is not None and name.startswith(
            ("rust/app/", "rust/gemma_fixture_gate/", "rust/parallel_wave/")
        ):
            try:
                blob = inventory.blob(source, name)
            except inventory.Refused as exc:
                raise v.Refusal("source_contract") from exc
            v.require(sha256(blob).hexdigest() == pin, "source_contract")


def read_plan(args: argparse.Namespace) -> dict[str, object]:
    plan = v.obj(
        v.pinned_json(Path(args.plan), v.token(args.plan_sha256, v.SHA), "plan_digest"),
        "schema_version mode case_id run_id seat source_revision contract_revision inventory_sha256 package_sha256 app_sha256 model_sha256 model_revision projector_sha256",
    )
    v.version(plan["schema_version"])
    v.require(plan["mode"] == "observed_private", "mode")
    case = v.token(plan["case_id"], v.NONCE)
    run = v.token(plan["run_id"], v.NONCE)
    v.require(case != run and (case, run) == (args.case_id, args.run_id), "run_binding")
    v.pick(plan["seat"], SEATS)
    return plan


def check_observation(
    value: object, plan: dict[str, object], plan_pin: str
) -> dict[str, object]:
    observed = v.obj(
        value,
        "schema_version mode plan_sha256 case_id run_id seat app_sha256 trace_sha256 isolation_trace_sha256 saved_sha256 reopened_sha256 ordered_preview matching_consent fresh_process_reopen guest_disconnected",
    )
    v.version(observed["schema_version"])
    v.require(
        observed["mode"] == "observed_private" and observed["plan_sha256"] == plan_pin,
        "plan_binding",
    )
    v.require(
        all(
            observed[key] == plan[key]
            for key in ("case_id", "run_id", "seat", "app_sha256")
        ),
        "run_binding",
    )
    for key in (
        "ordered_preview",
        "matching_consent",
        "fresh_process_reopen",
        "guest_disconnected",
    ):
        if not v.flag(observed[key]):
            raise FileNotFoundError
    v.require(
        v.token(observed["saved_sha256"], v.SHA)
        == v.token(observed["reopened_sha256"], v.SHA),
        "reopen_bytes",
    )
    return observed


def project(helper: Path, raw: bytes) -> None:
    # The exe is the separately approved Stage 1 helper, never the app or package.
    result = subprocess.run(
        [str(helper.absolute()), "--project"],
        input=raw,
        capture_output=True,
        cwd=ROOT,
        check=False,
        timeout=15,
    )
    v.require(
        result.returncode == 0 and not result.stderr and len(result.stdout) <= 512,
        "receipt_projection",
    )
    expected = {
        "status": "dispatched",
        "dispatch_count": 2,
        "completed": None,
        "current_in_flight": None,
        "last_reported_in_flight": None,
    }
    actual = json.loads(result.stdout, object_pairs_hook=v.unique)
    v.require(
        collect.encoded(actual) == collect.encoded(expected), "receipt_projection"
    )


FIELDS = (
    "plan",
    "plan_sha256",
    "case_id",
    "run_id",
    "package",
    "staged",
    "model",
    "projector",
    "observation",
    "observation_sha256",
    "trace",
    "isolation_trace",
    "saved",
    "reopened",
)


def evaluate(args: argparse.Namespace) -> dict[str, object]:
    if not args.guest_opt_in or any(getattr(args, key) is None for key in FIELDS):
        raise FileNotFoundError
    v.require(Path.cwd().resolve() == ROOT, "repo_root_required")
    plan = read_plan(args)
    source = v.token(plan["source_revision"], REV)
    check_contracts(v.token(plan["contract_revision"], REV), source)
    observation = v.pinned_json(
        Path(args.observation),
        v.token(args.observation_sha256, v.SHA),
        "observation_digest",
    )
    observed = check_observation(observation, plan, args.plan_sha256)
    check_trace(
        digest_file(
            Path(args.trace),
            observed["trace_sha256"],
            "trace_digest",
            v.MAX_JSON,
            retain=True,
        )
    )
    digest_file(
        Path(args.isolation_trace),
        observed["isolation_trace_sha256"],
        "isolation_trace_digest",
        v.MAX_TRACE,
    )
    saved, reopened = Path(args.saved), Path(args.reopened)
    raw = digest_file(
        saved, observed["saved_sha256"], "receipt_digest", RECEIPT_LIMIT, retain=True
    )
    reread = digest_file(
        reopened,
        observed["reopened_sha256"],
        "reopen_bytes",
        RECEIPT_LIMIT,
        retain=True,
    )
    v.require(not saved.samefile(reopened), "reopen_not_independent")
    v.require(raw == reread, "reopen_bytes")
    digest_file(Path(args.package), plan["package_sha256"], "package_digest")
    try:
        staged = collect.local_directory(Path(args.staged))
        report = inventory.inspect(
            staged, source, v.token(plan["inventory_sha256"], v.SHA)
        )
    except ValueError as exc:
        raise v.Refusal("staged_identity") from exc
    app = next((p for p in report.payload if p.kind == "application"), None)
    v.require(
        app is not None and app.sha256 == v.token(plan["app_sha256"], v.SHA),
        "app_identity",
    )
    model_pin = v.token(plan["model_sha256"], v.SHA)
    v.require(
        report.external_model["sha256"] == model_pin
        and report.external_model["snapshot"] == v.token(plan["model_revision"], REV),
        "model_identity",
    )
    digest_file(Path(args.model), model_pin, "model_digest")
    helper = Path(args.projector)
    digest_file(helper, plan["projector_sha256"], "projector_digest", 64 * 1024 * 1024)
    project(helper, raw)
    return {
        "verdict": "private_observations_consistent",
        "mode": "observed_private",
        "fixture_dispatches": 2,
        "receipt_reopen": "exact_bytes_and_witness_bound",
        "qat": "trace_bound",
        "guest_isolation": "trace_bound_not_attested",
        "host_effects": "not_evaluated",
    }


def main() -> int:
    parser = v.Parser(allow_abbrev=False, add_help=False)
    for name in FIELDS:
        parser.add_argument("--" + name.replace("_", "-"))
    parser.add_argument("--guest-opt-in", action="store_true")
    try:
        output, code = evaluate(parser.parse_args()), 0
    except FileNotFoundError:
        output, code = (
            {"verdict": "not_evaluated", "reason": "missing_prerequisites"},
            3,
        )
    except v.Refusal as exc:
        output, code = {"verdict": "refused", "reason": str(exc)}, 2
    except (OSError, ValueError, RecursionError, subprocess.SubprocessError):
        output, code = {"verdict": "refused", "reason": "inputs_unavailable"}, 2
    sys.stdout.buffer.write(collect.encoded(output))
    return code


if __name__ == "__main__":
    raise SystemExit(main())
