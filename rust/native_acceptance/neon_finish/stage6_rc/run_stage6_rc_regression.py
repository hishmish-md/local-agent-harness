"""Stage 6 Reusable RC & Post-Download Native Regression Journey."""
from __future__ import annotations
import argparse
import json
from pathlib import Path
import subprocess
import sys

PINNED_UI_SHAS = {
    "stage1_parity": "4c9f823141a2ceee311bba5eac47bc96ae9ba07b",
    "stage2_observer": "eb97f1a1d92ba28bb0ee27bb05006963af66d77c",
    "stage3_replay": "db42a2bc760bc241b7d2fbb9744301e606381e61",
    "stage4_seats": "5fec6153351948d1d980095389de8a284ed6ca59",
    "stage5_qualification": "cef6381d53394702a0ded951d470fdce134df744",
}

FINISH_ROOT = Path(__file__).resolve().parent.parent
STAGE_DRIVERS = (
    ("stage1_parity", FINISH_ROOT / "stage1_parity" / "run_stage1_parity.py"),
    ("stage2_observer", FINISH_ROOT / "stage2_observer" / "run_stage2_observer.py"),
    ("stage3_replay", FINISH_ROOT / "stage3_replay" / "run_stage3_replay.py"),
    ("stage4_seats", FINISH_ROOT / "stage4_seats" / "run_stage4_seats.py"),
    ("stage5_qualification", FINISH_ROOT / "stage5_qualification" / "run_stage5_qualification.py"),
)

def run_stage(name: str, script: Path, exe: str | None) -> dict:
    if not script.is_file():
        raise FileNotFoundError(f"Missing stage driver: {script.name}")
    cmd = [sys.executable, "-B", str(script)]
    cmd += ["--exe", exe] if exe else ["--self-test"]
    proc = subprocess.run(cmd, capture_output=True, text=True, check=False)
    if proc.returncode != 0:
        raise RuntimeError(f"{name} failed (exit {proc.returncode}): {proc.stderr.strip()}")
    payload = json.loads(proc.stdout)
    return {
        "stage": name,
        "pinned_sha": PINNED_UI_SHAS[name],
        "mode": "live_exe" if exe else "self_test",
        "negative_controls": len(payload.get("self_test", {})),
        "cells_run": len(payload.get("cells", [])),
        "blocked_cells": payload.get("blocked_cells", []),
        "pass": True,
    }

def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--exe", help="Exact path to crew-native.exe (local or Astra RC)")
    ap.add_argument("--self-test", action="store_true")
    ap.add_argument(
        "--artifact-kind",
        choices=("local_build", "astra_integrated_rc", "approved_downloaded_release"),
        default="local_build",
    )
    args = ap.parse_args()
    exe = args.exe if not args.self_test else None
    results = [run_stage(name, script, exe) for name, script in STAGE_DRIVERS]
    external_status = {
        "astra_integrated_rc": "evaluated" if exe and args.artifact_kind == "astra_integrated_rc" else "not_evaluated",
        "approved_downloaded_release": "evaluated" if exe and args.artifact_kind == "approved_downloaded_release" else "not_evaluated",
    }
    out = {
        "packet": "NEON-B23-FINISH-THROUGH-RELEASE Stage 6",
        "pinned_ui_shas": PINNED_UI_SHAS,
        "external_artifact_runs": external_status,
        "parity_or_release_acceptance_claimed": False,
        "stages": results,
    }
    print(json.dumps(out, indent=2))
    return 0

if __name__ == "__main__":
    sys.exit(main())
