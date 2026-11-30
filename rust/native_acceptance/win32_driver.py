"""Windows Win32 native GUI test driver using ctypes (no external dependencies)."""

from __future__ import annotations

import ctypes
from ctypes import wintypes
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time
from dataclasses import dataclass

user32 = ctypes.WinDLL("user32", use_last_error=True)
kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)

# Win32 constants
WM_CLOSE = 0x0010
WM_COMMAND = 0x0111
BM_CLICK = 0x00F5

BROWSER_CHILD_CLASSES = (
    "Chrome_WidgetWin_0",
    "Chrome_WidgetWin_1",
    "Chrome_RenderWidgetHostHWND",
    "Internet Explorer_Server",
    "MozillaWindowClass",
    "WebView2",
    "EdgeWebView2",
    "CefBrowserWindow",
)

# Callback type for EnumWindows / EnumChildWindows
WNDENUMPROC = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)

# Configure ctypes signatures for 64-bit safety
user32.EnumWindows.argtypes = [WNDENUMPROC, wintypes.LPARAM]
user32.EnumWindows.restype = wintypes.BOOL

user32.EnumChildWindows.argtypes = [wintypes.HWND, WNDENUMPROC, wintypes.LPARAM]
user32.EnumChildWindows.restype = wintypes.BOOL

user32.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
user32.GetWindowThreadProcessId.restype = wintypes.DWORD

user32.IsWindow.argtypes = [wintypes.HWND]
user32.IsWindow.restype = wintypes.BOOL

user32.IsWindowVisible.argtypes = [wintypes.HWND]
user32.IsWindowVisible.restype = wintypes.BOOL

user32.GetClassNameW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
user32.GetClassNameW.restype = ctypes.c_int

user32.GetWindowTextLengthW.argtypes = [wintypes.HWND]
user32.GetWindowTextLengthW.restype = ctypes.c_int

user32.GetWindowTextW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
user32.GetWindowTextW.restype = ctypes.c_int

user32.GetDlgCtrlID.argtypes = [wintypes.HWND]
user32.GetDlgCtrlID.restype = ctypes.c_int

user32.GetDlgItem.argtypes = [wintypes.HWND, ctypes.c_int]
user32.GetDlgItem.restype = wintypes.HWND

user32.GetWindowRect.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.RECT)]
user32.GetWindowRect.restype = wintypes.BOOL

user32.SendMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
user32.SendMessageW.restype = ctypes.c_ssize_t

user32.PostMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
user32.PostMessageW.restype = wintypes.BOOL


@dataclass(frozen=True)
class ChildControl:
    hwnd: int
    class_name: str
    ctrl_id: int
    text: str
    visible: bool
    rect: tuple[int, int, int, int]

    @property
    def width(self) -> int:
        return self.rect[2] - self.rect[0]

    @property
    def height(self) -> int:
        return self.rect[3] - self.rect[1]


def get_class_name(hwnd: int) -> str:
    buf = ctypes.create_unicode_buffer(256)
    length = user32.GetClassNameW(hwnd, buf, len(buf))
    return buf.value[:length] if length > 0 else ""


def get_window_text(hwnd: int) -> str:
    length = user32.GetWindowTextLengthW(hwnd)
    if length <= 0:
        return ""
    buf = ctypes.create_unicode_buffer(length + 1)
    copied = user32.GetWindowTextW(hwnd, buf, len(buf))
    return buf.value[:copied] if copied > 0 else ""


def get_window_rect(hwnd: int) -> tuple[int, int, int, int]:
    rect = wintypes.RECT()
    if not user32.GetWindowRect(hwnd, ctypes.byref(rect)):
        return (0, 0, 0, 0)
    return (rect.left, rect.top, rect.right, rect.bottom)


def enum_top_windows_for_pid(pid: int) -> list[int]:
    matches: list[int] = []

    @WNDENUMPROC
    def callback(hwnd: int, _lparam: int) -> bool:
        proc_id = wintypes.DWORD(0)
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(proc_id))
        if proc_id.value == pid:
            matches.append(int(hwnd))
        return True

    user32.EnumWindows(callback, 0)
    return matches


def enum_child_controls(parent_hwnd: int) -> list[ChildControl]:
    children: list[ChildControl] = []

    @WNDENUMPROC
    def callback(hwnd: int, _lparam: int) -> bool:
        children.append(
            ChildControl(
                hwnd=int(hwnd),
                class_name=get_class_name(hwnd),
                ctrl_id=int(user32.GetDlgCtrlID(hwnd)),
                text=get_window_text(hwnd),
                visible=bool(user32.IsWindowVisible(hwnd)),
                rect=get_window_rect(hwnd),
            )
        )
        return True

    user32.EnumChildWindows(parent_hwnd, callback, 0)
    return children


class CrewNativeApp:
    """Manages an isolated instance of crew-native.exe and Win32 interactions."""

    def __init__(self, exe_path: Path) -> None:
        self.exe_path = Path(exe_path).resolve()
        if not self.exe_path.is_file():
            raise FileNotFoundError(f"Executable not found: {self.exe_path}")
        self.session_dir = Path(tempfile.mkdtemp(prefix="crew_native_acceptance_"))
        self.proc: subprocess.Popen[bytes] | None = None
        self.main_hwnd: int | None = None

    def start(self, timeout: float = 10.0) -> int:
        env = os.environ.copy()
        appdata = self.session_dir / "appdata"
        local_appdata = self.session_dir / "local_appdata"
        home = self.session_dir / "home"
        for d in (appdata, local_appdata, home):
            d.mkdir(parents=True, exist_ok=True)

        env["APPDATA"] = str(appdata)
        env["LOCALAPPDATA"] = str(local_appdata)
        env["USERPROFILE"] = str(home)
        env["HOME"] = str(home)
        env["XDG_DATA_HOME"] = str(local_appdata)
        env["CREW_SESSION_DIR"] = str(self.session_dir)

        self.proc = subprocess.Popen(
            [str(self.exe_path)],
            cwd=str(self.session_dir),
            env=env,
        )

        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            if self.proc.poll() is not None:
                raise RuntimeError(
                    f"crew-native.exe exited prematurely with code {self.proc.returncode}"
                )
            for hwnd in enum_top_windows_for_pid(self.proc.pid):
                if user32.IsWindowVisible(hwnd) and get_class_name(hwnd) == "CrewNativeWorkbenchV1":
                    self.main_hwnd = hwnd
                    return hwnd
            time.sleep(0.05)

        raise TimeoutError("Timed out waiting for visible CrewNativeWorkbenchV1 window")

    def children(self) -> list[ChildControl]:
        assert self.main_hwnd is not None
        return enum_child_controls(self.main_hwnd)

    def find_child_by_id(self, ctrl_id: int) -> ChildControl | None:
        assert self.main_hwnd is not None
        hwnd = user32.GetDlgItem(self.main_hwnd, ctrl_id)
        if not hwnd:
            return None
        return ChildControl(
            hwnd=int(hwnd),
            class_name=get_class_name(hwnd),
            ctrl_id=ctrl_id,
            text=get_window_text(hwnd),
            visible=bool(user32.IsWindowVisible(hwnd)),
            rect=get_window_rect(hwnd),
        )

    def click_button(self, ctrl_id: int) -> None:
        child = self.find_child_by_id(ctrl_id)
        if child is None:
            raise AssertionError(f"Expected child button with control ID {ctrl_id}, but none was found")
        user32.SendMessageW(child.hwnd, BM_CLICK, 0, 0)

    def send_wm_command(self, ctrl_id: int) -> None:
        assert self.main_hwnd is not None
        user32.SendMessageW(self.main_hwnd, WM_COMMAND, ctrl_id, 0)

    def static_texts(self) -> list[str]:
        return [c.text for c in self.children() if c.class_name.lower() == "static"]

    def close(self) -> None:
        try:
            if self.main_hwnd and user32.IsWindow(self.main_hwnd):
                user32.PostMessageW(self.main_hwnd, WM_CLOSE, 0, 0)
            if self.proc is not None and self.proc.poll() is None:
                try:
                    self.proc.wait(timeout=3.0)
                except subprocess.TimeoutExpired:
                    self.proc.terminate()
                    self.proc.wait(timeout=3.0)
        finally:
            self.main_hwnd = None
            self.proc = None
            shutil.rmtree(self.session_dir, ignore_errors=True)
