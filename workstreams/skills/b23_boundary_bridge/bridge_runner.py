"""Cross-branch B23 boundary bridge runner using actual Neon + fSol Rust CLIs."""

from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from typing import Any

EXPECTED_NEON_BASE_SHA = "5506e1085a3a82ce987425706dd426858a11c425"
EXPECTED_FSOL_SHA = "5ea1f26b87f71c3db6e843e03c189668bf5fb913"


def _git_rev(repo: Path) -> str | None:
    p = subprocess.run(["git", "-C", str(repo), "rev-parse", "HEAD"], capture_output=True, text=True)
    return p.stdout.strip() if p.returncode == 0 else None


def verify_revisions(neon_repo: Path, fsol_repo: Path) -> tuple[bool, dict[str, Any]]:
    neon_sha = _git_rev(neon_repo)
    fsol_sha = _git_rev(fsol_repo)
    if not neon_sha or not fsol_sha:
        return False, {"neon_sha": neon_sha, "fsol_sha": fsol_sha}
    neon_ok = neon_sha == EXPECTED_NEON_BASE_SHA
    if not neon_ok:
        anc = subprocess.run(
            ["git", "-C", str(neon_repo), "merge-base", "--is-ancestor", EXPECTED_NEON_BASE_SHA, "HEAD"],
            capture_output=True,
            text=True,
        )
        neon_ok = anc.returncode == 0
    fsol_ok = fsol_sha == EXPECTED_FSOL_SHA
    return (neon_ok and fsol_ok), {"neon_sha": neon_sha, "fsol_sha": fsol_sha}


def _cargo_env(target_dir: Path) -> dict[str, str]:
    env = os.environ.copy()
    env["CARGO_TARGET_DIR"] = str(target_dir)
    return env


def run_neon_plan_cli(neon_repo: Path, plan_input: dict[str, Any], target_dir: Path) -> tuple[int, dict[str, Any]]:
    manifest = neon_repo / "workstreams" / "skills" / "rust_plan_parity" / "Cargo.toml"
    proc = subprocess.run(
        ["cargo", "run", "--quiet", "--locked", "--offline", "--manifest-path", str(manifest), "--", "--mode", "contract"],
        input=json.dumps(plan_input, separators=(",", ":")),
        capture_output=True,
        text=True,
        env=_cargo_env(target_dir),
    )
    try:
        doc = json.loads(proc.stdout) if proc.stdout.strip() else {}
    except json.JSONDecodeError:
        doc = {}
    return proc.returncode, doc


def run_fsol_replay_cli(
    fsol_repo: Path, tsv_text: str, seat_id: str, run_id: str, target_dir: Path
) -> tuple[int, str]:
    manifest = fsol_repo / "workstreams" / "experience" / "rust_receipt_replay" / "Cargo.toml"
    proc = subprocess.run(
        ["cargo", "run", "--quiet", "--locked", "--offline", "--manifest-path", str(manifest), "--", "--stdin", seat_id, run_id],
        input=tsv_text,
        capture_output=True,
        text=True,
        env=_cargo_env(target_dir),
    )
    return proc.returncode, proc.stdout


def _parse_receipt_view(stdout: str) -> tuple[str | None, list[str]]:
    stop_verdict: str | None = None
    steps: list[str] = []
    for line in stdout.splitlines():
        parts = line.split("\t")
        if parts and parts[0] == "frame" and len(parts) >= 4:
            stop_verdict = parts[3]
        elif parts and parts[0] == "steps":
            steps = [s for s in parts[1:] if s and s != "-"]
    return stop_verdict, steps


def _has_matching_scope(tsv_text: str, seat_id: str, run_id: str) -> bool:
    for line in tsv_text.splitlines():
        parts = line.split("\t")
        if len(parts) >= 4 and parts[1] == seat_id and parts[2] == run_id:
            return True
    return False


def evaluate_bridge_case(
    neon_repo: Path, fsol_repo: Path, case: dict[str, Any], target_dir: Path | None = None
) -> dict[str, Any]:
    rev_ok, revs = verify_revisions(neon_repo, fsol_repo)
    if not rev_ok:
        return {"status": "refused_wrong_revision", "dispatch_admitted": False, "revisions": revs}

    with tempfile.TemporaryDirectory(prefix="b23_bridge_") as tmp:
        tdir = target_dir or Path(tmp)
        plan_rc, plan_doc = run_neon_plan_cli(neon_repo, case["plan_input"], tdir)
        claims = case.get("claims", {})
        if claims.get("claimed_executed") is True:
            return {"status": "refused_false_execution_claim", "dispatch_admitted": False, "plan_exit": plan_rc}
        non_exec_ok = (
            plan_doc.get("simulated") is True
            and plan_doc.get("executed") is False
            and plan_doc.get("execution_triggered") is False
            and plan_doc.get("live_action_authorized") is False
        )
        if plan_rc != 0 or plan_doc.get("controller_eligible") is not True or not non_exec_ok:
            return {
                "status": "refused_plan_not_eligible",
                "dispatch_admitted": False,
                "controller_eligible": False,
                "plan_reason": plan_doc.get("reason", "invalid_plan"),
            }

        tsv = case.get("controller_observations_tsv")
        if not tsv:
            if claims.get("claimed_stop_confirmed") is True:
                return {"status": "refused_false_stop_confirmation", "dispatch_admitted": False, "controller_eligible": True}
            return {"status": "unknown_no_controller_evidence", "dispatch_admitted": False, "controller_eligible": True}

        seat_id, run_id = str(case["seat_id"]), str(case["run_id"])
        scope_match = _has_matching_scope(tsv, seat_id, run_id)
        rep_rc, rep_out = run_fsol_replay_cli(fsol_repo, tsv, seat_id, run_id, tdir)
        if rep_rc != 0 or not rep_out.startswith("receipt-view.v1\n"):
            st = "refused_seat_run_mismatch" if not scope_match else "refused_replay_unavailable"
            return {"status": st, "dispatch_admitted": False, "controller_eligible": True, "replay_exit": rep_rc}

        stop_verdict, observed_steps = _parse_receipt_view(rep_out)
        stop_confirmed = stop_verdict == "confirmed"
        if claims.get("claimed_stop_confirmed") is True and not stop_confirmed:
            return {"status": "refused_false_stop_confirmation", "dispatch_admitted": False, "stop_verdict": stop_verdict}
        expected_steps = case.get("expected_observed_steps")
        if expected_steps is not None and observed_steps != expected_steps:
            return {"status": "refused_schema_gap", "dispatch_admitted": False, "observed_steps": observed_steps}
        return {
            "status": "bridge_verified",
            "controller_eligible": True,
            "dispatch_admitted": True,
            "stop_confirmed": stop_confirmed,
            "observed_steps": observed_steps,
            "plan_fingerprint": plan_doc.get("plan_fingerprint"),
            "revisions": revs,
        }


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="Offline B23 cross-branch boundary bridge runner")
    ap.add_argument("--neon-repo", required=True, type=Path)
    ap.add_argument("--fsol-repo", required=True, type=Path)
    ap.add_argument("--fixture", required=True, type=Path)
    ap.add_argument("--target-dir", type=Path, default=None)
    args = ap.parse_args(argv)
    case = json.loads(args.fixture.read_text(encoding="utf-8"))
    res = evaluate_bridge_case(args.neon_repo, args.fsol_repo, case, target_dir=args.target_dir)
    sys.stdout.write(json.dumps(res, indent=2) + "\n")
    if res["status"] == "bridge_verified":
        return 0
    if res["status"] == "unknown_no_controller_evidence":
        return 3
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
