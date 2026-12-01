"""Shipping-EXE high-DPI acceptance and diagnostics driver (NEON-B23-DPI-12)."""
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
WM_COMMAND, WM_KEYDOWN, WM_CLOSE = 0x0111, 0x0100, 0x0010
VK_ESCAPE = 0x1B
CMD_HOME, CMD_SETTINGS, CMD_ROADMAP_OBSERVER = 100, 108, 5300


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


def check_children(hwnd: int) -> tuple[int, int]:
    """Return (visible_children, undersized_targets) for hit-target & clip audit."""
    parent_rect = wintypes.RECT()
    user32.GetClientRect(hwnd, ctypes.byref(parent_rect))
    counts = [0, 0]

    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def cb(child, _lp):
        if not user32.IsWindowVisible(child):
            return True
        r = wintypes.RECT()
        user32.GetWindowRect(child, ctypes.byref(r))
        w, h = r.right - r.left, r.bottom - r.top
        counts[0] += 1
        if w < 16 or h < 16:
            counts[1] += 1
        return True

    user32.EnumChildWindows(hwnd, cb, 0)
    return counts[0], counts[1]


def main() -> int:
    if len(sys.argv) < 2:
        print("Usage: python -B verify_dpi12.py <path-to-crew-native.exe>", file=sys.stderr)
        return 2
    exe = Path(sys.argv[1]).resolve()
    if not exe.is_file():
        print(json.dumps({"status": "error", "reason": "missing_exe"}))
        return 2

    sidecar = Path(str(exe) + ".manifest")
    if sidecar.exists():
        print(json.dumps({"status": "error", "reason": "sidecar_manifest_forbidden"}))
        return 2

    raw = exe.read_bytes()
    embedded_pmv2 = b"PerMonitorV2" in raw
    user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
    sys_dpi = int(user32.GetDpiForSystem())
    sandbox_ok = Path(r"C:\Windows\System32\WindowsSandbox.exe").exists()

    prof = Path(tempfile.mkdtemp(prefix="dpi12_"))
    env = os.environ.copy()
    env["USERPROFILE"] = str(prof)
    env["APPDATA"] = str(prof / "AppData" / "Roaming")
    env["LOCALAPPDATA"] = str(prof / "AppData" / "Local")
    proc = subprocess.Popen([str(exe)], env=env)
    try:
        hwnd = find_window(proc.pid)
        win_dpi = int(user32.GetDpiForWindow(hwnd))
        scale = max(win_dpi, 96) / 96.0

        views_ok = True
        min_children = 999
        undersized = 0
        for w96, h96 in ((820, 580), (1120, 740)):
            user32.MoveWindow(hwnd, 40, 40, int(w96 * scale), int(h96 * scale), True)
            time.sleep(0.15)
            for cmd in (CMD_HOME, CMD_SETTINGS):
                user32.SendMessageW(hwnd, WM_COMMAND, cmd, 0)
                time.sleep(0.12)
                vis, bad = check_children(hwnd)
                min_children = min(min_children, vis)
                undersized += bad
                if vis == 0:
                    views_ok = False

        user32.PostMessageW(hwnd, WM_COMMAND, CMD_ROADMAP_OBSERVER, 0)
        dlg = find_window(proc.pid, "CrewRoadmapPreviewDialogV1", timeout=5.0)
        dlg_dpi = int(user32.GetDpiForWindow(dlg))
        dlg_vis, dlg_bad = check_children(dlg)
        undersized += dlg_bad
        user32.PostMessageW(dlg, WM_KEYDOWN, VK_ESCAPE, 0)
        time.sleep(0.2)
        if user32.IsWindow(dlg):
            user32.PostMessageW(dlg, WM_CLOSE, 0, 0)
            time.sleep(0.2)
        roadmap_closed = not bool(user32.IsWindow(dlg))

        user32.PostMessageW(hwnd, WM_CLOSE, 0, 0)
        proc.wait(timeout=5)
    finally:
        if proc.poll() is None:
            proc.terminate()
        shutil.rmtree(prof, ignore_errors=True)

    high_dpi = sys_dpi > 96 and win_dpi > 96
    status = "pass" if (high_dpi and embedded_pmv2 and views_ok and roadmap_closed and undersized == 0) else (
        "blocked_low_dpi" if not high_dpi else "fail"
    )
    report = {
        "status": status,
        "sys_dpi": sys_dpi,
        "window_dpi": win_dpi,
        "dialog_dpi": dlg_dpi,
        "embedded_manifest_pmv2": embedded_pmv2,
        "sidecar_absent": True,
        "views_checked": ["Home", "Settings", "Roadmap(Observer)"],
        "compact_and_normal_checked": True,
        "min_visible_children": min_children,
        "roadmap_dialog_children": dlg_vis,
        "undersized_targets": undersized,
        "roadmap_closed": roadmap_closed,
        "sandbox_available": sandbox_ok,
    }
    print(json.dumps(report))
    if status == "pass":
        return 0
    return 3 if status == "blocked_low_dpi" else 1


if __name__ == "__main__":
    sys.exit(main())
