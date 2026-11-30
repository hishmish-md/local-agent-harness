"""Verify native Settings paint and persistence, not just the selected label."""

import ctypes
from ctypes import wintypes
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
from uuid import uuid4

from PIL import Image
import win32api
import win32event
import win32gui
import win32process
import win32service
import win32ui

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[3] / "native_acceptance"))
from win32_driver import CrewNativeApp, user32  # noqa: E402

CASE_HUE = 187
RAIL = (15, 17, 23)
PRESETS = ("violet", "cobalt", "mint", "slate", "sunset", "rose")
UNRELATED = {
    "displayName": "Fixture Tester",
    "defaultAgent": "Auditor",
    "backdropMode": "minimal",
    "chatHistory": [
        {
            "role": "user",
            "agent": "Auditor",
            "text": "Fixture note",
            "suggestedView": None,
            "suggestedCommands": [],
        }
    ],
    "skillDrafts": [],
}


def verify_private_desktop(alias):
    desk = win32service.GetThreadDesktop(win32api.GetCurrentThreadId())
    user32.GetUserObjectInformationW.argtypes = [
        wintypes.HANDLE,
        ctypes.c_int,
        wintypes.LPVOID,
        wintypes.DWORD,
        wintypes.LPVOID,
    ]
    name = ctypes.create_unicode_buffer(256)
    assert user32.GetUserObjectInformationW(
        int(desk), 2, name, ctypes.sizeof(name), None
    )
    assert name.value == alias
    flags = (ctypes.c_uint32 * (4 if ctypes.sizeof(ctypes.c_void_p) == 8 else 3))()
    flags[0] = ctypes.sizeof(flags)
    assert user32.SystemParametersInfoW(
        0x0042, flags[0], flags, 0
    )  # SPI_GETHIGHCONTRAST
    assert flags[1] & 1 == 0, (
        "System high contrast overrides application tint; pixel check not applicable"
    )


def capture(hwnd):
    w, h = win32gui.GetClientRect(hwnd)[2:]
    win32gui.RedrawWindow(hwnd, None, None, 0x0185)
    dc = win32gui.GetDC(hwnd)
    src = win32ui.CreateDCFromHandle(dc)
    dst = src.CreateCompatibleDC()
    bitmap = win32ui.CreateBitmap()
    bitmap.CreateCompatibleBitmap(src, w, h)
    old = dst.SelectObject(bitmap)
    try:
        assert user32.PrintWindow(hwnd, dst.GetSafeHdc(), 3)
        return Image.frombytes("RGB", (w, h), bitmap.GetBitmapBits(True), "raw", "BGRX")
    finally:
        dst.SelectObject(old)
        win32gui.DeleteObject(bitmap.GetHandle())
        dst.DeleteDC()
        del src
        win32gui.ReleaseDC(hwnd, dc)


def assert_painted(hwnd, crop, hex_color):
    channels = bytes.fromhex(hex_color[1:])
    expected = tuple(
        (base * 86 + tint * 14 + 50) // 100
        for base, tint in zip(RAIL, channels, strict=True)
    )
    tile = capture(hwnd).crop(crop)
    colors = tile.getcolors(tile.width * tile.height)
    assert colors and max(colors)[1] == expected, (
        f"Rail pixel mismatch for {hex_color}: expected {expected}, observed {colors}"
    )
    return expected


def control(app, cid, cls):
    obj = app.find_child_by_id(cid)
    assert obj and obj.visible and obj.class_name.lower() == cls.lower(), (
        f"Missing visible {cls} control {cid}"
    )
    return obj


def send_key(hwnd, key):
    user32.SendMessageW(hwnd, 0x0100, key, 1)
    user32.SendMessageW(hwnd, 0x0101, key, 0xC0000001)


def rail_crop(app):
    nav = control(app, 108, "Button")
    x, y = win32gui.ScreenToClient(app.main_hwnd, nav.rect[:2])
    return (x + nav.width - 25, y + 10, x + nav.width - 14, y + 18)


def start_settings(app):
    hwnd = app.start()
    win32gui.MoveWindow(hwnd, 0, 0, 1456, 1039, True)
    app.click_button(108)
    return hwnd, rail_crop(app)


def close_for_restart(app):
    assert user32.PostMessageW(app.main_hwnd, 0x0010, 0, 0)
    assert app.proc.wait(timeout=5.0) == 0
    app.proc = None
    app.main_hwnd = None


def saved(path, preset, hue=None):
    prefs = json.loads(path.read_bytes())
    assert prefs.pop("tintPreset") == preset
    actual = prefs.pop("tintHue", None)
    assert type(actual) is type(hue) and actual == hue, (actual, hue)
    assert prefs == UNRELATED, "A preference outside tint changed"


def exercise(exe, alias):
    verify_private_desktop(alias)
    for key in tuple(os.environ):
        if key.startswith(("CREW_", "PYTHONPATH", "PYTHONHOME")):
            os.environ.pop(key, None)
    oracle = json.loads(
        subprocess.check_output(["node", str(HERE / "oracle.cjs")], timeout=5)
    )
    app = CrewNativeApp(exe)
    prefs = app.session_dir / "local_appdata" / "CrewNative" / "workbench_prefs.json"
    prefs.parent.mkdir(parents=True)
    prefs.write_text(
        json.dumps({**UNRELATED, "tintPreset": "violet"}), encoding="utf-8"
    )
    try:
        hwnd, crop = start_settings(app)
        combo = control(app, 758, "ComboBox").hwnd
        # These keyboard messages go to the real combo; no CB_SETCURSEL or synthetic WM_COMMAND.
        send_key(combo, 0x24)  # VK_HOME
        preset_colors = {}
        for i, name in enumerate(PRESETS):
            if i:
                send_key(combo, 0x28)  # VK_DOWN
            assert user32.SendMessageW(combo, 0x0147, 0, 0) == i  # CB_GETCURSEL
            saved(prefs, name)
            preset_colors[name] = assert_painted(
                hwnd, crop, oracle["presets"][name]["hex"]
            )
        slider = control(app, 769, "msctls_trackbar32").hwnd
        send_key(slider, 0x24)
        for _ in range(6):
            send_key(slider, 0x22)  # VK_NEXT (Page Down, 30 degrees)
        for _ in range(7):
            send_key(slider, 0x27)  # VK_RIGHT
        assert user32.SendMessageW(slider, 0x0400, 0, 0) == CASE_HUE  # TBM_GETPOS
        saved(prefs, "custom", CASE_HUE)
        desired = oracle["hues"][CASE_HUE]
        painted = assert_painted(hwnd, crop, desired)
        # Keep the selected control/state fixed and ensure a wrong rendered color claim fails.
        try:
            assert_painted(hwnd, crop, oracle["presets"]["violet"]["hex"])
        except AssertionError as err:
            assert "Rail pixel mismatch" in str(err)
        else:
            raise AssertionError("Wrong accent control passed")
        close_for_restart(app)
        hwnd, crop = start_settings(app)
        slider = control(app, 769, "msctls_trackbar32").hwnd
        assert user32.SendMessageW(slider, 0x0400, 0, 0) == CASE_HUE
        saved(prefs, "custom", CASE_HUE)
        assert assert_painted(hwnd, crop, desired) == painted
        app.click_button(765)
        saved(prefs, "violet")
        default = oracle["presets"]["violet"]["hex"]
        assert_painted(hwnd, crop, default)
        close_for_restart(app)
        hwnd, crop = start_settings(app)
        saved(prefs, "violet")
        slider = control(app, 769, "msctls_trackbar32").hwnd
        assert user32.SendMessageW(slider, 0x0400, 0, 0) == oracle["defaultHue"]
        assert_painted(hwnd, crop, default)
        print(
            json.dumps(
                {
                    "exe_sha256": hashlib.sha256(exe.read_bytes()).hexdigest(),
                    "input_origin": "programmatic_command",
                    "presets_painted": preset_colors,
                    "custom_hue": CASE_HUE,
                    "custom_hex": desired,
                    "observed_rail_rgb": painted,
                    "restart_count": 2,
                    "default_hex": default,
                    "unrelated_preferences_unchanged": True,
                    "wrong_color_rejected": True,
                }
            ),
            flush=True,
        )
    finally:
        app.close()


def main():
    if len(sys.argv) not in (2, 3):
        return 2
    exe = Path(sys.argv[1]).resolve(strict=True)
    if len(sys.argv) == 3:
        exercise(exe, sys.argv[2])
        return 0
    alias = "SettingsQA_" + uuid4().hex
    desktop = win32service.CreateDesktop(alias, 0, 0x000F01FF, None)
    try:
        startup = win32process.STARTUPINFO()
        startup.lpDesktop = "winsta0\\" + alias
        cmd = subprocess.list2cmdline([sys.executable, "-B", __file__, str(exe), alias])
        proc, thread, _, _ = win32process.CreateProcess(
            None, cmd, None, None, False, 0, None, None, startup
        )
        try:
            if win32event.WaitForSingleObject(proc, 60000) != 0:
                win32process.TerminateProcess(proc, 2)
                raise TimeoutError("Settings test timed out")
            return int(win32process.GetExitCodeProcess(proc))
        finally:
            thread.Close()
            proc.Close()
    finally:
        desktop.CloseDesktop()


if __name__ == "__main__":
    raise SystemExit(main())
