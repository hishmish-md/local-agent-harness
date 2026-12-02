"""Offline post-download gate; no publication, download, or installer actions."""

from __future__ import annotations

import argparse
from pathlib import Path
import subprocess
import sys

from ...offline_setup import verify as v
from ...setup_guest_evidence import collect
from ..operator import bind
from . import package_gate as package, replay


def evaluate(args: argparse.Namespace) -> dict[str, object]:
    if any(
        getattr(args, key) is None
        for key in ("root", "download", "plan_sha256", "download_report_sha256")
    ):
        raise FileNotFoundError
    v.require(args.guest_opt_in or args.replay_sha256 is None, "arguments")
    if args.guest_opt_in and args.replay_sha256 is None:
        raise FileNotFoundError
    v.require(Path.cwd().resolve() == bind.ROOT, "repo_root_required")
    root = collect.local_directory(Path(args.root))
    path = Path(args.download).absolute()
    v.require(path.parent == collect.local_directory(path.parent), "download_path")
    plan_sha = package.pin(args.plan_sha256)
    plan = package.approval(
        v.pinned_json(root / "release-plan.json", plan_sha, "release_plan_digest")
    )
    if plan["journeys"] is not None:
        replay.guest_plan(plan["journeys"])
    package.check(root, path, plan, package.pin(args.download_report_sha256), bind.ROOT)
    result: dict[str, object] = {
        "schema_version": 1,
        "verdict": "download_evidence_consistent",
        "real_download": "supplied_evidence_bound",
        "signature": "external_verification_bound",
        "guest_replay": "not_run",
        "release_approved": False,
    }
    if args.guest_opt_in:
        result.update(
            replay.check(root, plan, plan_sha, package.pin(args.replay_sha256))
        )
        result.update(
            verdict="guest_observations_consistent",
            guest_replay="supplied_evidence_replayed",
        )
    return result


def main() -> int:
    parser = v.Parser(allow_abbrev=False, add_help=False)
    for name in (
        "root",
        "download",
        "plan-sha256",
        "download-report-sha256",
        "replay-sha256",
    ):
        parser.add_argument("--" + name)
    for name in ("guest-opt-in", "self-test"):
        parser.add_argument("--" + name, action="store_true")
    try:
        args = parser.parse_args()
        if args.self_test:
            from . import fixtures

            v.require(
                all(
                    value is None or value is False
                    for key, value in vars(args).items()
                    if key != "self_test"
                ),
                "arguments",
            )
            result = fixtures.self_test()
        else:
            result = evaluate(args)
        code = 0
    except FileNotFoundError:
        code, result = (
            3,
            {
                "verdict": "not_evaluated",
                "reason": "missing_independent_inputs",
                "real_download": "not_run",
                "release_approved": False,
            },
        )
    except v.Refusal as exc:
        code, result = (
            2,
            {"verdict": "refused", "reason": str(exc), "release_approved": False},
        )
    except (
        OSError,
        ValueError,
        KeyError,
        TypeError,
        RuntimeError,
        subprocess.SubprocessError,
    ):
        code, result = (
            2,
            {
                "verdict": "refused",
                "reason": "invalid_evidence",
                "release_approved": False,
            },
        )
    sys.stdout.buffer.write(collect.encoded(result))
    return code


if __name__ == "__main__":
    raise SystemExit(main())
