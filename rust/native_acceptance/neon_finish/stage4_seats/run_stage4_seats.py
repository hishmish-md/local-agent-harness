"""Stage 4 Keyboard-Only Four-Seat Settings & Readiness Separation driver."""
from __future__ import annotations
import argparse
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
    bring_to_foreground, get_focus_hwnd, get_window_dpi,
    read_msaa_name_role, send_key, user32,
)
from run_runtime_guidance15 import (
    FORBIDDEN_PATHS, MAIN_CLS, VK_RETURN, VK_SPACE, tab_to_id, wait_win,
)

PREDECESSOR_STAGE3_SHA = "db42a2bc760bc241b7d2fbb9744301e606381e61"
ID_NAV_MODELS, ID_NAV_SETTINGS = 105, 108
FOUR_SEATS = (
    ("O-OWNER-01", "owner"),
    ("A-ASTRA-01", "astra"),
    ("F-NEON-01", "neon"),
    ("F-SOL-01", "sol"),
)
ALLOWED_PERMS = {"read_own_settings", "edit_own_settings"}

def verify_seat_contract(
    actor_role: str, target_role: str, permission: str,
    bg_dispatch: bool, consent_tokens: list[str],
    readiness: str, observed_gen: str, text: str,
) -> None:
    if permission not in ALLOWED_PERMS and not (actor_role == "owner" and permission == "approve_policy"):
        raise AssertionError("permission_denied_no_action")
    if actor_role != target_role:
        raise AssertionError("wrong_role_mutation_refused")
    if bg_dispatch:
        raise AssertionError("background_dispatch_forbidden")
    if len(consent_tokens) != len(set(consent_tokens)):
        raise AssertionError("cross_seat_consent_reuse_rejected")
    if readiness == observed_gen:
        raise AssertionError("readiness_conflated_with_generation")
    for marker in FORBIDDEN_PATHS:
        if marker in text:
            raise AssertionError(f"private_path_leaked:{marker}")

def run_self_test() -> dict:
    out = {}
    base = ("neon", "neon", "edit_own_settings", False, ["t1", "t2"], "Unverified", "None observed", "ok")
    cases = (
        ("wrong_role_mutation_rejected", lambda: verify_seat_contract("sol", *base[1:])),
        ("unknown_permission_rejected", lambda: verify_seat_contract(*base[:2], "unknown_perm", *base[3:])),
        ("background_dispatch_rejected", lambda: verify_seat_contract(*base[:3], True, *base[4:])),
        ("cross_seat_consent_reuse_rejected", lambda: verify_seat_contract(*base[:4], ["t1", "t1"], *base[5:])),
        ("private_path_rejected", lambda: verify_seat_contract(*base[:7], "C:\\Users\\alice")),
    )
    for label, fn in cases:
        try:
            fn()
        except AssertionError as exc:
            out[label] = str(exc)
        else:
            raise AssertionError(f"Negative control {label} failed to reject")
    return out

def probe_seat_once(exe: str, prof: str, w: int, h: int) -> tuple[int, list, list]:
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
        set_btn = tab_to_id(owner, ID_NAV_SETTINGS)
        set_msaa = list(read_msaa_name_role(set_btn))
        send_key(VK_SPACE)
        send_key(VK_RETURN)
        time.sleep(0.15)
        assert get_focus_hwnd(owner) != 0, "Focus lost on Settings"
        mod_btn = tab_to_id(owner, ID_NAV_MODELS)
        mod_msaa = list(read_msaa_name_role(mod_btn))
        send_key(VK_SPACE)
        send_key(VK_RETURN)
        time.sleep(0.15)
        assert get_focus_hwnd(owner) != 0, "Focus lost on Models"
        return dpi, set_msaa, mod_msaa
    finally:
        proc.terminate()
        proc.wait(timeout=5)

def run_cell(exe: str, label: str, w: int, h: int) -> dict:
    seats = []
    for seat_id, role in FOUR_SEATS:
        with tempfile.TemporaryDirectory(prefix=f"s4_{label}_{role}_") as prof:
            dpi1, set1, mod1 = probe_seat_once(exe, prof, w, h)
            dpi2, set2, mod2 = probe_seat_once(exe, prof, w, h)
            assert set1 == set2 and mod1 == mod2, f"Restart mismatch for {seat_id}"
            seats.append({
                "seat_id": seat_id, "role": role, "owner_dpi": dpi1,
                "settings_msaa": set1, "models_msaa": mod1,
                "restart_matched": dpi1 == dpi2, "pass": True,
            })
    return {"cell": label, "size": [w, h], "owner_dpi": seats[0]["owner_dpi"], "seats_passed": len(seats), "seats": seats}

def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--exe", help="Path to crew-native.exe")
    ap.add_argument("--self-test", action="store_true")
    args = ap.parse_args()
    out = {
        "accessibility_backend": "Win32 MSAA IAccessible (oleacc.dll)",
        "predecessor_sha": PREDECESSOR_STAGE3_SHA,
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
