"""Win32 MSAA (oleacc.dll IAccessible) & real-input helpers for keyboard14."""
from __future__ import annotations
import ctypes
from ctypes import wintypes
import time

user32 = ctypes.windll.user32
oleacc = ctypes.windll.oleacc
ole32 = ctypes.windll.ole32

OBJID_CLIENT = 0xFFFFFFFC
CHILDID_SELF = 0
VT_I4 = 3
ROLE_NAMES = {18: "dialog", 41: "text", 42: "text", 43: "push button"}
EXPECTED_ROADMAP = {
    5300: ("Observer", "push button"),
    5301: ("Replay", "push button"),
    5302: ("Qualify", "push button"),
    5303: ("Runtime", "push button"),
    5304: ("Vision", "push button"),
    5305: ("Rollback", "push button"),
}

class GUID(ctypes.Structure):
    _fields_ = [("Data1", wintypes.DWORD), ("Data2", wintypes.WORD),
                ("Data3", wintypes.WORD), ("Data4", ctypes.c_ubyte * 8)]

IID_IACCESSIBLE = GUID(0x618736E0, 0x3C3D, 0x11CF, (ctypes.c_ubyte * 8)(0x81, 0x0C, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71))

class VARIANT(ctypes.Structure):
    _fields_ = [("vt", wintypes.USHORT), ("r1", wintypes.USHORT),
                ("r2", wintypes.USHORT), ("r3", wintypes.USHORT),
                ("val", ctypes.c_longlong), ("pad", ctypes.c_longlong)]

class GUITHREADINFO(ctypes.Structure):
    _fields_ = [("cbSize", wintypes.DWORD), ("flags", wintypes.DWORD),
                ("hwndActive", wintypes.HWND), ("hwndFocus", wintypes.HWND),
                ("hwndCapture", wintypes.HWND), ("hwndMenuOwner", wintypes.HWND),
                ("hwndMoveSize", wintypes.HWND), ("hwndCaret", wintypes.HWND),
                ("rcCaret", wintypes.RECT)]

class KEYBDINPUT(ctypes.Structure):
    _fields_ = [("wVk", wintypes.WORD), ("wScan", wintypes.WORD),
                ("dwFlags", wintypes.DWORD), ("time", wintypes.DWORD),
                ("dwExtraInfo", ctypes.c_size_t)]

class MOUSEINPUT(ctypes.Structure):
    _fields_ = [("dx", wintypes.LONG), ("dy", wintypes.LONG),
                ("mouseData", wintypes.DWORD), ("dwFlags", wintypes.DWORD),
                ("time", wintypes.DWORD), ("dwExtraInfo", ctypes.c_size_t)]

class _INPUTUNION(ctypes.Union):
    _fields_ = [("ki", KEYBDINPUT), ("mi", MOUSEINPUT)]

class INPUT(ctypes.Structure):
    _fields_ = [("type", wintypes.DWORD), ("u", _INPUTUNION)]

def bring_to_foreground(hwnd: int) -> None:
    fg = user32.GetForegroundWindow()
    fg_tid = user32.GetWindowThreadProcessId(fg, None) if fg else 0
    tgt_tid = user32.GetWindowThreadProcessId(hwnd, None)
    my_tid = ctypes.windll.kernel32.GetCurrentThreadId()
    if fg_tid and fg_tid != my_tid:
        user32.AttachThreadInput(my_tid, fg_tid, True)
    if tgt_tid and tgt_tid != my_tid:
        user32.AttachThreadInput(my_tid, tgt_tid, True)
    user32.ShowWindow(hwnd, 9)
    user32.BringWindowToTop(hwnd)
    user32.SetForegroundWindow(hwnd)
    if tgt_tid and tgt_tid != my_tid:
        user32.AttachThreadInput(my_tid, tgt_tid, False)
    if fg_tid and fg_tid != my_tid:
        user32.AttachThreadInput(my_tid, fg_tid, False)

def get_window_dpi(hwnd: int) -> int:
    return int(user32.GetDpiForWindow(hwnd))

def get_window_text(hwnd: int) -> str:
    buf = ctypes.create_unicode_buffer(512)
    user32.GetWindowTextW(hwnd, buf, 512)
    return buf.value

def get_focus_hwnd(owner_hwnd: int) -> int:
    tid = user32.GetWindowThreadProcessId(owner_hwnd, None)
    info = GUITHREADINFO(cbSize=ctypes.sizeof(GUITHREADINFO))
    return int(info.hwndFocus or 0) if user32.GetGUIThreadInfo(tid, ctypes.byref(info)) else 0

def read_msaa_name_role(hwnd: int) -> tuple[str, str]:
    ole32.CoInitialize(None)
    pacc = ctypes.c_void_p()
    hr = oleacc.AccessibleObjectFromWindow(wintypes.HWND(hwnd), OBJID_CLIENT, ctypes.byref(IID_IACCESSIBLE), ctypes.byref(pacc))
    if hr != 0 or not pacc.value:
        return ("", "unknown")
    vtable = ctypes.cast(ctypes.cast(pacc, ctypes.POINTER(ctypes.c_void_p))[0], ctypes.POINTER(ctypes.c_void_p))
    var_self = VARIANT(vt=VT_I4, val=CHILDID_SELF)
    bstr = ctypes.c_wchar_p()
    get_name = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p, VARIANT, ctypes.POINTER(ctypes.c_wchar_p))(vtable[10])
    name = bstr.value if get_name(pacc, var_self, ctypes.byref(bstr)) == 0 and bstr.value else ""
    var_role = VARIANT()
    get_role = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p, VARIANT, ctypes.POINTER(VARIANT))(vtable[13])
    role_id = int(var_role.val & 0xFFFFFFFF) if get_role(pacc, var_self, ctypes.byref(var_role)) == 0 else -1
    release = ctypes.WINFUNCTYPE(ctypes.c_ulong, ctypes.c_void_p)(vtable[2])
    release(pacc)
    return (name, ROLE_NAMES.get(role_id, f"role_{role_id}"))

def send_key(vk: int, shift: bool = False, ctrl: bool = False) -> None:
    seq = []
    if shift:
        seq.append(INPUT(type=1, u=_INPUTUNION(ki=KEYBDINPUT(wVk=0x10))))
    if ctrl:
        seq.append(INPUT(type=1, u=_INPUTUNION(ki=KEYBDINPUT(wVk=0x11))))
    seq.append(INPUT(type=1, u=_INPUTUNION(ki=KEYBDINPUT(wVk=vk))))
    seq.append(INPUT(type=1, u=_INPUTUNION(ki=KEYBDINPUT(wVk=vk, dwFlags=2))))
    if ctrl:
        seq.append(INPUT(type=1, u=_INPUTUNION(ki=KEYBDINPUT(wVk=0x11, dwFlags=2))))
    if shift:
        seq.append(INPUT(type=1, u=_INPUTUNION(ki=KEYBDINPUT(wVk=0x10, dwFlags=2))))
    for item in seq:
        user32.SendInput(1, ctypes.byref(item), ctypes.sizeof(INPUT))
        time.sleep(0.01)
    time.sleep(0.04)

def send_pointer_click(x: int, y: int) -> None:
    sw, sh = user32.GetSystemMetrics(0), user32.GetSystemMetrics(1)
    nx, ny = int(x * 65535 / max(1, sw - 1)), int(y * 65535 / max(1, sh - 1))
    ev = (INPUT * 3)(
        INPUT(type=0, u=_INPUTUNION(mi=MOUSEINPUT(dx=nx, dy=ny, dwFlags=0x8001))),
        INPUT(type=0, u=_INPUTUNION(mi=MOUSEINPUT(dx=nx, dy=ny, dwFlags=0x8002))),
        INPUT(type=0, u=_INPUTUNION(mi=MOUSEINPUT(dx=nx, dy=ny, dwFlags=0x8004))),
    )
    user32.SendInput(3, ev, ctypes.sizeof(INPUT))
    time.sleep(0.08)

def enum_windows_by_class(pid: int, cls: str) -> list[int]:
    out: list[int] = []
    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def cb(h, _lp):
        wpid = wintypes.DWORD()
        user32.GetWindowThreadProcessId(h, ctypes.byref(wpid))
        if wpid.value == pid and user32.IsWindowVisible(h):
            buf = ctypes.create_unicode_buffer(128)
            user32.GetClassNameW(h, buf, 128)
            if buf.value == cls:
                out.append(int(h))
        return True
    user32.EnumWindows(cb, 0)
    return out

def verify_accessibility_map(observed: dict[int, tuple[str, str]], expected: dict[int, tuple[str, str]]) -> None:
    if set(observed.keys()) != set(expected.keys()):
        raise AssertionError(f"control id mismatch: {sorted(observed)} != {sorted(expected)}")
    for cid, exp in expected.items():
        if observed[cid] != exp:
            raise AssertionError(f"accessibility mismatch for {cid}: got {observed[cid]}, expected {exp}")
