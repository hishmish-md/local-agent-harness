"""Keyboard/focus/UI Automation checks for Home, Crew Runs and Settings."""

import ctypes
from ctypes import wintypes
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import time
from uuid import uuid4

from PIL import Image, ImageChops
import win32api
import win32event
import win32gui
import win32process
import win32service
import win32ui

from win32_driver import CrewNativeApp, enum_top_windows_for_pid, user32

TAB, ENTER, ESC, SPACE, RIGHT = 9, 13, 27, 32, 39


class GuiInfo(ctypes.Structure):
    _fields_ = [
        ("size", wintypes.DWORD),
        ("flags", wintypes.DWORD),
        *(
            (k, wintypes.HWND)
            for k in ("active", "focus", "capture", "menu", "move", "caret")
        ),
        ("rect", wintypes.RECT),
    ]


def until(read, name):
    end = time.monotonic() + 2.5
    while time.monotonic() < end:
        result = read()
        if result:
            return result
        time.sleep(0.025)
    raise AssertionError(name)


def focused(hwnd):
    info = GuiInfo()
    info.size = ctypes.sizeof(info)
    assert user32.GetGUIThreadInfo(
        user32.GetWindowThreadProcessId(hwnd, None), ctypes.byref(info)
    )
    return info.focus


def key(hwnd, code):
    assert user32.PostMessageW(hwnd, 0x0100, code, 1)
    assert user32.PostMessageW(hwnd, 0x0101, code, 0xC0000001)


def logical_focus(owner):
    current = focused(owner)
    while current and current != owner and win32gui.GetParent(current) != owner:
        current = win32gui.GetParent(current)
    return current if current != owner else None


def tab(owner):
    before = logical_focus(owner)
    target = focused(owner)
    assert before or target == owner, f"Focus left main window (actual HWND {target})"
    key(target, TAB)
    return until(
        lambda: after if (after := logical_focus(owner)) != before else None,
        f"Tab did not move focus from {win32gui.GetDlgCtrlID(before) if before else 'window'}",
    )


def bounds(owner, control):
    a, b, c, d = win32gui.GetWindowRect(control)
    left, top = win32gui.ScreenToClient(owner, (a, b))
    right, bottom = win32gui.ScreenToClient(owner, (c, d))
    return left, top, right, bottom


def reachable(owner, control):
    if (
        not control
        or not win32gui.IsWindowVisible(control)
        or not win32gui.IsWindowEnabled(control)
    ):
        return False
    x, y, r, b = bounds(owner, control)
    _, _, w, h = win32gui.GetClientRect(owner)
    return 0 <= x < r <= w and 0 <= y < b <= h


def tab_to(owner, target, skip=()):
    seen = set()
    while logical_focus(owner) != target:
        h = tab(owner)
        assert h not in skip, "Hidden or disabled control received keyboard focus"
        assert h not in seen, (
            f"Tab cycle cannot reach ID {win32gui.GetDlgCtrlID(target)}"
        )
        seen.add(h)
    assert reachable(owner, target), (
        f"Focus is clipped or hidden: ID {win32gui.GetDlgCtrlID(target)}"
    )


def image(hwnd):
    _, _, w, h = win32gui.GetClientRect(hwnd)
    win32gui.RedrawWindow(hwnd, None, None, 0x0185)
    dc = win32gui.GetDC(hwnd)
    src = win32ui.CreateDCFromHandle(dc)
    dst = src.CreateCompatibleDC()
    bmp = win32ui.CreateBitmap()
    bmp.CreateCompatibleBitmap(src, w, h)
    old = dst.SelectObject(bmp)
    try:
        assert user32.PrintWindow(hwnd, dst.GetSafeHdc(), 3)
        return Image.frombytes("RGB", (w, h), bmp.GetBitmapBits(True), "raw", "BGRX")
    finally:
        dst.SelectObject(old)
        win32gui.DeleteObject(bmp.GetHandle())
        dst.DeleteDC()
        del src
        win32gui.ReleaseDC(hwnd, dc)


def assert_focus_paint(owner, target, before):
    assert focused(owner) == target and reachable(owner, target)
    crop = bounds(owner, target)
    # Require changed pixels along all four edges, not a text/caret change.
    diff = ImageChops.difference(before.crop(crop), image(owner).crop(crop))
    w, h = diff.size
    sides = [(0, 0, w, 8), (0, h - 8, w, h), (0, 0, 8, h), (w - 8, 0, w, h)]
    assert all(diff.crop(s).getbbox() for s in sides), (
        f"No distinct focus border for ID {win32gui.GetDlgCtrlID(target)}"
    )


def names(handles):
    script = r"""
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, Accessibility
Add-Type -ReferencedAssemblies Accessibility -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using Accessibility;
public static class Access11 {
  [DllImport("oleacc.dll")]
  static extern int AccessibleObjectFromWindow(IntPtr hwnd, uint id, ref Guid iid,
    [MarshalAs(UnmanagedType.Interface)] out IAccessible obj);
  public static object[] Read(IntPtr hwnd) {
    Guid id = typeof(IAccessible).GUID;
    IAccessible a;
    Marshal.ThrowExceptionForHR(AccessibleObjectFromWindow(hwnd, 0xFFFFFFFC, ref id, out a));
    return new object[]{a.get_accName(0), a.get_accRole(0), a.get_accState(0)};
  }
}
'@
$rows = foreach ($n in $env:ACCESS11_HWND.Split(',')) {
  $h = [IntPtr][Int64]$n
  $a = [Windows.Automation.AutomationElement]::FromHandle($h).Current
  $ms = [Access11]::Read($h)
  [ordered]@{ name = $a.Name; role = $a.ControlType.ProgrammaticName; keyboard = $a.IsKeyboardFocusable;
    msaa_name = $ms[0]; msaa_role = $ms[1]; msaa_state = $ms[2] }
}
ConvertTo-Json -InputObject @($rows) -Compress
"""
    env = dict(os.environ, ACCESS11_HWND=",".join(map(str, handles)))
    data = subprocess.check_output(
        [
            "powershell.exe",
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            script,
        ],
        env=env,
        encoding="utf-8",
        timeout=15,
        creationflags=subprocess.CREATE_NO_WINDOW,
    )
    rows = json.loads(data)
    assert len(rows) == len(handles)
    return rows


def normalized(label):
    return " ".join((label or "").replace("&", "").split())


def verify_names(owner, expected):
    handles = [win32gui.GetDlgItem(owner, cid) for cid in expected]
    assert all(handles)
    rows = names(handles)
    for (cid, (label, role)), row in zip(expected.items(), rows, strict=True):
        msaa_roles = {"Button": 43, "ComboBox": 46, "Slider": 51}
        assert (
            normalized(label) in normalized(row["msaa_name"])
            and row["msaa_role"] == msaa_roles[role]
            and row["msaa_state"] & 0x100000
        ), (cid, label, row)
    return len(rows)


def exercise(exe, alias, system_dpi=False):
    desk = win32service.GetThreadDesktop(win32api.GetCurrentThreadId())
    user32.GetUserObjectInformationW.argtypes = [
        wintypes.HANDLE,
        ctypes.c_int,
        wintypes.LPVOID,
        wintypes.DWORD,
        wintypes.LPVOID,
    ]
    buf = ctypes.create_unicode_buffer(256)
    assert (
        user32.GetUserObjectInformationW(int(desk), 2, buf, ctypes.sizeof(buf), None)
        and buf.value == alias
    )
    if system_dpi:
        assert user32.SetProcessDPIAware(), (
            "Could not set matching awareness for QA coordinates"
        )
    for var in tuple(os.environ):
        if var.startswith(("CREW_", "PYTHONPATH", "PYTHONHOME")):
            os.environ.pop(var, None)
    app = CrewNativeApp(exe)
    try:
        owner = app.start()
        user32.GetDpiForWindow.argtypes = [wintypes.HWND]
        user32.GetDpiForWindow.restype = wintypes.UINT
        dpi = user32.GetDpiForWindow(owner)
        assert dpi, "Could not measure actual window DPI"
        if system_dpi:
            assert dpi > 96 and dpi == user32.GetDpiForSystem(), (
                f"Higher system DPI was not measured (window={dpi})"
            )
        win32gui.MoveWindow(owner, 0, 0, 1120, 820, True)

        def find(cid):
            return user32.GetDlgItem(owner, cid)

        names_count = verify_names(
            owner,
            {
                100: ("Home  Chat", "Button"),
                101: ("Crew Runs", "Button"),
                108: ("Settings", "Button"),
                422: ("View sample Stop receipt", "Button"),
            },
        )
        unavailable = find(411)
        # The populated editor starts visible. Cancel it before testing hidden focus.
        cancel = find(421)
        tab_to(owner, cancel, (unavailable,))
        win32gui.SendMessage(cancel, 0x00F5, 0, 0)  # BM_CLICK sets up the hidden-control check.
        hidden = find(419)
        until(lambda: not win32gui.IsWindowVisible(hidden), "Name editor did not close")
        assert unavailable and not win32gui.IsWindowEnabled(unavailable)
        assert hidden and not win32gui.IsWindowVisible(hidden)
        assert not reachable(owner, unavailable) and not reachable(owner, hidden)
        opener = find(422)
        before = image(owner)
        tab_to(owner, opener, (unavailable, hidden))
        assert_focus_paint(owner, opener, before)
        key(opener, ENTER)
        modal = until(
            lambda: next(
                (
                    h
                    for h in enum_top_windows_for_pid(app.proc.pid)
                    if win32gui.GetWindowText(h) == "Sample Stop receipt"
                ),
                None,
            ),
            "Sample keyboard entry failed",
        )
        close = win32gui.GetDlgItem(modal, 1)
        assert focused(owner) == close
        names_count += verify_names(modal, {1: ("Close", "Button")})
        key(close, ESC)
        until(
            lambda: not win32gui.IsWindow(modal) and focused(owner) == opener,
            "Sample keyboard return failed",
        )
        toggle = find(110)
        tab_to(owner, toggle, (unavailable, hidden))
        key(toggle, SPACE)
        until(
            lambda: win32gui.GetWindowText(toggle) == "Expand rail",
            "Rail keyboard collapse failed",
        )
        win32gui.MoveWindow(owner, 0, 0, 760, 520, True)
        compact = win32gui.GetClientRect(owner)[2:]
        crew = find(101)
        before = image(owner)
        tab_to(owner, crew)
        assert_focus_paint(owner, crew, before)
        key(crew, SPACE)
        until(lambda: find(944), "Crew keyboard entry failed")
        names_count += verify_names(
            owner,
            {
                110: ("Expand rail", "Button"),
                922: ("Coder", "Button"),
                923: ("Chief", "Button"),
                936: ("Start demo run", "Button"),
            },
        )
        chief = find(923)
        before = image(owner)
        tab_to(owner, chief)
        assert_focus_paint(owner, chief, before)
        key(chief, ENTER)
        until(
            lambda: "Selected" in app.find_child_by_id(923).text,
            "Chief keyboard selection failed",
        )
        settings = find(108)
        tab_to(owner, settings)
        key(settings, SPACE)
        until(
            lambda: find(764) and find(769) and find(765),
            "Settings keyboard entry failed",
        )
        names_count += verify_names(
            owner,
            {
                758: ("Tint:", "ComboBox"),
                769: ("Custom hue", "Slider"),
                765: ("Reset Tint to Violet", "Button"),
            },
        )
        hue = find(769)
        tab_to(owner, hue, (find(762), find(763), find(766)))
        key(hue, RIGHT)
        until(
            lambda: user32.SendMessageW(hue, 0x0400, 0, 0) == 296,
            "Slider keyboard step failed",
        )
        reset = find(765)
        before = image(owner)
        tab_to(owner, reset, (find(762), find(763), find(766)))
        assert_focus_paint(owner, reset, before)
        key(reset, SPACE)
        until(
            lambda: user32.SendMessageW(hue, 0x0400, 0, 0) == 295,
            "Tint keyboard reset failed",
        )
        home = find(100)
        tab_to(owner, home)
        key(home, SPACE)
        until(lambda: find(448) and find(400), "Keyboard return to Home failed")
        assert focused(owner) == home
        print(
            json.dumps(
                {
                    "exe_sha256": hashlib.sha256(exe.read_bytes()).hexdigest(),
                    "window_dpi": dpi,
                    "compact_client": compact,
                    "higher_dpi_observed": dpi > 96,
                    "collapsed_rail": True,
                    "msaa_named_controls": names_count,
                    "focus_paint_controls": 4,
                    "unreachable_negative": [
                        "disabled Home suggestion",
                        "hidden name editor",
                    ],
                    "input_origin": "programmatic_posted_win32_keys",
                }
            ),
            flush=True,
        )
    finally:
        app.close()


def main():
    args = sys.argv[1:]
    system_dpi = args[-1:] == ["--system-dpi"]
    if system_dpi:
        args.pop()
    if len(args) not in (1, 2):
        return 2
    exe = Path(args[0]).resolve(strict=True)
    if len(args) == 2:
        exercise(exe, args[1], system_dpi)
        return 0
    alias = "CrewAccessQA_" + uuid4().hex
    desktop = win32service.CreateDesktop(alias, 0, 0x000F01FF, None)
    try:
        startup = win32process.STARTUPINFO()
        startup.lpDesktop = "winsta0\\" + alias
        extra = ["--system-dpi"] if system_dpi else []
        cmd = subprocess.list2cmdline(
            [sys.executable, "-B", __file__, str(exe), alias, *extra]
        )
        process, thread, _, _ = win32process.CreateProcess(
            None, cmd, None, None, False, 0, None, None, startup
        )
        try:
            if win32event.WaitForSingleObject(process, 60000) != 0:
                win32process.TerminateProcess(process, 2)
                raise TimeoutError("Private desktop QA timed out")
            return int(win32process.GetExitCodeProcess(process))
        finally:
            thread.Close()
            process.Close()
    finally:
        desktop.CloseDesktop()


if __name__ == "__main__":
    raise SystemExit(main())
