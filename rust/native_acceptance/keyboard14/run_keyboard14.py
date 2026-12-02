"""Native Win32 keyboard-only + correction-7340532097 acceptance driver."""
from __future__ import annotations
import argparse
import ctypes
from ctypes import wintypes
import json
import os
import subprocess
import sys
import tempfile
import time
from uia_probe import (
    EXPECTED_ROADMAP, bring_to_foreground, enum_windows_by_class, get_focus_hwnd,
    get_window_dpi, get_window_text, read_msaa_name_role, send_key,
    send_pointer_click, user32, verify_accessibility_map,
)

VK_TAB, VK_RETURN, VK_ESCAPE, VK_SPACE = 0x09, 0x0D, 0x1B, 0x20
MAIN_CLS, DLG_CLS = "CrewNativeWorkbenchV1", "CrewRoadmapPreviewDialogV1"

def wait_win(pid: int, cls: str, timeout: float = 8.0) -> int:
    end = time.time() + timeout
    while time.time() < end:
        wins = enum_windows_by_class(pid, cls)
        if wins:
            return wins[0]
        time.sleep(0.05)
    raise TimeoutError(f"Window not found: {cls}")

def tab_to_id(owner: int, target_id: int, reverse: bool = False, max_steps: int = 100) -> int:
    for _ in range(max_steps):
        if user32.GetForegroundWindow() != owner:
            bring_to_foreground(owner)
        send_key(VK_TAB, shift=reverse)
        f = get_focus_hwnd(owner)
        if f and user32.GetDlgCtrlID(f) == target_id:
            return f
    cur = user32.GetDlgCtrlID(get_focus_hwnd(owner))
    raise AssertionError(f"Could not reach control {target_id} via {'Shift+' if reverse else ''}Tab (stuck at {cur})")

def run_self_test() -> dict:
    swapped = dict(EXPECTED_ROADMAP)
    swapped[5300], swapped[5301] = swapped[5301], swapped[5300]
    try:
        verify_accessibility_map(swapped, EXPECTED_ROADMAP)
    except AssertionError as exc:
        return {"negative_control_swapped_names": "rejected", "reason": str(exc)}
    raise AssertionError("Driver failed to reject swapped names with unchanged counts")

def run_cell(exe: str, label: str, w: int, h: int) -> dict:
    with tempfile.TemporaryDirectory(prefix=f"kb14_{label}_") as prof:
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
            # 1. Forward + reverse Tab order & MSAA accessibility check
            fwd_ids, msaa_map = [], {}
            for _ in range(70):
                send_key(VK_TAB)
                f = get_focus_hwnd(owner)
                if not f:
                    continue
                cid = user32.GetDlgCtrlID(f)
                if cid in fwd_ids:
                    break
                assert user32.IsWindowVisible(f), f"Focused control {cid} not visible"
                fwd_ids.append(cid)
                if cid in EXPECTED_ROADMAP:
                    msaa_map[cid] = read_msaa_name_role(f)
            verify_accessibility_map(msaa_map, EXPECTED_ROADMAP)
            send_key(VK_TAB, shift=True)
            rev_ok = get_focus_hwnd(owner) != 0
            # 2. Collapse/expand via keyboard & verify collapsed exclusion
            toggle_h = tab_to_id(owner, 110)
            send_key(VK_SPACE)
            time.sleep(0.1)
            collapsed_reached = []
            for _ in range(25):
                send_key(VK_TAB)
                cid = user32.GetDlgCtrlID(get_focus_hwnd(owner))
                if cid in EXPECTED_ROADMAP:
                    collapsed_reached.append(cid)
            assert not collapsed_reached, f"Collapsed roadmap reached: {collapsed_reached}"
            tab_to_id(owner, 110)
            send_key(VK_RETURN)
            time.sleep(0.1)
            # 3. Keyboard-only journey across all 6 roadmap entries
            titles, bodies, kb_passed = set(), set(), 0
            for idx, cid in enumerate(sorted(EXPECTED_ROADMAP)):
                invoker = tab_to_id(owner, cid)
                send_key(VK_RETURN if idx % 2 == 0 else VK_SPACE)
                dlg = wait_win(proc.pid, DLG_CLS)
                titles.add(get_window_text(dlg))
                body_h = user32.GetDlgItem(dlg, 5351)
                bodies.add(get_window_text(body_h))
                f_init = get_focus_hwnd(dlg)
                assert user32.GetParent(f_init) == dlg, "Initial focus not inside dialog"
                send_key(VK_TAB)
                assert user32.GetParent(get_focus_hwnd(dlg)) == dlg, "Tab escaped modal"
                send_key(VK_TAB, shift=True)
                assert user32.GetParent(get_focus_hwnd(dlg)) == dlg, "Shift+Tab escaped modal"
                send_key(ord("H"), ctrl=True)
                assert len(enum_windows_by_class(proc.pid, DLG_CLS)) == 1
                send_key(VK_ESCAPE if idx % 2 == 0 else VK_RETURN)
                end = time.time() + 1.0
                while time.time() < end and enum_windows_by_class(proc.pid, DLG_CLS):
                    time.sleep(0.04)
                assert not enum_windows_by_class(proc.pid, DLG_CLS), f"Dialog {idx} did not close"
                assert get_focus_hwnd(owner) == invoker, f"Focus did not return to {cid}"
                kb_passed += 1
            assert len(titles) == 6 and len(bodies) == 6
            # 4. Correction 7340532097: pointer-Close + reentry negative control
            obs = tab_to_id(owner, 5300)
            send_key(VK_RETURN)
            dlg = wait_win(proc.pid, DLG_CLS)
            dlg_dpi = get_window_dpi(dlg)
            user32.PostMessageW(owner, 0x0111, 5301, 0)
            time.sleep(0.12)
            assert len(enum_windows_by_class(proc.pid, DLG_CLS)) == 1, "Reentry opened 2nd dialog"
            assert user32.GetParent(get_focus_hwnd(dlg)) == dlg, "Reentry stole focus"
            close_h = user32.GetDlgItem(dlg, 2)
            rc_dlg, rc_btn = wintypes.RECT(), wintypes.RECT()
            user32.GetClientRect(dlg, ctypes.byref(rc_dlg))
            pt = wintypes.POINT(0, 0)
            user32.ClientToScreen(dlg, ctypes.byref(pt))
            user32.GetWindowRect(close_h, ctypes.byref(rc_btn))
            cx, cy = (rc_btn.left + rc_btn.right) // 2, (rc_btn.top + rc_btn.bottom) // 2
            assert pt.x <= rc_btn.left and rc_btn.right <= pt.x + rc_dlg.right
            assert pt.y <= rc_btn.top and rc_btn.bottom <= pt.y + rc_dlg.bottom
            assert user32.WindowFromPoint(wintypes.POINT(cx, cy)) == close_h
            send_pointer_click(cx, cy)
            time.sleep(0.1)
            assert not enum_windows_by_class(proc.pid, DLG_CLS), "Pointer Close failed"
            assert get_focus_hwnd(owner) == obs, "Pointer Close did not restore focus"
            return {
                "cell": label, "size": [w, h], "owner_dpi": owner_dpi, "dialog_dpi": dlg_dpi,
                "fwd_tab_count": len(fwd_ids), "rev_tab_ok": rev_ok,
                "keyboard_entries_passed": kb_passed, "pointer_close_ok": True, "reentry_blocked": True,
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
        out["blocked_cells"] = (
            ["compact@96dpi", "normal@96dpi"] if 96 not in dpis else []
        )
    print(json.dumps(out, indent=2))
    return 0

if __name__ == "__main__":
    sys.exit(main())
