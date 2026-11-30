"""Exercise native receipt dialogs on an isolated Win32 desktop, without a model."""

from contextlib import contextmanager
import ctypes
from ctypes import wintypes
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time
from uuid import uuid4

import win32api
import win32event
import win32gui
import win32process
import win32service

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "native_acceptance"))
from qa_readback import read_and_close  # noqa: E402
from win32_driver import enum_top_windows_for_pid, user32  # noqa: E402

SAMPLE = "Sample Stop receipt"
SAVED = "Saved run receipt"
REFUSED = "Receipt unavailable. No result shown."
SEED = "operator::receipt_qa::disposable_window_with_validated_preview"
BODY = 1010


class GuiThreadInfo(ctypes.Structure):
    _fields_ = [
        ("size", wintypes.DWORD),
        ("flags", wintypes.DWORD),
        *[
            (name, wintypes.HWND)
            for name in ("active", "focus", "capture", "menu", "move", "caret")
        ],
        ("rect", wintypes.RECT),
    ]


def until(read, seconds=5.0):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        result = read()
        if result:
            return result
        time.sleep(0.025)
    raise AssertionError("Expected native state was not observed")


def text(hwnd):
    buf = ctypes.create_unicode_buffer(4096)
    user32.SendMessageW(hwnd, 0x000D, len(buf), ctypes.addressof(buf))  # WM_GETTEXT
    return buf.value.replace("\r\n", "\n")


def child(hwnd, cid):
    result = user32.GetDlgItem(hwnd, cid)
    assert result and user32.IsWindowVisible(result), f"Missing visible control {cid}"
    return result


def click(hwnd, cid):
    user32.SendMessageW(child(hwnd, cid), 0x00F5, 0, 0)  # BM_CLICK


def enter_path(hwnd, path=None):
    buf = ctypes.create_unicode_buffer(str(path) if path else "")
    user32.SendMessageW(
        child(hwnd, 205), 0x000C, 0, ctypes.addressof(buf)
    )  # WM_SETTEXT


def key(hwnd, code):
    assert user32.PostMessageW(hwnd, 0x0100, code, 1)  # WM_KEYDOWN, not physical input
    assert user32.PostMessageW(hwnd, 0x0101, code, 0xC0000001)


def focused(hwnd):
    info = GuiThreadInfo()
    info.size = ctypes.sizeof(info)
    thread = user32.GetWindowThreadProcessId(hwnd, None)
    assert user32.GetGUIThreadInfo(thread, ctypes.byref(info))
    return info.focus


def dialog(pid, caption):
    return until(
        lambda: next(
            (
                h
                for h in enum_top_windows_for_pid(pid)
                if user32.IsWindowVisible(h) and win32gui.GetWindowText(h) == caption
            ),
            None,
        )
    )


def body(hwnd):
    edit = child(hwnd, BODY)
    assert win32gui.GetClassName(edit) == "Edit"
    assert win32gui.GetWindowLong(edit, -16) & 0x0800  # ES_READONLY
    return text(edit)


def dismiss(owner, modal, opener, code=27):
    close = child(modal, 1)
    until(lambda: focused(owner) == close)
    key(close, code)
    until(lambda: not user32.IsWindow(modal) and focused(owner) == child(owner, opener))
    assert win32gui.IsWindowEnabled(owner)


@contextmanager
def app(exe, profile, seeded=False):
    env = {
        k: v
        for k, v in os.environ.items()
        if not k.startswith(("CREW_", "PYTHONPATH", "PYTHONHOME"))
    }
    for key_name, name in (
        ("APPDATA", "appdata"),
        ("LOCALAPPDATA", "local"),
        ("USERPROFILE", "home"),
    ):
        d = profile / name
        d.mkdir(parents=True, exist_ok=True)
        env[key_name] = str(d)
    env.update(
        HOME=env["USERPROFILE"],
        XDG_DATA_HOME=env["LOCALAPPDATA"],
        CREW_SESSION_DIR=str(profile),
    )
    args = [str(exe)] + (
        [SEED, "--exact", "--ignored", "--nocapture"] if seeded else []
    )
    with subprocess.Popen(
        args, cwd=profile, env=env, stdout=subprocess.DEVNULL
    ) as proc:
        hwnd = None
        try:

            def main_window():
                assert proc.poll() is None, f"EXE exited before GUI: {proc.returncode}"
                return next(
                    (
                        h
                        for h in enum_top_windows_for_pid(proc.pid)
                        if user32.IsWindowVisible(h)
                        and win32gui.GetClassName(h) == "CrewNativeWorkbenchV1"
                    ),
                    None,
                )

            hwnd = until(main_window, 10.0)
            yield hwnd, proc.pid
        finally:
            if hwnd and user32.IsWindow(hwnd):
                user32.PostMessageW(hwnd, 0x0010, 0, 0)  # WM_CLOSE
            try:
                proc.wait(timeout=3.0)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait(timeout=3.0)
                raise AssertionError("Native process did not close cleanly") from None


def request_then_confirm(hwnd, pid, profile):
    click(hwnd, 422)
    modal = dialog(pid, SAMPLE)
    assert "Sample only" in body(modal)
    dismiss(hwnd, modal, 422)
    click(hwnd, 101)
    click(hwnd, 923)  # Chief, not default Coder.
    click(hwnd, 203)
    assert read_and_close(pid) == REFUSED  # Viewing doesn't discard a pending approval.
    click(hwnd, 201)
    assert "First simulated step dispatched" in text(child(hwnd, 207))
    click(hwnd, 202)
    receipt_dir = profile / "local" / "CrewNative" / "receipts"
    (pending,) = receipt_dir.glob("run-*.json")
    initial = pending.read_bytes()
    click(hwnd, 203)
    pending_dialog = dialog(pid, SAVED)
    pending_text = body(pending_dialog)
    run_id = re.search(r"^Run ID: (run-\d+-\d+-1)$", pending_text, re.MULTILINE)
    assert run_id and run_id[1].startswith(f"run-{pid}-")
    assert (
        "Seat: Chief" in pending_text
        and "Stop requested; not confirmed." in pending_text
    )
    assert "Stop confirmed." not in pending_text
    dismiss(hwnd, pending_dialog, 203)
    malformed = profile / "malformed.json"
    invalid = b'{"status":"stop_confirmed",'
    malformed.write_bytes(invalid)
    for path in (malformed, profile / "missing.json"):
        enter_path(hwnd, path)
        click(hwnd, 203)
        assert read_and_close(pid) == REFUSED
    assert malformed.read_bytes() == invalid
    enter_path(hwnd)
    for action in (935, 930, 931, 932, 933):
        click(hwnd, action)
    assert "Matching simulated ACK accepted" in text(child(hwnd, 207))
    assert pending.read_bytes() == initial
    receipts = {p: p.read_bytes() for p in receipt_dir.glob("run-*.json")}
    (confirmed,) = [
        p for p, b in receipts.items() if json.loads(b)["status"] == "stop_confirmed"
    ]
    record = json.loads(receipts[confirmed])
    assert record["dispatches"] == ["first"] and record["completed"] is None
    assert [o["event"] for o in record["observations"]] == ["preloss_ack", "fresh_ack"]
    click(hwnd, 203)
    modal = dialog(pid, SAVED)
    evidence = body(modal)
    assert f"Seat: Chief\nRun ID: {run_id[1]}" in evidence and "Sample" not in evidence
    assert evidence.index("1. Stop requested; not confirmed.") < evidence.index(
        "2. Stop confirmed."
    )
    assert evidence.count("Completion not reported.") == 2
    dismiss(hwnd, modal, 203)
    assert receipts == {p: p.read_bytes() for p in receipt_dir.glob("run-*.json")}
    enter_path(hwnd, confirmed)
    click(hwnd, 922)
    click(hwnd, 203)
    modal = dialog(pid, SAVED)
    assert body(modal) == REFUSED  # Known path belongs to Chief, not Coder.
    dismiss(hwnd, modal, 203)
    click(hwnd, 923)
    # A different valid record at the known path must not inherit identity or outcome.
    confirmed.write_bytes(initial)
    try:
        click(hwnd, 203)
        modal = dialog(pid, SAVED)
        assert body(modal) == REFUSED and confirmed.read_bytes() == initial
        dismiss(hwnd, modal, 203)
    finally:
        confirmed.write_bytes(receipts[confirmed])
    return confirmed, evidence.split("\n\n", 1)[1], receipts


def exercise(exe, fixture, alias):
    desktop = win32service.GetThreadDesktop(win32api.GetCurrentThreadId())
    user32.GetUserObjectInformationW.argtypes = [
        wintypes.HANDLE,
        ctypes.c_int,
        wintypes.LPVOID,
        wintypes.DWORD,
        wintypes.LPVOID,
    ]
    user32.GetGUIThreadInfo.argtypes = [wintypes.DWORD, ctypes.POINTER(GuiThreadInfo)]
    name = ctypes.create_unicode_buffer(256)
    assert user32.GetUserObjectInformationW(
        int(desktop), 2, name, ctypes.sizeof(name), None
    )
    assert name.value == alias
    with tempfile.TemporaryDirectory(prefix="receipt_view_qa_") as tmp:
        root = Path(tmp)
        with app(fixture, root / "seeded", seeded=True) as (h, pid):
            confirmed, summary, receipts = request_then_confirm(h, pid, root / "seeded")
        assert all(p.read_bytes() == data for p, data in receipts.items())
        with app(exe, root / "release") as (h, pid):
            chat = text(child(h, 407))
            click(h, 422)
            modal = dialog(pid, SAMPLE)
            evidence = body(modal)
            assert "Sample only — not a receipt from your session." in evidence
            assert evidence.index("1. Stop requested; not confirmed.") < evidence.index(
                "2. Stop confirmed."
            )
            assert not win32gui.IsWindowEnabled(h)
            dismiss(h, modal, 422)
            key(
                child(h, 422), 13
            )  # Return-to-opener is actionable, not only a focus flag.
            modal = dialog(pid, SAMPLE)
            dismiss(h, modal, 422, 13)
            assert text(child(h, 407)) == chat
            assert not list((root / "release").rglob("run-*.json"))
            enter_path(h, confirmed)
            click(h, 203)
            modal = dialog(pid, SAVED)
            evidence = body(modal)
            assert "Seat and run ID not recorded" in evidence and evidence.endswith(
                summary
            )
            assert "Seat: Chief" not in evidence and "Sample" not in evidence
            dismiss(h, modal, 203)
            malformed = root / "malformed.json"
            invalid = b'{"status":"stop_confirmed", "private_marker":'
            malformed.write_bytes(invalid)
            missing = root / "missing.json"
            for path in (malformed, missing, None):
                enter_path(h, path)
                click(h, 203)
                modal = dialog(pid, SAVED)
                assert body(modal) == REFUSED
                dismiss(h, modal, 203)
            assert not missing.exists() and malformed.read_bytes() == invalid
            assert not list((root / "release").rglob("run-*.json"))
        assert receipts == {
            p: p.read_bytes() for p in confirmed.parent.glob("run-*.json")
        }
    print(
        json.dumps(
            {
                "input_origin": "programmatic_command",
                "sample_rows": 2,
                "focus_return": "Escape and Enter",
                "saved_seat": "Chief",
                "saved_run_bound": True,
                "saved_order": ["preloss_ack", "fresh_ack"],
                "unchanged_receipt_bytes": True,
                "fresh_process_receipt_read": True,
                "refusal_cases": [
                    "wrong_seat",
                    "changed_valid_bytes",
                    "malformed",
                    "missing",
                    "no_save",
                ],
                "controller_seed": "test_binary_validated_preview_no_model",
                "release_sha256": hashlib.sha256(exe.read_bytes()).hexdigest(),
            }
        )
    )


def main():
    if len(sys.argv) not in (3, 4):
        return 2
    exe, fixture = (Path(a).resolve(strict=True) for a in sys.argv[1:3])
    if len(sys.argv) == 4:
        exercise(exe, fixture, sys.argv[3])
        return 0
    alias = "ReceiptViewQA_" + uuid4().hex
    desktop = win32service.CreateDesktop(alias, 0, 0x000F01FF, None)
    try:
        startup = win32process.STARTUPINFO()
        startup.lpDesktop = "winsta0\\" + alias
        cmd = subprocess.list2cmdline(
            [sys.executable, "-B", __file__, str(exe), str(fixture), alias]
        )
        proc, thread, _, _ = win32process.CreateProcess(
            None, cmd, None, None, False, 0, None, None, startup
        )
        try:
            if win32event.WaitForSingleObject(proc, 60000) != 0:
                win32process.TerminateProcess(proc, 2)
                raise TimeoutError("Native receipt QA timed out")
            return int(win32process.GetExitCodeProcess(proc))
        finally:
            thread.Close()
            proc.Close()
    finally:
        desktop.CloseDesktop()


if __name__ == "__main__":
    raise SystemExit(main())
