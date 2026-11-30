#!/usr/bin/env python3
"""Planner-only native Win32 acceptance driver (NEON-B23-PLANNER-ENTRY-10)."""

import ctypes
import ctypes.wintypes as wt
import json
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile
import time

WM_SETTEXT = 0x000C
WM_CLOSE = 0x0010
WM_COMMAND = 0x0111
CMD_ADD_AGENT = 5100
CMD_TODAY_TASKS = 5200
CMD_EDIT_TASK = 5201
CMD_ASSIGN_TASK = 5202
ID_F1, ID_F2, ID_SAVE, ID_CANCEL = 5101, 5102, 1, 2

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


def find_window_by_pid(pid: int, class_name: str | None = None, timeout: float = 10.0) -> int:
    deadline = time.monotonic() + timeout
    buf = ctypes.create_unicode_buffer(256)
    while time.monotonic() < deadline:
        found: list[int] = []

        def cb(hwnd: int, _lparam: int) -> bool:
            if not user32.IsWindowVisible(hwnd):
                return True
            wpid = wt.DWORD()
            user32.GetWindowThreadProcessId(hwnd, ctypes.byref(wpid))
            if wpid.value != pid:
                return True
            if class_name:
                user32.GetClassNameW(hwnd, buf, 256)
                if buf.value != class_name:
                    return True
            found.append(hwnd)
            return False

        user32.EnumWindows(WNDENUMPROC(cb), 0)
        if found:
            return found[0]
        time.sleep(0.05)
    raise TimeoutError(f"Window not found for pid={pid} class={class_name}")


def get_dlg_text(dlg: int, ctrl_id: int) -> str:
    child = user32.GetDlgItem(dlg, ctrl_id)
    if not child:
        raise RuntimeError(f"Missing control {ctrl_id}")
    buf = ctypes.create_unicode_buffer(512)
    user32.GetWindowTextW(child, buf, 512)
    return buf.value


def set_dlg_text(dlg: int, ctrl_id: int, text: str) -> None:
    child = user32.GetDlgItem(dlg, ctrl_id)
    if not child:
        raise RuntimeError(f"Missing control {ctrl_id}")
    user32.SendMessageW(child, WM_SETTEXT, 0, ctypes.c_wchar_p(text))


def drive_modal(main_hwnd: int, pid: int, cmd_id: int, cls: str, f1: str | None, f2: str | None, save: bool = True) -> tuple[str, str]:
    user32.PostMessageW(main_hwnd, WM_COMMAND, cmd_id, 0)
    dlg = find_window_by_pid(pid, cls, timeout=8.0)
    wait_ctrl = time.monotonic() + 3.0
    while (not user32.GetDlgItem(dlg, ID_F1) or not user32.GetDlgItem(dlg, ID_F2)) and time.monotonic() < wait_ctrl:
        time.sleep(0.02)
    init1, init2 = get_dlg_text(dlg, ID_F1), get_dlg_text(dlg, ID_F2)
    if f1 is not None:
        set_dlg_text(dlg, ID_F1, f1)
    if f2 is not None:
        set_dlg_text(dlg, ID_F2, f2)
    user32.PostMessageW(dlg, WM_COMMAND, ID_SAVE if save else ID_CANCEL, 0)
    deadline = time.monotonic() + 5.0
    while user32.IsWindow(dlg) and time.monotonic() < deadline:
        time.sleep(0.05)
    if not user32.IsWindowEnabled(main_hwnd):
        raise RuntimeError("Owner window stayed disabled after modal close")
    return init1, init2


def launch_app(exe: pathlib.Path, profile: pathlib.Path, day: str) -> tuple[subprocess.Popen[bytes], int]:
    env = os.environ.copy()
    env["CREW_PLANNER_PROFILE_PATH"] = str(profile)
    env["CREW_PLANNER_DAY"] = day
    proc = subprocess.Popen([str(exe)], env=env)
    hwnd = find_window_by_pid(proc.pid, timeout=10.0)
    return proc, hwnd


def close_app(proc: subprocess.Popen[bytes], hwnd: int) -> None:
    user32.PostMessageW(hwnd, WM_CLOSE, 0, 0)
    proc.wait(timeout=8.0)


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: run_planner_journey.py <path-to-crew-native.exe>", file=sys.stderr)
        return 2
    src_exe = pathlib.Path(sys.argv[1]).resolve()
    if not src_exe.is_file():
        print("error: exe not found", file=sys.stderr)
        return 2

    with tempfile.TemporaryDirectory(prefix="planner_journey_") as td:
        work = pathlib.Path(td)
        exe = work / src_exe.name
        shutil.copy2(src_exe, exe)
        (work / f"{exe.name}.manifest").write_text(MANIFEST, encoding="utf-8")
        profile = work / "planner_state_v1.json"

        # Day 1: create 2 agents, create task, reassign to agent-002, close app.
        p1, h1 = launch_app(exe, profile, "2026-12-01")
        try:
            drive_modal(h1, p1.pid, CMD_ADD_AGENT, "CrewPlannerAgentDlg", "Ada", "Coder")
            drive_modal(h1, p1.pid, CMD_ADD_AGENT, "CrewPlannerAgentDlg", "Lin", "Auditor")
            _, init_day = drive_modal(h1, p1.pid, CMD_TODAY_TASKS, "CrewPlannerTaskDlg", "Audit release", None)
            assert init_day == "2026-12-01", f"expected dynamic day 2026-12-01, got {init_day}"
            drive_modal(h1, p1.pid, CMD_ASSIGN_TASK, "CrewPlannerAssignDlg", "task-001", "agent-002")
        finally:
            close_app(p1, h1)

        # Day 2: reopen same disposable profile across day boundary.
        p2, h2 = launch_app(exe, profile, "2026-12-02")
        try:
            t_title, t_day = drive_modal(h2, p2.pid, CMD_EDIT_TASK, "CrewPlannerTaskDlg", None, None, save=False)
            assert t_title == "Audit release", f"title mismatch: {t_title}"
            assert t_day == "2026-12-01", f"cross-day task_day drifted: {t_day}"
        finally:
            close_app(p2, h2)

        data = json.loads(profile.read_text(encoding="utf-8"))
        actual = [(t["id"], t["assigned_agent_id"]) for t in data["tasks"]]
        assert actual == [("task-001", "agent-002")], f"unexpected assignments: {actual}"
        assert actual != [("task-001", "agent-001")], "wrong same-count assignee must fail"
        print("PLANNER_JOURNEY_PASS day1=2026-12-01 day2=2026-12-02 task_day=2026-12-01 assignee=agent-002 wrong_same_count_rejected=true")
        return 0


if __name__ == "__main__":
    raise SystemExit(main())
