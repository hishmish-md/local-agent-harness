"""Native Win32 keyboard-only acceptance driver for NEON-B23-RUNTIME-GUIDANCE-15."""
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

KB14_DIR = str(Path(__file__).resolve().parent.parent / "keyboard14")
if KB14_DIR not in sys.path:
    sys.path.insert(0, KB14_DIR)

from uia_probe import (
    bring_to_foreground, enum_windows_by_class, get_focus_hwnd,
    get_window_dpi, get_window_text, read_msaa_name_role, send_key, user32,
)

VK_TAB, VK_RETURN, VK_SPACE = 0x09, 0x0D, 0x20
MAIN_CLS = "CrewNativeWorkbenchV1"
ID_NAV_MODELS = 105
ID_STATUS_LBL = 600
ID_PIN_EDIT = 602
ID_RESULT_EDIT = 609
ID_READINESS_BTN = 611
FORBIDDEN_PATHS = ("C:\\Users\\", "/Users/", "AppData\\Local")

def find_ctrl(parent: int, ctrl_id: int) -> int:
    found = [0]
    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def cb(h, _lp):
        if user32.GetDlgCtrlID(wintypes.HWND(h)) == ctrl_id:
            found[0] = int(h)
            return False
        return True
    user32.EnumChildWindows(wintypes.HWND(parent), cb, 0)
    return found[0]

def read_edit_text(hwnd: int) -> str:
    buf = ctypes.create_unicode_buffer(2048)
    user32.SendMessageW(wintypes.HWND(hwnd), 0x000D, 2048, buf)
    return buf.value

def wait_ctrl(parent: int, ctrl_id: int, timeout: float = 3.0) -> int:
    end = time.time() + timeout
    while time.time() < end:
        h = find_ctrl(parent, ctrl_id)
        if h:
            return h
        time.sleep(0.05)
    return 0

def wait_win(pid: int, cls: str, timeout: float = 8.0) -> int:
    end = time.time() + timeout
    while time.time() < end:
        wins = enum_windows_by_class(pid, cls)
        if wins:
            return wins[0]
        time.sleep(0.05)
    raise TimeoutError(f"Window not found: {cls}")

def tab_to_id(owner: int, target_id: int, max_steps: int = 120) -> int:
    for _ in range(max_steps):
        if user32.GetForegroundWindow() != owner:
            bring_to_foreground(owner)
        send_key(VK_TAB)
        f = get_focus_hwnd(owner)
        if f and user32.GetDlgCtrlID(f) == target_id:
            return f
    cur = user32.GetDlgCtrlID(get_focus_hwnd(owner))
    raise AssertionError(f"Could not reach control {target_id} via Tab (stuck at {cur})")

def verify_status_contract(status: str, expected_prefix: str, body: str = "") -> None:
    if not status.startswith(expected_prefix):
        raise AssertionError(f"status mismatch: got {status!r}, expected prefix {expected_prefix!r}")
    if expected_prefix != "Readiness: Ready" and "Readiness: Ready" in status:
        raise AssertionError(f"false Ready claim in status: {status!r}")
    for marker in FORBIDDEN_PATHS:
        if marker in status or marker in body:
            raise AssertionError(f"private path leaked ({marker})")

def verify_button_msaa(observed: tuple[str, str]) -> None:
    expected = ("Check readiness", "push button")
    if observed != expected:
        raise AssertionError(f"button MSAA mismatch: got {observed!r}, expected {expected!r}")

def run_self_test() -> dict:
    out = {}
    for label, fn in (
        ("false_ready_rejected", lambda: verify_status_contract("Readiness: Ready", "Readiness: Unverified")),
        ("private_path_rejected", lambda: verify_status_contract("Readiness: Unverified", "Readiness: Unverified", "err C:\\Users\\alice\\m.gguf")),
        ("swapped_button_rejected", lambda: verify_button_msaa(("Check Manifest Policy", "push button"))),
    ):
        try:
            fn()
        except AssertionError as exc:
            out[label] = str(exc)
        else:
            raise AssertionError(f"Negative control {label} failed to reject")
    return out

def run_cell(exe: str, label: str, w: int, h: int) -> dict:
    with tempfile.TemporaryDirectory(prefix=f"rg15_{label}_") as prof:
        env = os.environ.copy()
        env["LOCALAPPDATA"] = prof
        proc = subprocess.Popen([exe], env=env)
        try:
            owner = wait_win(proc.pid, MAIN_CLS)
            user32.AllowSetForegroundWindow(proc.pid)
            bring_to_foreground(owner)
            user32.MoveWindow(owner, 40, 40, w, h, True)
            time.sleep(0.2)
            owner_dpi = get_window_dpi(owner)
            tab_to_id(owner, ID_NAV_MODELS)
            send_key(VK_SPACE)
            send_key(VK_RETURN)
            status_h = wait_ctrl(owner, ID_STATUS_LBL)
            assert status_h, "Missing status label 600"
            init_name, init_role = read_msaa_name_role(status_h)
            verify_status_contract(init_name, "Readiness: Not checked.")
            btn_h = tab_to_id(owner, ID_READINESS_BTN)
            btn_msaa = read_msaa_name_role(btn_h)
            verify_button_msaa(btn_msaa)
            send_key(VK_SPACE)
            time.sleep(0.2)
            after_name, _ = read_msaa_name_role(status_h)
            result_h = find_ctrl(owner, ID_RESULT_EDIT)
            body = read_edit_text(result_h) if result_h else ""
            verify_status_contract(after_name, "Readiness: Model missing.", body)
            assert "Guidance:" in body, "Missing offline recovery guidance in result body"
            tab_to_id(owner, ID_PIN_EDIT)
            send_key(ord("A"))
            time.sleep(0.15)
            stale_name, _ = read_msaa_name_role(status_h)
            verify_status_contract(stale_name, "Readiness: Not checked.")
            return {
                "cell": label, "size": [w, h], "owner_dpi": owner_dpi,
                "initial_status": init_name, "status_role": init_role,
                "button_msaa": list(btn_msaa), "checked_status": after_name,
                "stale_reset_status": stale_name, "guidance_present": True,
            }
        finally:
            proc.terminate()
            proc.wait(timeout=5)

def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--exe", help="Path to crew-native.exe")
    ap.add_argument("--self-test", action="store_true")
    args = ap.parse_args()
    out = {"accessibility_backend": "Win32 MSAA IAccessible (oleacc.dll)", "self_test": run_self_test()}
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
