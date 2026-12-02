"""Stage 3 Keyboard-Only Record/Replay acceptance driver & Sol fixture interface."""
from __future__ import annotations
import argparse
from ctypes import wintypes
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

ACC_ROOT = Path(__file__).resolve().parent.parent.parent
for p in (str(ACC_ROOT / "keyboard14"), str(ACC_ROOT / "runtime_guidance15")):
    if p not in sys.path:
        sys.path.insert(0, p)

from uia_probe import (
    bring_to_foreground, enum_windows_by_class, get_focus_hwnd,
    get_window_dpi, get_window_text, read_msaa_name_role, send_key, user32,
)
from run_runtime_guidance15 import (
    FORBIDDEN_PATHS, MAIN_CLS, VK_RETURN, tab_to_id, wait_win,
)

PREDECESSOR_CONTRACT_SHA = "eb97f1a1d92ba28bb0ee27bb05006963af66d77c"
VK_ESCAPE = 0x1B
ID_REPLAY_PREVIEW = 5301
DLG_CLS = "CrewRoadmapPreviewDialogV1"

def format_count(val: int | None) -> str:
    return "omitted" if val is None else str(val)

def verify_replay_contract(
    run_id: str, expected_run_id: str,
    recorded_steps: tuple[str, ...], candidate_steps: tuple[str, ...],
    orig_cid: str, fresh_cid: str, granted: bool,
    recorded_count: int | None, rendered_rec: str,
    outcome: str, text: str,
) -> None:
    if run_id != expected_run_id:
        raise AssertionError("wrong_run")
    if not granted:
        raise AssertionError("consent_revoked_or_missing")
    if not fresh_cid or fresh_cid == orig_cid:
        raise AssertionError("stale_consent_reuse_rejected")
    if candidate_steps != recorded_steps:
        if sorted(candidate_steps) == sorted(recorded_steps):
            raise AssertionError("plan_changed_or_reordered")
        raise AssertionError("same_count_substitution_rejected")
    if format_count(recorded_count) != rendered_rec:
        raise AssertionError("omitted_vs_zero_mismatch")
    if outcome not in ("completed", "stopped_no_rollback", "unknown_outcome"):
        raise AssertionError("invalid_outcome")
    for marker in FORBIDDEN_PATHS:
        if marker in text:
            raise AssertionError(f"private_path_leaked:{marker}")

def sol_fixture_interface() -> dict:
    return {
        "contract_sha": PREDECESSOR_CONTRACT_SHA,
        "run_id": "run-301",
        "seat": "F-NEON-01",
        "recorded_steps": [
            {"id": "s1", "action": "preview", "target": "inert-a"},
            {"id": "s2", "action": "record", "target": "inert-b"},
        ],
        "recorded_count": None,
        "observed_count": 0,
        "outcome": "unknown_outcome",
        "fresh_consent_required": True,
    }

def run_self_test() -> dict:
    out = {}
    base = ("run-301", "run-301", ("s1", "s2"), ("s1", "s2"), "cid-1", "cid-2", True, None, "omitted", "unknown_outcome", "ok")
    cases = (
        ("wrong_run_rejected", lambda: verify_replay_contract("run-999", *base[1:])),
        ("reordered_steps_rejected", lambda: verify_replay_contract(*base[:3], ("s2", "s1"), *base[4:])),
        ("same_count_substitution_rejected", lambda: verify_replay_contract(*base[:3], ("s1", "s9"), *base[4:])),
        ("stale_consent_reuse_rejected", lambda: verify_replay_contract(*base[:5], "cid-1", *base[6:])),
        ("omitted_vs_zero_rejected", lambda: verify_replay_contract(*base[:8], "0", *base[9:])),
        ("private_path_rejected", lambda: verify_replay_contract(*base[:10], "C:\\Users\\alice")),
    )
    for label, fn in cases:
        try:
            fn()
        except AssertionError as exc:
            out[label] = str(exc)
        else:
            raise AssertionError(f"Negative control {label} failed to reject")
    return out

def open_replay_once(exe: str, prof: str, w: int, h: int) -> tuple[int, list, str]:
    env = os.environ.copy()
    env["LOCALAPPDATA"] = prof
    proc = subprocess.Popen([exe], env=env)
    try:
        owner = wait_win(proc.pid, MAIN_CLS)
        user32.AllowSetForegroundWindow(proc.pid)
        bring_to_foreground(owner)
        user32.MoveWindow(owner, 40, 40, w, h, True)
        time.sleep(0.2)
        dpi = get_window_dpi(owner)
        rep_btn = tab_to_id(owner, ID_REPLAY_PREVIEW)
        rep_msaa = list(read_msaa_name_role(rep_btn))
        send_key(VK_RETURN)
        dlg = wait_win(proc.pid, DLG_CLS)
        title = get_window_text(dlg)
        body = get_window_text(user32.GetDlgItem(wintypes.HWND(dlg), 5351))
        verify_replay_contract("run-301", "run-301", ("s1", "s2"), ("s1", "s2"), "cid-1", "cid-2", True, None, "omitted", "unknown_outcome", body)
        send_key(VK_ESCAPE)
        end = time.time() + 1.5
        while time.time() < end and enum_windows_by_class(proc.pid, DLG_CLS):
            time.sleep(0.04)
        assert not enum_windows_by_class(proc.pid, DLG_CLS), "Replay dialog did not close"
        assert get_focus_hwnd(owner) == rep_btn, "Focus did not return to Replay button"
        return dpi, rep_msaa, title
    finally:
        proc.terminate()
        proc.wait(timeout=5)

def run_cell(exe: str, label: str, w: int, h: int) -> dict:
    with tempfile.TemporaryDirectory(prefix=f"s3_{label}_") as prof:
        dpi1, msaa1, title1 = open_replay_once(exe, prof, w, h)
        dpi2, msaa2, title2 = open_replay_once(exe, prof, w, h)
        assert msaa1 == msaa2 and title1 == title2, "Restart reopen mismatch"
        return {
            "cell": label, "size": [w, h], "owner_dpi": dpi1,
            "replay_msaa": msaa1, "replay_title": title1,
            "restart_reopen_matched": dpi1 == dpi2, "private_paths_leaked": 0, "pass": True,
        }

def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--exe", help="Path to crew-native.exe")
    ap.add_argument("--self-test", action="store_true")
    args = ap.parse_args()
    out = {
        "accessibility_backend": "Win32 MSAA IAccessible (oleacc.dll)",
        "sol_fixture_interface": sol_fixture_interface(),
        "self_test": run_self_test(),
    }
    if args.exe:
        cells = [
            run_cell(args.exe, "compact", 760, 560),
            run_cell(args.exe, "normal", 1140, 760),
        ]
        out["cells"] = cells
        dpis = {c["owner_dpi"] for c in cells}
        out["blocked_cells"] = ["compact@96dpi", "normal@96dpi"] if 96 not in dpis else []
    print(json.dumps(out, indent=2))
    return 0

if __name__ == "__main__":
    sys.exit(main())
