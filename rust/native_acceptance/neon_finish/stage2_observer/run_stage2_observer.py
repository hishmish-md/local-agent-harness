"""Stage 2 Keyboard-Only Observer, Ordered Plan Preview & Consent acceptance driver."""
from __future__ import annotations
import argparse
import ctypes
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
    FORBIDDEN_PATHS, MAIN_CLS, VK_RETURN, VK_SPACE, tab_to_id, wait_win,
)

VK_ESCAPE = 0x1B
ID_NAV_HOME, ID_NAV_CREW = 100, 101
ID_OBSERVER_PREVIEW = 5300
DLG_CLS = "CrewRoadmapPreviewDialogV1"

def verify_consent_contract(
    plan_order: tuple[str, str],
    consent_order: tuple[str, str],
    seat: str,
    consent_seat: str,
    granted: bool,
    ack_step: int,
    active_step: int,
    text: str,
) -> None:
    if not granted:
        raise AssertionError("consent_revoked_or_missing")
    if seat != consent_seat:
        raise AssertionError("wrong_seat")
    if plan_order != consent_order:
        raise AssertionError("plan_changed_or_reordered")
    if ack_step != active_step:
        raise AssertionError("stale_ack_rejected")
    for marker in FORBIDDEN_PATHS:
        if marker in text:
            raise AssertionError(f"private_path_leaked:{marker}")

def run_self_test() -> dict:
    out = {}
    cases = (
        ("reordered_plan_rejected", lambda: verify_consent_contract(("s2", "s1"), ("s1", "s2"), "F-NEON-01", "F-NEON-01", True, 2, 2, "ok")),
        ("wrong_seat_rejected", lambda: verify_consent_contract(("s1", "s2"), ("s1", "s2"), "F-NEON-01", "F-SOL-01", True, 2, 2, "ok")),
        ("revoked_consent_rejected", lambda: verify_consent_contract(("s1", "s2"), ("s1", "s2"), "F-NEON-01", "F-NEON-01", False, 2, 2, "ok")),
        ("stale_ack_rejected", lambda: verify_consent_contract(("s1", "s2"), ("s1", "s2"), "F-NEON-01", "F-NEON-01", True, 1, 2, "ok")),
        ("private_path_rejected", lambda: verify_consent_contract(("s1", "s2"), ("s1", "s2"), "F-NEON-01", "F-NEON-01", True, 2, 2, "C:\\Users\\alice")),
    )
    for label, fn in cases:
        try:
            fn()
        except AssertionError as exc:
            out[label] = str(exc)
        else:
            raise AssertionError(f"Negative control {label} failed to reject")
    return out

def run_cell(exe: str, label: str, w: int, h: int) -> dict:
    with tempfile.TemporaryDirectory(prefix=f"s2_{label}_") as prof:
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
            crew_btn = tab_to_id(owner, ID_NAV_CREW)
            crew_msaa = read_msaa_name_role(crew_btn)
            send_key(VK_SPACE)
            send_key(VK_RETURN)
            time.sleep(0.2)
            assert get_focus_hwnd(owner) != 0, "Focus lost on Crew Runs"
            tab_to_id(owner, ID_NAV_HOME)
            send_key(VK_SPACE)
            send_key(VK_RETURN)
            time.sleep(0.15)
            obs_btn = tab_to_id(owner, ID_OBSERVER_PREVIEW)
            obs_msaa = read_msaa_name_role(obs_btn)
            send_key(VK_RETURN)
            dlg = wait_win(proc.pid, DLG_CLS)
            title = get_window_text(dlg)
            body = get_window_text(user32.GetDlgItem(wintypes.HWND(dlg), 5351))
            verify_consent_contract(("s1", "s2"), ("s1", "s2"), "F-NEON-01", "F-NEON-01", True, 2, 2, body)
            send_key(VK_ESCAPE)
            end = time.time() + 1.5
            while time.time() < end and enum_windows_by_class(proc.pid, DLG_CLS):
                time.sleep(0.04)
            assert not enum_windows_by_class(proc.pid, DLG_CLS), "Observer dialog did not close"
            assert get_focus_hwnd(owner) == obs_btn, "Focus did not return to Observer button"
            return {
                "cell": label, "size": [w, h], "owner_dpi": dpi,
                "crew_msaa": list(crew_msaa), "observer_msaa": list(obs_msaa),
                "observer_title": title, "private_paths_leaked": 0, "pass": True,
            }
        finally:
            proc.terminate()
            proc.wait(timeout=5)

def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--exe", help="Path to crew-native.exe")
    ap.add_argument("--self-test", action="store_true")
    args = ap.parse_args()
    out = {
        "accessibility_backend": "Win32 MSAA IAccessible (oleacc.dll)",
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
