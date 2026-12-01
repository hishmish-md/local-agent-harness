"""Dedicated responsive roadmap acceptance driver (NEON-B23-ROADMAP-RESPONSIVE-13)."""
import ctypes
from ctypes import wintypes
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time

user32 = ctypes.windll.user32
gdi32 = ctypes.windll.gdi32
WM_GETFONT, WM_KEYDOWN, WM_CLOSE, BM_CLICK = 0x0031, 0x0100, 0x0010, 0x00F5
VK_ESCAPE, VK_RETURN = 0x1B, 0x0D
TOGGLE_ID, BASE_CMD, ID_BODY = 110, 5300, 5351
EXPECTED_TITLES = ["Observer", "Replay", "Qualification", "Runtime", "Vision", "Rollback"]


class GUITHREADINFO(ctypes.Structure):
    _fields_ = [
        ("cbSize", wintypes.DWORD), ("flags", wintypes.DWORD),
        ("hwndActive", wintypes.HWND), ("hwndFocus", wintypes.HWND),
        ("hwndCapture", wintypes.HWND), ("hwndMenuOwner", wintypes.HWND),
        ("hwndMoveSize", wintypes.HWND), ("hwndCaret", wintypes.HWND),
        ("rcCaret", wintypes.RECT),
    ]


def find_window(pid: int, cls_filter: str | None = None, timeout: float = 8.0) -> int:
    deadline = time.time() + timeout
    found: list[int] = []

    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def cb(hwnd, _lp):
        if not user32.IsWindowVisible(hwnd):
            return True
        p = wintypes.DWORD()
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(p))
        if p.value != pid:
            return True
        buf = ctypes.create_unicode_buffer(128)
        user32.GetClassNameW(hwnd, buf, 128)
        if cls_filter is None or buf.value == cls_filter:
            found.append(hwnd)
            return False
        return True

    while time.time() < deadline:
        found.clear()
        user32.EnumWindows(cb, 0)
        if found:
            return found[0]
        time.sleep(0.05)
    raise TimeoutError(f"Window not found pid={pid} cls={cls_filter}")


def get_text(hwnd: int) -> str:
    n = user32.GetWindowTextLengthW(hwnd)
    buf = ctypes.create_unicode_buffer(n + 2)
    user32.GetWindowTextW(hwnd, buf, n + 2)
    return buf.value


def center_hit_matches(parent: int, child: int) -> bool:
    r = wintypes.RECT()
    user32.GetWindowRect(child, ctypes.byref(r))
    pt = wintypes.POINT((r.left + r.right) // 2, (r.top + r.bottom) // 2)
    user32.ScreenToClient(parent, ctypes.byref(pt))
    hit = user32.ChildWindowFromPointEx(parent, pt, 0x0001 | 0x0002)
    return int(hit) == int(child)


def caption_fits(btn: int) -> bool:
    txt = get_text(btn)
    cr = wintypes.RECT()
    user32.GetClientRect(btn, ctypes.byref(cr))
    dc = user32.GetDC(btn)
    try:
        font = user32.SendMessageW(btn, WM_GETFONT, 0, 0)
        old = gdi32.SelectObject(dc, ctypes.c_void_p(font)) if font else None
        sz = wintypes.SIZE()
        gdi32.GetTextExtentPoint32W(dc, txt, len(txt), ctypes.byref(sz))
        if old:
            gdi32.SelectObject(dc, old)
        return sz.cx <= (cr.right - cr.left) and sz.cy <= (cr.bottom - cr.top)
    finally:
        user32.ReleaseDC(btn, dc)


def gui_focus(hwnd: int) -> int:
    tid = user32.GetWindowThreadProcessId(hwnd, None)
    info = GUITHREADINFO(cbSize=ctypes.sizeof(GUITHREADINFO))
    user32.GetGUIThreadInfo(tid, ctypes.byref(info))
    return int(info.hwndFocus or 0)


def main() -> int:
    if len(sys.argv) < 2:
        print("Usage: python3 -B verify_roadmap_responsive.py <crew-native.exe>", file=sys.stderr)
        return 2
    exe = Path(sys.argv[1]).resolve()
    if not exe.is_file() or Path(str(exe) + ".manifest").exists():
        print(json.dumps({"status": "error", "reason": "missing_exe_or_sidecar_present"}))
        return 2

    user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
    sys_dpi = int(user32.GetDpiForSystem())
    prof = Path(tempfile.mkdtemp(prefix="rm13_"))
    env = {**os.environ, "USERPROFILE": str(prof), "APPDATA": str(prof / "AppData" / "Roaming"), "LOCALAPPDATA": str(prof / "AppData" / "Local")}
    proc = subprocess.Popen([str(exe)], env=env)
    try:
        hwnd = find_window(proc.pid)
        win_dpi = int(user32.GetDpiForWindow(hwnd))
        scale = max(win_dpi, 96) / 96.0
        toggle = user32.GetDlgItem(hwnd, TOGGLE_ID)
        btns = [user32.GetDlgItem(hwnd, BASE_CMD + i) for i in range(6)]

        hit_pass = clip_pass = collapsed_pass = expand_pass = 0
        for w96, h96 in ((1120, 740), (820, 580)):
            user32.MoveWindow(hwnd, 30, 30, int(w96 * scale), int(h96 * scale), True)
            time.sleep(0.15)
            for b in btns:
                hit_pass += int(center_hit_matches(hwnd, b))
                clip_pass += int(caption_fits(b))
            user32.SendMessageW(toggle, BM_CLICK, 0, 0)
            time.sleep(0.15)
            if all(not user32.IsWindowVisible(b) and not user32.IsWindowEnabled(b) for b in btns):
                collapsed_pass += 1
            if center_hit_matches(hwnd, toggle):
                user32.SendMessageW(toggle, BM_CLICK, 0, 0)
                time.sleep(0.15)
                if all(user32.IsWindowVisible(b) and user32.IsWindowEnabled(b) for b in btns):
                    expand_pass += 1

        modal_owner_disabled = modal_reenabled = focus_returns = 0
        titles_seen: set[str] = set()
        bodies_seen: set[str] = set()
        for idx, b in enumerate(btns):
            user32.PostMessageW(b, BM_CLICK, 0, 0)
            dlg = find_window(proc.pid, "CrewRoadmapPreviewDialogV1", timeout=5.0)
            modal_owner_disabled += int(user32.IsWindowEnabled(hwnd) == 0)
            title = get_text(dlg)
            body = get_text(user32.GetDlgItem(dlg, ID_BODY))
            if EXPECTED_TITLES[idx].lower() in title.lower():
                titles_seen.add(title)
            if body:
                bodies_seen.add(body)
            key = VK_ESCAPE if idx % 2 == 0 else VK_RETURN
            user32.PostMessageW(dlg, WM_KEYDOWN, key, 0)
            time.sleep(0.18)
            if user32.IsWindow(dlg):
                user32.PostMessageW(dlg, WM_CLOSE, 0, 0)
                time.sleep(0.18)
            modal_reenabled += int(user32.IsWindowEnabled(hwnd) != 0 and not user32.IsWindow(dlg))
            focus_returns += int(gui_focus(hwnd) == int(b))

        user32.PostMessageW(hwnd, WM_CLOSE, 0, 0)
        proc.wait(timeout=5)
    finally:
        if proc.poll() is None:
            proc.terminate()
        shutil.rmtree(prof, ignore_errors=True)

    ok = (hit_pass == 12 and clip_pass == 12 and collapsed_pass == 2 and expand_pass == 2
          and modal_owner_disabled == 6 and modal_reenabled == 6 and focus_returns == 6
          and len(titles_seen) == 6 and len(bodies_seen) == 6)
    matrix = {
        "dpi_96": "PASS" if (win_dpi == 96 and ok) else ("BLOCKED" if win_dpi != 96 else "FAIL"),
        "dpi_gt_96": "PASS" if (win_dpi > 96 and ok) else ("BLOCKED" if win_dpi <= 96 else "FAIL"),
    }
    print(json.dumps({
        "status": "pass" if ok else "fail", "sys_dpi": sys_dpi, "window_dpi": win_dpi,
        "matrix": matrix, "center_hits": f"{hit_pass}/12", "captions_fit": f"{clip_pass}/12",
        "collapsed_isolated": f"{collapsed_pass}/2", "expand_restored": f"{expand_pass}/2",
        "modal_owner_disabled": f"{modal_owner_disabled}/6", "modal_reenabled": f"{modal_reenabled}/6",
        "focus_returns": f"{focus_returns}/6", "distinct_titles": len(titles_seen),
        "distinct_bodies": len(bodies_seen),
    }))
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
