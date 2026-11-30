"""Private desktop launch and synthetic preference readback for lifecycle QA."""

import ctypes
from ctypes import wintypes
import os
from pathlib import Path
import subprocess
import sys
import time
from uuid import uuid4

import win32api
import win32event
import win32gui
import win32process
import win32service

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from win32_driver import enum_top_windows_for_pid, user32  # noqa: E402

NAME = "Synthetic Lifecycle Operator"
DESKTOP_PREFIX = "CrewLifecycleQA_"


def verify_desktop(alias: str) -> None:
    desktop = win32service.GetThreadDesktop(win32api.GetCurrentThreadId())
    name = ctypes.create_unicode_buffer(256)
    user32.GetUserObjectInformationW.argtypes = [
        wintypes.HANDLE,
        ctypes.c_int,
        wintypes.LPVOID,
        wintypes.DWORD,
        wintypes.LPVOID,
    ]
    if not (
        alias.startswith(DESKTOP_PREFIX)
        and user32.GetUserObjectInformationW(
            int(desktop), 2, name, ctypes.sizeof(name), None
        )
        and name.value == alias
    ):
        raise RuntimeError("private_desktop_unverified")


def find_window(process: subprocess.Popen[bytes]) -> int:
    stop = time.monotonic() + 10
    while time.monotonic() < stop and process.poll() is None:
        for hwnd in enum_top_windows_for_pid(process.pid):
            if (
                win32gui.IsWindowVisible(hwnd)
                and win32gui.GetClassName(hwnd) == "CrewNativeWorkbenchV1"
            ):
                return hwnd
        time.sleep(0.05)
    raise RuntimeError("native_window_not_observed")


def display_name(window: int, first: bool) -> None:
    win32gui.MoveWindow(window, 0, 0, 1120, 820, True)

    def click(cid: int) -> None:
        button = win32gui.GetDlgItem(window, cid)
        if not win32gui.IsWindowVisible(button) or not win32gui.IsWindowEnabled(button):
            raise RuntimeError("expected_home_control_unreachable")
        win32gui.SendMessageTimeout(button, 0xF5, 0, 0, 2, 2000)

    if first:
        click(418)
        editor = win32gui.GetDlgItem(window, 419)
        if not win32gui.IsWindowVisible(editor):
            raise RuntimeError("expected_home_editor_unreachable")
        value = ctypes.create_unicode_buffer(NAME)
        win32gui.SendMessageTimeout(editor, 0x000C, 0, ctypes.addressof(value), 2, 2000)
        click(420)
    greeting = win32gui.GetDlgItem(window, 400)
    buf = ctypes.create_unicode_buffer(1024)
    user32.SendMessageW(greeting, 0x000D, len(buf), ctypes.addressof(buf))
    if NAME not in buf.value:
        raise RuntimeError("saved_name_not_observed")


def launch(exe: Path, profile: Path, *, first: bool = False) -> None:
    # Do not inherit the operator's Crew/model/trace settings, home, or temp directories.
    keep = {
        "SYSTEMROOT",
        "WINDIR",
        "SYSTEMDRIVE",
        "COMSPEC",
        "NUMBER_OF_PROCESSORS",
        "PROCESSOR_ARCHITECTURE",
    }
    env = {k: v for k, v in os.environ.items() if k.upper() in keep}
    env["PATH"] = str(Path(env["SYSTEMROOT"]) / "System32")
    for keys, name in [
        (("APPDATA",), "roaming"),
        (("LOCALAPPDATA", "XDG_DATA_HOME"), "local"),
        (("HOME", "USERPROFILE"), "home"),
        (("TMP", "TEMP", "TMPDIR"), "temp"),
    ]:
        folder = profile / name
        folder.mkdir(exist_ok=True)
        env.update(dict.fromkeys(keys, str(folder)))
    env["CREW_SESSION_DIR"] = str(profile)
    with subprocess.Popen(
        [str(exe)],
        cwd=exe.parent,
        env=env,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    ) as proc:
        hwnd = None
        try:
            hwnd = find_window(proc)
            display_name(hwnd, first)
        finally:
            if hwnd and win32gui.IsWindow(hwnd):
                win32gui.PostMessage(hwnd, 0x0010, 0, 0)
            if not hwnd and proc.poll() is None:
                proc.terminate()
            try:
                code = proc.wait(timeout=4)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait(timeout=4)
                raise RuntimeError("native_exit_timed_out") from None
        if code != 0:
            raise RuntimeError("native_exit_nonzero")


def isolated() -> int:
    alias = DESKTOP_PREFIX + uuid4().hex
    desktop = win32service.CreateDesktop(alias, 0, 0x000F01FF, None)
    try:
        startup = win32process.STARTUPINFO()
        startup.lpDesktop = "winsta0\\" + alias
        cmd = subprocess.list2cmdline(
            [sys.executable, "-B", *sys.argv, "--desktop", alias]
        )
        proc, thread, _, _ = win32process.CreateProcess(
            None, cmd, None, None, False, 0, None, None, startup
        )
        try:
            if win32event.WaitForSingleObject(proc, 120000) != 0:
                win32process.TerminateProcess(proc, 2)
                raise RuntimeError("lifecycle_worker_timed_out")
            return int(win32process.GetExitCodeProcess(proc))
        finally:
            thread.Close()
            proc.Close()
    finally:
        desktop.CloseDesktop()
