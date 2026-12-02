"""Reconcile four operator journeys without executing the product or probing a network."""

from __future__ import annotations

import argparse
from dataclasses import dataclass
from hashlib import sha256
import json
from pathlib import Path
import stat
import subprocess
import sys

from ...offline_setup import verify as v
from ...setup_guest_evidence import collect
from ..operator import bind

STAGE1 = "e872932eee00d27ecb8c6af4fc54788063dbff66"
SHARED = "source_revision contract_revision package_sha256 inventory_sha256 app_sha256 model_sha256 model_revision projector_sha256"
IDENTITY = "seat case_id run_id profile_id"
ISOLATION = "connected_control_reached_target guest_outbound_denied app_profile_bound no_cross_profile_read network_disabled"
RUN_FILES = ("plan", "observation", "trace", "saved", "reopened")
RECEIPT = b'{"simulated":true,"status":"dispatched","initial_queued":2,"dispatches":["first","second"],"completed":null}'
HELPER_LIMIT = 64 * 1024 * 1024


@dataclass(frozen=True)
class Identity:
    seat: str
    case_id: str
    run_id: str
    profile_id: str


def identity(row: dict[str, object]) -> Identity:
    return Identity(
        v.pick(row["seat"], bind.SEATS),
        v.token(row["case_id"], v.NONCE),
        v.token(row["run_id"], v.NONCE),
        v.token(row["profile_id"], v.NONCE),
    )


def match(expected: Identity, observed: Identity) -> None:
    v.require(observed.seat == expected.seat, "seat_binding")
    v.require(observed.run_id == expected.run_id, "run_binding")
    v.require(observed.case_id == expected.case_id, "case_binding")
    v.require(observed.profile_id == expected.profile_id, "profile_binding")


def four_rows(rows: list[Identity]) -> None:
    v.require(
        set(row.seat for row in rows) == set(bind.SEATS) and len(rows) == 4, "seat_set"
    )
    ids = {item for row in rows for item in (row.case_id, row.run_id, row.profile_id)}
    v.require(len(ids) == 12, "identity_reused")


def self_test() -> dict[str, object]:
    from dataclasses import replace

    digest = sha256(RECEIPT).hexdigest()
    rows = [
        Identity(seat, f"{3 * i:032x}", f"{3 * i + 1:032x}", f"{3 * i + 2:032x}")
        for i, seat in enumerate(bind.SEATS, 1)
    ]
    four_rows(rows)
    for row in rows:
        match(
            row,
            identity(
                {
                    "seat": row.seat,
                    "case_id": row.case_id,
                    "run_id": row.run_id,
                    "profile_id": row.profile_id,
                }
            ),
        )
    for swapped, reason in (
        (replace(rows[0], seat=rows[1].seat), "seat_binding"),
        (replace(rows[0], run_id=rows[1].run_id), "run_binding"),
    ):
        try:
            match(rows[0], swapped)
        except v.Refusal as exc:
            v.require(
                str(exc) == reason and sha256(RECEIPT).hexdigest() == digest,
                "fixture_control",
            )
        else:
            raise v.Refusal("fixture_control")
    return {
        "verdict": "fixture_checks_passed",
        "mode": "synthetic",
        "bound_fixture_seats": len(rows),
        "identity_refusals": 2,
        "actual_guest": "not_evaluated",
        "native_reopen": "not_evaluated",
    }


def count_controls(helper: Path) -> None:
    # Contact-lost receipt with no observation vs an explicitly reported historical zero.
    # The pinned receipt contract requires a null placeholder for unreported telemetry.
    for reported in (None, 0):
        raw = collect.encoded(
            {
                "simulated": True,
                "status": "stop_requested",
                "initial_queued": 2,
                "dispatches": ["first"],
                "completed": None,
                "contact": "lost",
                "last_reported_in_flight": reported,
                "current_in_flight": None,
            }
        )
        result = subprocess.run(
            [str(helper.absolute()), "--project"],
            input=raw,
            capture_output=True,
            cwd=bind.ROOT,
            check=False,
            timeout=15,
        )
        v.require(
            result.returncode == 0 and not result.stderr and len(result.stdout) <= 512,
            "count_projection",
        )
        expected = {
            "status": "stop_requested",
            "dispatch_count": 1,
            "completed": None,
            "current_in_flight": None,
            "last_reported_in_flight": reported,
        }
        v.require(
            collect.encoded(json.loads(result.stdout, object_pairs_hook=v.unique))
            == collect.encoded(expected),
            "count_projection",
        )


def rows(value: object, keys: str) -> list[dict[str, object]]:
    if not isinstance(value, list) or len(value) != len(bind.SEATS):
        raise v.Refusal("seat_set")
    result = [v.obj(row, keys) for row in value]
    four_rows([identity(row) for row in result])
    v.require(tuple(row["seat"] for row in result) == bind.SEATS, "seat_order")
    return result


def files_distinct(paths: list[Path]) -> None:
    seen: set[tuple[int, int]] = set()
    for path in paths:
        info = path.lstat()
        v.require(
            stat.S_ISREG(info.st_mode)
            and not getattr(info, "st_file_attributes", 0)
            & stat.FILE_ATTRIBUTE_REPARSE_POINT,
            "unsafe_input",
        )
        key = info.st_dev, info.st_ino
        v.require(info.st_ino != 0 and key not in seen, "shared_capture")
        seen.add(key)


def isolation_witness(record: object, plan_pin: str) -> dict[str, object]:
    witness = v.obj(
        record,
        "schema_version mode plan_sha256 isolation_trace_sha256 rows " + ISOLATION,
    )
    v.version(witness["schema_version"])
    v.require(
        witness["mode"] == "observed_private" and witness["plan_sha256"] == plan_pin,
        "isolation_binding",
    )
    for name in ISOLATION.split():
        if not v.flag(witness[name]):
            raise FileNotFoundError
    return witness


def private(args: argparse.Namespace) -> dict[str, object]:
    if not args.guest_opt_in or any(
        getattr(args, k) is None for k in ("root", "plan_sha256", "witness_sha256")
    ):
        raise FileNotFoundError
    v.require(Path.cwd().resolve() == bind.ROOT, "repo_root_required")
    root = collect.local_directory(Path(args.root))
    plan_pin = v.token(args.plan_sha256, v.SHA)
    plan = v.obj(
        v.pinned_json(root / "plan.json", plan_pin, "plan_digest"),
        "schema_version mode stage1_revision rows " + SHARED,
    )
    v.version(plan["schema_version"])
    v.require(
        plan["mode"] == "observed_private" and plan["stage1_revision"] == STAGE1,
        "stage1_revision",
    )
    # Receipt digests belong to the after-run witness, not the pre-run plan.
    expected_rows = rows(plan["rows"], IDENTITY + " plan_sha256")
    witness = isolation_witness(
        v.pinned_json(
            root / "witness.json", v.token(args.witness_sha256, v.SHA), "witness_digest"
        ),
        plan_pin,
    )
    observed_rows = rows(witness["rows"], IDENTITY + " observation_sha256 saved_sha256")
    iso = root / "isolation.trace"
    bind.digest_file(
        iso, witness["isolation_trace_sha256"], "isolation_trace_digest", v.MAX_TRACE
    )
    pending: list[argparse.Namespace] = []
    paths = [root / "plan.json", root / "witness.json", iso]
    helper = root / "projector.exe"
    for index, (expected, observed) in enumerate(
        zip(expected_rows, observed_rows, strict=True), 1
    ):
        claimed = identity(observed)
        match(identity(expected), claimed)
        folder = collect.local_directory(root / f"seat-{index}")
        f = dict(
            zip(
                RUN_FILES,
                (
                    folder / n
                    for n in (
                        "plan.json",
                        "observation.json",
                        "qat.trace",
                        "saved.json",
                        "reopened.json",
                    )
                ),
                strict=True,
            )
        )
        run = argparse.Namespace(
            **f,
            guest_opt_in=True,
            case_id=claimed.case_id,
            run_id=claimed.run_id,
            plan_sha256=v.token(expected["plan_sha256"], v.SHA),
            observation_sha256=v.token(observed["observation_sha256"], v.SHA),
            package=root / "candidate.zip",
            staged=root / "staged",
            model=root / "model.gguf",
            projector=helper,
            isolation_trace=iso,
        )
        seat_plan = bind.read_plan(run)
        v.require(
            all(seat_plan[k] == plan[k] for k in SHARED.split()), "candidate_binding"
        )
        v.require(seat_plan["seat"] == claimed.seat, "seat_binding")
        obs = bind.check_observation(
            v.pinned_json(
                f["observation"], run.observation_sha256, "observation_digest"
            ),
            seat_plan,
            run.plan_sha256,
        )
        v.require(
            obs["saved_sha256"] == v.token(observed["saved_sha256"], v.SHA),
            "receipt_binding",
        )
        v.require(
            obs["isolation_trace_sha256"] == witness["isolation_trace_sha256"],
            "isolation_binding",
        )
        pending.append(run)
        paths.extend(f.values())
    files_distinct(paths)
    for call in pending:
        result = bind.evaluate(call)
        v.require(
            result["verdict"] == "private_observations_consistent"
            and result["fixture_dispatches"] == 2,
            "operator_binding",
        )
    return {
        "verdict": "private_observations_consistent",
        "mode": "observed_private",
        "bound_seats": len(pending),
        "dispatches_per_seat": 2,
        "receipt_reopen": "exact_bytes_and_witness_bound",
        "isolation": "independent_witness_and_trace_bound_not_attested",
        "live_zero_count": "not_evaluated",
    }


def main() -> int:
    parser = v.Parser(allow_abbrev=False, add_help=False)
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--guest-opt-in", action="store_true")
    for key in (
        "root",
        "plan-sha256",
        "witness-sha256",
        "projector",
        "projector-sha256",
    ):
        parser.add_argument("--" + key)
    try:
        args = parser.parse_args()
        if args.self_test:
            v.require(
                not (
                    args.root
                    or args.plan_sha256
                    or args.witness_sha256
                    or args.guest_opt_in
                ),
                "arguments",
            )
            output = self_test()
            if args.projector is not None or args.projector_sha256 is not None:
                if args.projector is None or args.projector_sha256 is None:
                    raise FileNotFoundError
                helper = Path(args.projector)
                bind.digest_file(
                    helper, args.projector_sha256, "projector_digest", HELPER_LIMIT
                )
                count_controls(helper)
                output["count_projection_controls"] = 2
            else:
                output["count_projection_controls"] = "not_evaluated"
        else:
            v.require(
                args.projector is None and args.projector_sha256 is None, "arguments"
            )
            output = private(args)
        code = 0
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
