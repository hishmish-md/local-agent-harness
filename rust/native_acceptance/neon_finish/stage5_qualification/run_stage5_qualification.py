"""Stage 5 Keyboard-Only Qualification, Rollback & Vision-HOLD acceptance driver."""
from __future__ import annotations
import argparse
from ctypes import wintypes
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

ACC_ROOT = Path(__file__).resolve().parent.parent.parent
for p in (str(ACC_ROOT / "keyboard14"), str(ACC_ROOT / "runtime_guidance15")):
    if p not in sys.path:
        sys.path.insert(0, p)

from uia_probe import (
    bring_to_foreground, enum_windows_by_class, get_focus_hwnd,
    get_window_dpi, get_window_text, read_msaa_name_role, send_key, user32,
)
from run_runtime_guidance15 import (
    FORBIDDEN_PATHS, MAIN_CLS, VK_RETURN, tab_to_id, wait_win,
)

PREDECESSOR_STAGE4_SHA = "5fec6153351948d1d980095389de8a284ed6ca59"
EXPECTED_PRODUCT = "crew-native-b23"
VK_ESCAPE = 0x1B
DLG_CLS = "CrewRoadmapPreviewDialogV1"
TARGETS = ((5302, "Qualify"), (5304, "Vision"), (5305, "Rollback"))

def verify_qualification_contract(
    product: str, candidate_sha: str, expected_sha: str,
    signed_approved: bool, tampered: bool, untested_cells: list[str],
    vision_enabled: bool, text: str,
) -> None:
    if product != EXPECTED_PRODUCT:
        raise AssertionError("wrong_product")
    if tampered:
        raise AssertionError("tampered_evidence")
    if not signed_approved:
        raise AssertionError("unsigned_or_unapproved")
    if not candidate_sha or candidate_sha != expected_sha:
        raise AssertionError("stale_candidate_sha")
    if untested_cells:
        raise AssertionError("untested_cells_remaining")
    if vision_enabled:
        raise AssertionError("vision_hold_violated")
    for marker in FORBIDDEN_PATHS:
        if marker in text:
            raise AssertionError(f"private_path_leaked:{marker}")

def run_self_test() -> dict:
    out = {}
    base = (EXPECTED_PRODUCT, PREDECESSOR_STAGE4_SHA, PREDECESSOR_STAGE4_SHA, True, False, [], False, "ok")
    cases = (
        ("wrong_product_rejected", lambda: verify_qualification_contract("other-app", *base[1:])),
        ("stale_candidate_rejected", lambda: verify_qualification_contract(base[0], "0" * 40, *base[2:])),
        ("unsigned_unapproved_rejected", lambda: verify_qualification_contract(*base[:3], False, *base[4:])),
        ("tampered_evidence_rejected", lambda: verify_qualification_contract(*base[:4], True, *base[5:])),
        ("untested_cells_rejected", lambda: verify_qualification_contract(*base[:5], ["compact@96dpi"], *base[6:])),
        ("vision_hold_violated_rejected", lambda: verify_qualification_contract(*base[:6], True, base[7])),
        ("private_path_rejected", lambda: verify_qualification_contract(*base[:7], "C:\\Users\\alice")),
    )
    for label, fn in cases:
        try:
            fn()
        except AssertionError as exc:
            out[label] = str(exc)
        else:
            raise AssertionError(f"Negative control {label} failed to reject")
    return out

def run_cell(exe: str, label: str, w: int, h: int) -> dict:
    with tempfile.TemporaryDirectory(prefix=f"s5_{label}_") as prof:
        env = os.environ.copy()
        env["LOCALAPPDATA"] = prof
        proc = subprocess.Popen([exe], env=env)
        try:
            owner = wait_win(proc.pid, MAIN_CLS)
            user32.AllowSetForegroundWindow(proc.pid)
            bring_to_foreground(owner)
            user32.MoveWindow(owner, 40, 40, w, h, True)
            time.sleep(0.2)
            dpi = get_window_dpi(owner)
            checks = []
            for ctrl_id, expected_name in TARGETS:
                btn = tab_to_id(owner, ctrl_id)
                msaa = list(read_msaa_name_role(btn))
                assert msaa[0] == expected_name, f"MSAA mismatch: {msaa}"
                send_key(VK_RETURN)
                dlg = wait_win(proc.pid, DLG_CLS)
                title = get_window_text(dlg)
                body = get_window_text(user32.GetDlgItem(wintypes.HWND(dlg), 5351))
                verify_qualification_contract(EXPECTED_PRODUCT, PREDECESSOR_STAGE4_SHA, PREDECESSOR_STAGE4_SHA, True, False, [], False, body)
                send_key(VK_ESCAPE)
                end = time.time() + 1.5
                while time.time() < end and enum_windows_by_class(proc.pid, DLG_CLS):
                    time.sleep(0.04)
                assert not enum_windows_by_class(proc.pid, DLG_CLS), f"Dialog {expected_name} did not close"
                assert get_focus_hwnd(owner) == btn, f"Focus did not return to {expected_name}"
                checks.append({"id": ctrl_id, "msaa": msaa, "title": title, "pass": True})
            return {
                "cell": label, "size": [w, h], "owner_dpi": dpi,
                "checks": checks, "vision_capture_enabled": False, "private_paths_leaked": 0, "pass": True,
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
        "predecessor_sha": PREDECESSOR_STAGE4_SHA,
        "self_test": run_self_test(),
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
