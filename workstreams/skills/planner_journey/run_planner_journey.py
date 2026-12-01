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
BM_CLICK = 0x00F5
ADD_AGENT, TODAY_TASKS, EDIT_AGENT, EDIT_TASK, ASSIGN_TASK, TOGGLE_TASK = range(429, 435)
CAPTIONS = {ADD_AGENT: "Add agent", TODAY_TASKS: "Today's tasks", EDIT_AGENT: "Edit latest agent",
            EDIT_TASK: "Edit latest task", ASSIGN_TASK: "Assign task", TOGGLE_TASK: "Complete or reopen latest task", 1: "Save", 2: "Cancel"}
ID_F1, ID_F2, ID_SAVE, ID_CANCEL = 5101, 5102, 1, 2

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
    user32.SendMessageW(child, 0x000D, len(buf), buf)  # WM_GETTEXT
    return buf.value


def set_dlg_text(dlg: int, ctrl_id: int, text: str) -> None:
    child = user32.GetDlgItem(dlg, ctrl_id)
    if not child:
        raise RuntimeError(f"Missing control {ctrl_id}")
    user32.SendMessageW(child, WM_SETTEXT, 0, ctypes.c_wchar_p(text))


def click_button(parent: int, ctrl_id: int) -> None:
    child = user32.GetDlgItem(parent, ctrl_id)
    caption = CAPTIONS[ctrl_id]
    if not child or not user32.IsWindowVisible(child) or not user32.IsWindowEnabled(child):
        raise RuntimeError(f"Missing visible enabled button: {caption}")
    cls = ctypes.create_unicode_buffer(32)
    user32.GetClassNameW(child, cls, len(cls))
    if cls.value.lower() != 'button' or get_dlg_text(parent, ctrl_id) != caption:
        raise RuntimeError(f"Wrong control for {caption}")
    # A WS_VISIBLE child can still be clipped or outside the scrolled viewport.
    for _ in range(32):
        rect, client = wt.RECT(), wt.RECT()
        user32.GetWindowRect(child, ctypes.byref(rect))
        user32.GetClientRect(parent, ctypes.byref(client))
        pt = wt.POINT((rect.left + rect.right) // 2, (rect.top + rect.bottom) // 2)
        user32.ScreenToClient(parent, ctypes.byref(pt))
        if (rect.bottom - rect.top >= 24 and 0 <= pt.x < client.right and 0 <= pt.y < client.bottom
                and user32.ChildWindowFromPoint(parent, pt) == child):
            break
        if not user32.GetDlgItem(parent, 448):
            raise RuntimeError(f"Modal button not reachable: {caption}")
        user32.SendMessageW(parent, 0x0115, 1 if pt.y >= client.bottom else 0, 0)  # WM_VSCROLL line
    else:
        raise RuntimeError(f"Home button not reachable: {caption}")
    if not user32.PostMessageW(child, BM_CLICK, 0, 0):
        raise ctypes.WinError()


def drive_modal(main_hwnd: int, pid: int, cmd_id: int, cls: str, f1: str | None, f2: str | None, save: bool = True) -> tuple[str, str]:
    click_button(main_hwnd, cmd_id)
    dlg = find_window_by_pid(pid, cls, timeout=8.0)
    wait_ctrl = time.monotonic() + 3.0
    while (not user32.GetDlgItem(dlg, ID_F1) or not user32.GetDlgItem(dlg, ID_F2)) and time.monotonic() < wait_ctrl:
        time.sleep(0.02)
    if user32.IsWindowEnabled(main_hwnd):
        raise RuntimeError("Owner remained interactive during Planner modal")
    init1, init2 = get_dlg_text(dlg, ID_F1), get_dlg_text(dlg, ID_F2)
    if f1 is not None:
        set_dlg_text(dlg, ID_F1, f1)
    if f2 is not None:
        set_dlg_text(dlg, ID_F2, f2)
    click_button(dlg, ID_SAVE if save else ID_CANCEL)
    deadline = time.monotonic() + 5.0
    while (user32.IsWindow(dlg) or not user32.IsWindowEnabled(main_hwnd)) and time.monotonic() < deadline:
        time.sleep(0.05)
    if user32.IsWindow(dlg) or not user32.IsWindowEnabled(main_hwnd):
        raise RuntimeError("Owner window stayed disabled after modal close")
    return init1, init2


def launch_app(exe: pathlib.Path, profile: pathlib.Path, day: str) -> tuple[subprocess.Popen[bytes], int]:
    env = os.environ.copy()
    env["LOCALAPPDATA"] = str(profile.parent)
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
        profile = work / "planner_state_v1.json"

        # Day 1: create 2 agents, create task, reassign to agent-002, close app.
        p1, h1 = launch_app(exe, profile, "2026-12-01")
        try:
            user32.SetWindowPos(h1, 0, 0, 0, 760, 520, 0x0016)  # compact, no move/activate/z-order
            for action in (EDIT_AGENT, EDIT_TASK, ASSIGN_TASK, TOGGLE_TASK):
                button = user32.GetDlgItem(h1, action)
                assert button and not user32.IsWindowEnabled(button), CAPTIONS[action]
            drive_modal(h1, p1.pid, ADD_AGENT, "CrewPlannerAgentDlg", "Ada", "Coder")
            drive_modal(h1, p1.pid, ADD_AGENT, "CrewPlannerAgentDlg", "Lin", "Auditor")
            initial_agent = drive_modal(h1, p1.pid, EDIT_AGENT, "CrewPlannerAgentDlg", "Lin", "Reviewer")
            assert initial_agent == ("Lin", "Auditor"), initial_agent
            _, init_day = drive_modal(h1, p1.pid, TODAY_TASKS, "CrewPlannerTaskDlg", "Audit release", None)
            assert init_day == "2026-12-01", f"expected dynamic day 2026-12-01, got {init_day}"
            initial = drive_modal(h1, p1.pid, ASSIGN_TASK, "CrewPlannerAssignDlg", "task-001", "agent-001")
            assert initial == ("task-001", ""), initial
            assignment = drive_modal(h1, p1.pid, ASSIGN_TASK, "CrewPlannerAssignDlg", "task-001", "agent-002")
            click_button(h1, TOGGLE_TASK)
            assert assignment == ("task-001", "agent-001"), assignment
        finally:
            close_app(p1, h1)

        # Day 2: reopen same disposable profile across day boundary.
        p2, h2 = launch_app(exe, profile, "2026-12-02")
        try:
            assert json.loads(profile.read_text())["tasks"][0]["completed"] is True
            click_button(h2, TOGGLE_TASK)
            day2 = drive_modal(h2, p2.pid, TODAY_TASKS, "CrewPlannerTaskDlg", "Discarded", None, save=False)
            assert day2 == ("", "2026-12-02"), day2
            t_title, t_day = drive_modal(h2, p2.pid, EDIT_TASK, "CrewPlannerTaskDlg", "Reviewed release", None)
            assert t_title == "Audit release", f"title mismatch: {t_title}"
            assert t_day == "2026-12-01", f"cross-day task_day drifted: {t_day}"
        finally:
            close_app(p2, h2)

        data = json.loads(profile.read_text(encoding="utf-8"))
        assert [(a['name'], a['role']) for a in data['agents']] == [('Ada', 'Coder'), ('Lin', 'Reviewer')]
        assert [(t['title'], t['task_day']) for t in data['tasks']] == [('Reviewed release', '2026-12-01')]
        actual = [(t["id"], t["assigned_agent_id"]) for t in data["tasks"]]
        assert data["tasks"][0]["completed"] is False
        assert actual == [("task-001", "agent-002")], f"unexpected assignments: {actual}"
        assert data["tasks"][0]["override_explicit"] is True
        print("PLANNER_JOURNEY_PASS button_entries=6 completion_reopen=true day1=2026-12-01 day2=2026-12-02 task_day=2026-12-01 assignee=agent-002 override_explicit=true")
        return 0


if __name__ == "__main__":
    raise SystemExit(main())
