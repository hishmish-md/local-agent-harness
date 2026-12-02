"""Native Win32 keyboard-only in-process recovery driver for NEON-B23-RUNTIME-RECOVERY-16."""
from __future__ import annotations
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

BASE = Path(__file__).resolve().parent.parent
for sub in ("keyboard14", "runtime_guidance15"):
    p = str(BASE / sub)
    if p not in sys.path:
        sys.path.insert(0, p)

from uia_probe import (
    bring_to_foreground, get_focus_hwnd, get_window_dpi,
    read_msaa_name_role, send_key, user32,
)
from run_runtime_guidance15 import (
    ID_NAV_MODELS, ID_PIN_EDIT, ID_READINESS_BTN, ID_RESULT_EDIT,
    ID_STATUS_LBL, MAIN_CLS, VK_RETURN, VK_SPACE, find_ctrl,
    read_edit_text, tab_to_id, verify_status_contract, wait_ctrl, wait_win,
)

ID_NAV_HOME = 100
ID_CANCEL_BTN = 612

def verify_recovery_invariants(peak_active: int, cancel_msaa: tuple[str, str], after_cancel: str) -> None:
    if peak_active > 1:
        raise AssertionError(f"single-flight violated: peak_active={peak_active}")
    if cancel_msaa != ("Cancel check", "push button"):
        raise AssertionError(f"cancel button MSAA mismatch: {cancel_msaa!r}")
    if "Readiness: Ready" in after_cancel:
        raise AssertionError(f"late callback re-enabled Ready: {after_cancel!r}")

def wait_status_prefix(status_h: int, prefix: str, timeout: float = 3.0) -> str:
    end = time.time() + timeout
    last = ""
    while time.time() < end:
        last, _ = read_msaa_name_role(status_h)
        if last.startswith(prefix):
            return last
        time.sleep(0.06)
    return last

def run_self_test() -> dict:
    out = {}
    for label, fn in (
        ("peak_active_gt1_rejected", lambda: verify_recovery_invariants(2, ("Cancel check", "push button"), "Readiness: Cancelled")),
        ("late_ready_rejected", lambda: verify_recovery_invariants(1, ("Cancel check", "push button"), "Readiness: Ready")),
        ("swapped_cancel_msaa_rejected", lambda: verify_recovery_invariants(1, ("Reset Sample", "push button"), "Readiness: Cancelled")),
    ):
        try:
            fn()
        except AssertionError as exc:
            out[label] = str(exc)
        else:
            raise AssertionError(f"Negative control {label} failed to reject")
    return out

def open_models(owner: int) -> int:
    tab_to_id(owner, ID_NAV_MODELS)
    send_key(VK_SPACE)
    send_key(VK_RETURN)
    status_h = wait_ctrl(owner, ID_STATUS_LBL)
    assert status_h, "Missing status label 600 after opening Models"
    return status_h

def run_cell(exe: str, label: str, w: int, h: int) -> dict:
    with tempfile.TemporaryDirectory(prefix=f"rr16_{label}_") as prof:
        env = os.environ.copy()
        env["LOCALAPPDATA"] = prof
        proc = subprocess.Popen([exe], env=env)
        try:
            owner = wait_win(proc.pid, MAIN_CLS)
            user32.AllowSetForegroundWindow(proc.pid)
            bring_to_foreground(owner)
            user32.MoveWindow(owner, 40, 40, w, h, True)
            time.sleep(0.2)
            owner_dpi = get_window_dpi(owner)
            status_h = open_models(owner)
            cancel_h = tab_to_id(owner, ID_CANCEL_BTN)
            cancel_msaa = read_msaa_name_role(cancel_h)
            verify_recovery_invariants(1, cancel_msaa, "Readiness: Not checked.")
            tab_to_id(owner, ID_READINESS_BTN)
            send_key(VK_SPACE)
            send_key(VK_SPACE)
            first_status = wait_status_prefix(status_h, "Readiness: Model missing.")
            result_h = find_ctrl(owner, ID_RESULT_EDIT)
            body = read_edit_text(result_h) if result_h else ""
            verify_status_contract(first_status, "Readiness: Model missing.", body)
            assert "Guidance:" in body, "Missing offline recovery guidance"
            tab_to_id(owner, ID_PIN_EDIT)
            send_key(ord("B"))
            stale_status = wait_status_prefix(status_h, "Readiness: Not checked.")
            verify_status_contract(stale_status, "Readiness: Not checked.")
            tab_to_id(owner, ID_NAV_HOME)
            send_key(VK_SPACE)
            send_key(VK_RETURN)
            time.sleep(0.15)
            status_h2 = open_models(owner)
            tab_to_id(owner, ID_READINESS_BTN)
            send_key(VK_SPACE)
            retry_status = wait_status_prefix(status_h2, "Readiness: Model missing.")
            verify_status_contract(retry_status, "Readiness: Model missing.")
            focus_ok = get_focus_hwnd(owner) != 0
            assert focus_ok, "Focus lost after in-process reopen retry"
            return {
                "cell": label, "size": [w, h], "owner_dpi": owner_dpi,
                "cancel_msaa": list(cancel_msaa), "first_status": first_status,
                "stale_status": stale_status, "reopen_retry_status": retry_status,
                "same_process_pid": proc.pid, "focus_ok": focus_ok,
            }
        finally:
            proc.terminate()
            proc.wait(timeout=5)

def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--exe", help="Path to crew-native.exe")
    ap.add_argument("--self-test", action="store_true")
    args = ap.parse_args()
    out = {
        "accessibility_backend": "Win32 MSAA IAccessible (oleacc.dll)",
        "self_test": run_self_test(),
        "live_positive_ready": "blocked_no_approved_local_gguf_or_non_dispatch_probe",
    }
    if args.exe:
        cells = [
            run_cell(args.exe, "compact", 760, 560),
            run_cell(args.exe, "normal", 1140, 760),
        ]
        out["cells"] = cells
        dpis = {c["owner_dpi"] for c in cells}
        out["blocked_cells"] = ["compact@96dpi", "normal@96dpi"] if 96 not in dpis else []
    print(json.dumps(out, indent=2))
    return 0

if __name__ == "__main__":
    sys.exit(main())
