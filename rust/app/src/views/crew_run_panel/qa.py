"""One offline Crew Runs journey against a supplied EXE on a private Win32 desktop."""

import ctypes
from hashlib import sha256
import json
import os
from pathlib import Path
import subprocess
import sys
import time
from uuid import uuid4

import win32api
import win32con
import win32event
import win32gui
import win32process
import win32service
import win32ui
from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parents[4] / "native_acceptance"))
from win32_driver import CrewNativeApp, user32  # noqa: E402

SEATS = ("Coder", "Chief", "Researcher", "Auditor")
VISIBLE_IDS = tuple(range(920, 945))


def worker(exe: Path, directory: Path) -> int:
    alias = "CrewRunsQA_" + uuid4().hex
    desktop = win32service.CreateDesktop(alias, 0, 0x000F01FF, None)
    try:
        startup = win32process.STARTUPINFO()
        startup.lpDesktop = "winsta0\\" + alias
        cmd = subprocess.list2cmdline(
            [sys.executable, "-B", __file__, str(exe), str(directory), alias]
        )
        proc, thread, _, _ = win32process.CreateProcess(
            None, cmd, None, None, False, 0, None, None, startup
        )
        try:
            if win32event.WaitForSingleObject(proc, 60000) != win32con.WAIT_OBJECT_0:
                win32process.TerminateProcess(proc, 2)
                raise TimeoutError("Crew Runs isolated QA timed out")
            return int(win32process.GetExitCodeProcess(proc))
        finally:
            thread.Close()
            proc.Close()
    finally:
        desktop.CloseDesktop()


def capture(hwnd: int, output: Path) -> tuple[int, int]:
    win32gui.RedrawWindow(hwnd, None, None, 0x0185)
    w, h = win32gui.GetClientRect(hwnd)[2:]
    dc = win32gui.GetDC(hwnd)
    source = win32ui.CreateDCFromHandle(dc)
    target = source.CreateCompatibleDC()
    bitmap = win32ui.CreateBitmap()
    bitmap.CreateCompatibleBitmap(source, w, h)
    old = target.SelectObject(bitmap)
    try:
        # Print the EXE's actual client window without activating its desktop.
        assert user32.PrintWindow(hwnd, target.GetSafeHdc(), 3)
        image = Image.frombytes(
            "RGB", (w, h), bitmap.GetBitmapBits(True), "raw", "BGRX"
        )
        assert len(image.getcolors(w * h) or ()) > 30, "capture has no visual detail"
        image.save(output)
    finally:
        target.SelectObject(old)
        win32gui.DeleteObject(bitmap.GetHandle())
        target.DeleteDC()
        del source
        win32gui.ReleaseDC(hwnd, dc)
    return w, h


def exercise(exe: Path, directory: Path, alias: str) -> None:
    desktop = win32service.GetThreadDesktop(win32api.GetCurrentThreadId())
    name = ctypes.create_unicode_buffer(256)
    assert user32.GetUserObjectInformationW(
        int(desktop), 2, name, ctypes.sizeof(name), None
    )
    assert name.value == alias, "QA must not use the interactive desktop"
    for key in tuple(os.environ):
        if key.startswith(("CREW_", "PYTHONPATH", "PYTHONHOME")):
            os.environ.pop(key, None)
    app = CrewNativeApp(exe)

    def handle(id: int) -> int:
        control = app.find_child_by_id(id)
        assert control is not None and control.visible, id
        return control.hwnd

    def text(id: int) -> str:
        buf = ctypes.create_unicode_buffer(8192)
        user32.SendMessageW(
            handle(id), win32con.WM_GETTEXT, len(buf), ctypes.addressof(buf)
        )
        return buf.value

    def until(id: int, phrase: str, seconds: float = 2.0) -> str:
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            value = text(id)
            if phrase in value:
                return value
            time.sleep(0.02)
        raise AssertionError(f"Expected fixed evidence on control {id}: {phrase}")

    def select(i: int) -> tuple[str, str, str, str]:
        app.click_button(922 + i)
        until(942, SEATS[i])
        assert "Selected" in text(922 + i)
        assert sum("Selected" in text(922 + j) for j in range(4)) == 1
        return text(942), text(926), text(938), text(939)

    def geometry(hwnd: int) -> None:
        width, height = win32gui.GetClientRect(hwnd)[2:]
        actual = []
        for id in VISIBLE_IDS:
            left, top, right, bottom = win32gui.GetWindowRect(handle(id))
            a, b = win32gui.ScreenToClient(hwnd, (left, top))
            c, d = win32gui.ScreenToClient(hwnd, (right, bottom))
            assert 0 <= a < c <= width and 150 <= b < d <= height, (id, a, b, c, d)
            for p, q, r, s in actual:
                assert c <= p or a >= r or d <= q or b >= s, (id, a, b, c, d)
            actual.append((a, b, c, d))
        for id in (922, 923, 924, 925, 936, 937):
            assert win32gui.GetClassName(handle(id)) == "Button"
            assert (
                win32gui.GetWindowLong(handle(id), win32con.GWL_STYLE)
                & win32con.WS_TABSTOP
            )
        for id in (926, 938, 939):
            assert win32gui.GetClassName(handle(id)) == "Edit"
            assert (
                win32gui.GetWindowLong(handle(id), win32con.GWL_STYLE)
                & win32con.ES_READONLY
            )

    try:
        hwnd = app.start()
        user32.GetDpiForWindow.argtypes = [ctypes.c_void_p]
        user32.GetDpiForWindow.restype = ctypes.c_uint
        dpi = user32.GetDpiForWindow(hwnd)
        assert dpi > 0
        win32gui.MoveWindow(hwnd, 0, 0, 1456, 1039, True)
        app.click_button(101)
        until(927, "Crew Runs")
        geometry(hwnd)
        before = [select(i) for i in range(4)]
        assert all(x[2] == "No events yet." for x in before)
        select(0)
        app.click_button(936)
        until(938, "Step 1 completed", 3.0)
        requested = time.monotonic()
        app.click_button(936)
        until(938, "Stop requested by tester")
        assert not win32gui.IsWindowEnabled(handle(936))
        app.click_button(937)
        until(939, "Current activity is unknown. Stop is not confirmed.")
        lost = select(0)
        # Switch away during the original pending ACK window, then wait on the other seat.
        assert select(1) == before[1]
        time.sleep(max(0.0, requested + 5.1 - time.monotonic()))
        for i in (1, 2, 3):
            assert select(i) == before[i], f"Other seat {i} changed"
        final = select(0)
        assert final == lost and "Run #001" in final[0]
        assert (
            "Step 1" in final[2]
            and "Step 2" not in final[2]
            and "acknowledgment received" not in final[2]
        )
        assert "Last reported" in final[3] and "Current activity is unknown" in final[3]
        # Even a routed command cannot run the disabled primary action on a lost seat.
        app.send_wm_command(936)
        assert select(0) == final
        wide = capture(hwnd, directory / "crew-wide.png")
        win32gui.MoveWindow(hwnd, 0, 0, 760, 520, True)
        geometry(hwnd)
        assert select(0) == final
        compact = capture(hwnd, directory / "crew-compact.png")
        assert not list(app.session_dir.rglob("run-*.json")), (
            "Timed demo must not save a receipt"
        )
        report = {
            "exe_sha256": sha256(exe.read_bytes()).hexdigest(),
            "input_origin": "programmatic_command",
            "input_detail": "BM_CLICK via Win32; no physical input or assistive technology claim",
            "viewport": {
                "wide_client": wide,
                "compact_client": compact,
                "window_dpi": dpi,
            },
            "seats_switched": 4,
            "unrelated_histories_unchanged": 3,
            "elapsed_ms_since_stop": int((time.monotonic() - requested) * 1000),
            "stop_confirmed": False,
            "later_step_observed": False,
            "timed_demo_persisted_receipt": False,
            "paired_canonical_package": "not_observed",
        }
        (directory / "evidence.json").write_text(
            json.dumps(report, indent=2) + "\n", encoding="utf-8"
        )
        print(json.dumps(report), flush=True)
    finally:
        app.close()


def main() -> int:
    if len(sys.argv) not in (3, 4):
        print("Usage: qa.py EXE NEW_EVIDENCE_DIR")
        return 2
    exe = Path(sys.argv[1]).resolve(strict=True)
    out = Path(sys.argv[2]).resolve()
    if len(sys.argv) == 4:
        exercise(exe, out, sys.argv[3])
        return 0
    out.mkdir(parents=True, exist_ok=False)
    return worker(exe, out)


if __name__ == "__main__":
    raise SystemExit(main())
