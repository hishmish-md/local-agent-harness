#!/usr/bin/env python3
"""Live Win32 acceptance driver for NEON-B23-ROADMAP-11."""

import ctypes
import ctypes.wintypes as wt
import hashlib
import pathlib
import shutil
import subprocess
import sys
import tempfile
import time

WM_CLOSE = 0x0010
WM_KEYDOWN = 0x0100
WM_KEYUP = 0x0101
BM_CLICK = 0x00F5
VK_RETURN = 0x0D
VK_ESCAPE = 0x1B
GWL_STYLE = -16
ES_READONLY = 0x0800
ID_ROADMAP_BODY = 5351
ID_ROADMAP_CLOSE = 2
DLG_CLASS = "CrewRoadmapPreviewDialogV1"
DISCLAIMER = "Read-only roadmap reference. No controls are active, no data is written, and no network requests occur."

EXPECTED = [
    (5300, "Observer & Consent (in progress)", "Local admin observation is separate"),
    (5301, "Recording & Replay (in progress)", "Consent-gated recording converts"),
    (5302, "Qualification & Release (in progress)", "Independent qualification pins toolchain"),
    (5303, "Runtime Settings (Context & Pace) (in progress)", "Role-separated runtime settings govern"),
    (5304, "Vision (in progress)", "Optional vision grounding supplements"),
    (5305, "Rollback & Updates (in progress)", "Supports versioned skill rollback"),
]

MANIFEST = (
    '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
    '<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">'
    '<dependency><dependentAssembly><assemblyIdentity type="win32" '
    'name="Microsoft.Windows.Common-Controls" version="6.0.0.0" '
    'processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>'
    '</dependentAssembly></dependency></assembly>'
)

user32 = ctypes.windll.user32
WNDENUMPROC = ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)


class GUITHREADINFO(ctypes.Structure):
    _fields_ = [
        ("cbSize", wt.DWORD), ("flags", wt.DWORD), ("hwndActive", wt.HWND),
        ("hwndFocus", wt.HWND), ("hwndCapture", wt.HWND), ("hwndMenuOwner", wt.HWND),
        ("hwndMoveSize", wt.HWND), ("hwndCaret", wt.HWND), ("rcCaret", wt.RECT),
    ]


def find_window(pid: int, cls: str | None = None, timeout: float = 10.0) -> int:
    deadline = time.monotonic() + timeout
    buf = ctypes.create_unicode_buffer(256)
    while time.monotonic() < deadline:
        found: list[int] = []

        def cb(hwnd: int, _lp: int) -> bool:
            if not user32.IsWindowVisible(hwnd):
                return True
            wpid = wt.DWORD()
            user32.GetWindowThreadProcessId(hwnd, ctypes.byref(wpid))
            if wpid.value != pid:
                return True
            if cls:
                user32.GetClassNameW(hwnd, buf, 256)
                if buf.value != cls:
                    return True
            found.append(hwnd)
            return False

        user32.EnumWindows(WNDENUMPROC(cb), 0)
        if found:
            return found[0]
        time.sleep(0.05)
    raise TimeoutError(f"Window not found pid={pid} cls={cls}")


def win_text(hwnd: int, max_len: int = 8192) -> str:
    buf = ctypes.create_unicode_buffer(max_len)
    user32.SendMessageW(hwnd, 0x000D, max_len, ctypes.byref(buf))  # WM_GETTEXT works across processes
    return buf.value


def verify_mapping(observed: dict[int, tuple[str, str]], expected: list[tuple[int, str, str]]) -> None:
    assert len(observed) == len(expected), f"count mismatch: {len(observed)} != {len(expected)}"
    for cmd_id, title, snippet in expected:
        got_title, got_body = observed[cmd_id]
        assert got_title == title, f"cmd {cmd_id}: title {got_title!r} != {title!r}"
        assert snippet in got_body, f"cmd {cmd_id}: missing snippet {snippet!r}"
        assert DISCLAIMER in got_body, f"cmd {cmd_id}: missing disclaimer"
        for heading in ("CURRENT CAPABILITIES", "BLOCKERS", "ACCEPTANCE CRITERIA"):
            assert heading in got_body, f"cmd {cmd_id}: missing {heading}"


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: verify_roadmap_journey.py <path-to-crew-native.exe>", file=sys.stderr)
        return 2
    src_exe = pathlib.Path(sys.argv[1]).resolve()
    if not src_exe.is_file():
        print("error: exe not found", file=sys.stderr)
        return 2

    with tempfile.TemporaryDirectory(prefix="roadmap_journey_") as td:
        work = pathlib.Path(td)
        exe = work / src_exe.name
        if (src_exe.parent / "SHA256SUMS").is_file():
            shutil.copytree(src_exe.parent, work, dirs_exist_ok=True)
        else:
            shutil.copy2(src_exe, exe)
        def snapshot():
            return {p.relative_to(work): hashlib.sha256(p.read_bytes()).hexdigest()
                    for p in work.rglob("*") if p.is_file()}
        before_files = snapshot()

        proc = subprocess.Popen([str(exe)], cwd=work)
        main_hwnd = find_window(proc.pid, "CrewNativeWorkbenchV1", timeout=10.0)
        tid = user32.GetWindowThreadProcessId(main_hwnd, None)
        observed: dict[int, tuple[str, str]] = {}
        focus_checks = 0
        try:
            for idx, (cmd_id, _title, _snippet) in enumerate(EXPECTED):
                btn = user32.GetDlgItem(main_hwnd, cmd_id)
                assert btn and user32.IsWindowVisible(btn), f"missing/hidden button {cmd_id}"
                rect = wt.RECT()
                assert user32.GetWindowRect(btn, ctypes.byref(rect))
                pt = wt.POINT((rect.left + rect.right) // 2, (rect.top + rect.bottom) // 2)
                assert user32.ScreenToClient(main_hwnd, ctypes.byref(pt))
                assert user32.ChildWindowFromPoint(main_hwnd, pt) == btn, f"obstructed button {cmd_id}"
                user32.PostMessageW(btn, BM_CLICK, 0, 0)
                dlg = find_window(proc.pid, DLG_CLASS, timeout=8.0)
                body_ctrl = close_ctrl = 0
                wait_c = time.monotonic() + 3.0
                while time.monotonic() < wait_c:
                    body_ctrl = user32.GetDlgItem(dlg, ID_ROADMAP_BODY)
                    close_ctrl = user32.GetDlgItem(dlg, ID_ROADMAP_CLOSE)
                    if body_ctrl and close_ctrl:
                        break
                    time.sleep(0.02)
                assert body_ctrl and close_ctrl, f"missing dialog controls for {cmd_id}"
                assert not user32.IsWindowEnabled(main_hwnd), "owner still interactive"
                style = user32.GetWindowLongW(body_ctrl, GWL_STYLE)
                assert style & ES_READONLY, f"body edit not read-only for {cmd_id}"
                observed[cmd_id] = (win_text(dlg, 512), win_text(body_ctrl, 8192))

                vk = VK_ESCAPE if idx % 2 == 0 else VK_RETURN
                user32.PostMessageW(close_ctrl, WM_KEYDOWN, vk, 0)
                user32.PostMessageW(close_ctrl, WM_KEYUP, vk, 0)
                deadline = time.monotonic() + 5.0
                while user32.IsWindow(dlg) and time.monotonic() < deadline:
                    time.sleep(0.05)
                assert not user32.IsWindow(dlg), f"dialog {cmd_id} did not close on vk={vk}"
                assert user32.IsWindowEnabled(main_hwnd), "owner disabled after close"
                gti = GUITHREADINFO(cbSize=ctypes.sizeof(GUITHREADINFO))
                assert user32.GetGUIThreadInfo(tid, ctypes.byref(gti))
                assert gti.hwndFocus == btn, f"focus not restored to {cmd_id}: got {gti.hwndFocus}"
                focus_checks += 1
                print(f"cmd={cmd_id} title={observed[cmd_id][0]!r} read_only=true owner_modal=true closed_vk={vk} focus_restored=true")
        finally:
            user32.PostMessageW(main_hwnd, WM_CLOSE, 0, 0)
            proc.wait(timeout=8.0)

        after_files = snapshot()
        assert after_files == before_files, f"unexpected writes: {after_files}"
        verify_mapping(observed, EXPECTED)

        # Negative test: swapped same-count content must fail verification.
        swapped = dict(observed)
        swapped[5300], swapped[5301] = swapped[5301], swapped[5300]
        swapped_rejected = False
        try:
            verify_mapping(swapped, EXPECTED)
        except AssertionError:
            swapped_rejected = True
        assert swapped_rejected, "swapped same-count content was not rejected"
        print(
            f"ROADMAP_JOURNEY_PASS entries=6 keyboard_close=esc+enter "
            f"focus_verified={focus_checks} swapped_same_count_rejected=true"
        )
        return 0


if __name__ == "__main__":
    raise SystemExit(main())
