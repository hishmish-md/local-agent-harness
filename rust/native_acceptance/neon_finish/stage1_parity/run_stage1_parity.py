"""Stage 1 Native Parity & Accessibility runner (9 screens + 6 read-only previews)."""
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

HERE = Path(__file__).resolve().parent
ACC_ROOT = HERE.parent.parent
for p in (str(HERE), str(ACC_ROOT / "keyboard14"), str(ACC_ROOT / "runtime_guidance15")):
    if p not in sys.path:
        sys.path.insert(0, p)

from inventory import (
    PREVIEWS, SCREENS, expected_preview_msaa, expected_screen_msaa,
    run_self_test, verify_named_map,
)
from uia_probe import (
    bring_to_foreground, enum_windows_by_class, get_focus_hwnd,
    get_window_dpi, get_window_text, read_msaa_name_role, send_key, user32,
)
from run_runtime_guidance15 import (
    MAIN_CLS, VK_RETURN, VK_SPACE, tab_to_id, wait_win,
)

VK_TAB, VK_ESCAPE = 0x09, 0x1B
DLG_CLS = "CrewRoadmapPreviewDialogV1"

def visible_children_summary(owner: int) -> tuple[int, int]:
    rc_own = wintypes.RECT()
    user32.GetClientRect(wintypes.HWND(owner), ctypes.byref(rc_own))
    pt = wintypes.POINT(0, 0)
    user32.ClientToScreen(wintypes.HWND(owner), ctypes.byref(pt))
    vis, zero_area = [0], [0]
    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def cb(h, _lp):
        if user32.IsWindowVisible(wintypes.HWND(h)):
            vis[0] += 1
            rc = wintypes.RECT()
            user32.GetWindowRect(wintypes.HWND(h), ctypes.byref(rc))
            if rc.right <= rc.left or rc.bottom <= rc.top:
                zero_area[0] += 1
        return True
    user32.EnumChildWindows(wintypes.HWND(owner), cb, 0)
    return vis[0], zero_area[0]

def run_cell(exe: str, label: str, w: int, h: int) -> dict:
    with tempfile.TemporaryDirectory(prefix=f"s1_{label}_") as prof:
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
            screen_msaa, screen_results = {}, []
            for cid in sorted(SCREENS):
                slug, _lbl = SCREENS[cid]
                btn_h = tab_to_id(owner, cid)
                msaa = read_msaa_name_role(btn_h)
                screen_msaa[cid] = msaa
                send_key(VK_SPACE)
                send_key(VK_RETURN)
                time.sleep(0.12)
                vis_cnt, zero_cnt = visible_children_summary(owner)
                assert vis_cnt > 0 and zero_cnt == 0, f"Screen {slug} layout invalid ({vis_cnt}, {zero_cnt})"
                screen_results.append({
                    "id": cid, "slug": slug, "msaa": list(msaa),
                    "visible_children": vis_cnt, "zero_area_children": zero_cnt, "pass": True,
                })
            verify_named_map("screen", screen_msaa, expected_screen_msaa())
            # Return to Home & verify all 6 read-only roadmap previews
            tab_to_id(owner, 100)
            send_key(VK_SPACE)
            send_key(VK_RETURN)
            time.sleep(0.15)
            preview_msaa, preview_results, titles, bodies = {}, [], set(), set()
            for idx, cid in enumerate(sorted(PREVIEWS)):
                slug, _lbl = PREVIEWS[cid]
                inv = tab_to_id(owner, cid)
                msaa = read_msaa_name_role(inv)
                preview_msaa[cid] = msaa
                send_key(VK_RETURN if idx % 2 == 0 else VK_SPACE)
                dlg = wait_win(proc.pid, DLG_CLS)
                title = get_window_text(dlg)
                body_h = user32.GetDlgItem(wintypes.HWND(dlg), 5351)
                body = get_window_text(body_h)
                titles.add(title)
                bodies.add(body)
                send_key(VK_TAB)
                assert user32.GetParent(get_focus_hwnd(dlg)) == dlg, f"Modal trap failed on {slug}"
                send_key(VK_ESCAPE if idx % 2 == 0 else VK_RETURN)
                end = time.time() + 1.5
                while time.time() < end and enum_windows_by_class(proc.pid, DLG_CLS):
                    time.sleep(0.04)
                assert not enum_windows_by_class(proc.pid, DLG_CLS), f"Preview {slug} did not close"
                assert get_focus_hwnd(owner) == inv, f"Focus did not return to {slug}"
                preview_results.append({"id": cid, "slug": slug, "msaa": list(msaa), "title": title, "pass": True})
            verify_named_map("preview", preview_msaa, expected_preview_msaa())
            assert len(titles) == 6 and len(bodies) == 6, "Duplicate preview title or body"
            return {
                "cell": label, "size": [w, h], "owner_dpi": dpi,
                "screens_passed": len(screen_results), "previews_passed": len(preview_results),
                "screens": screen_results, "previews": preview_results,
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
