"""Canonical 9-screen + 6-preview inventory and equal-count swap controls."""
from __future__ import annotations
import argparse
import json
import sys

SCREENS: dict[int, tuple[str, str]] = {
    100: ("home-chat", "Home & Chat"),
    101: ("crew-runs", "Crew Runs"),
    102: ("readiness", "Readiness"),
    103: ("skills", "Skills"),
    104: ("skill-creator", "Skill Creator"),
    105: ("models", "Models"),
    106: ("isolation", "Isolation"),
    107: ("portable", "Portable"),
    108: ("settings", "Settings"),
}

PREVIEWS: dict[int, tuple[str, str]] = {
    5300: ("observer-consent", "Observer"),
    5301: ("recording-replay", "Replay"),
    5302: ("qualification-release", "Qualify"),
    5303: ("runtime-settings", "Runtime"),
    5304: ("vision", "Vision"),
    5305: ("rollback", "Rollback"),
}

def expected_screen_msaa() -> dict[int, tuple[str, str]]:
    return {cid: (label, "push button") for cid, (_slug, label) in SCREENS.items()}

def expected_preview_msaa() -> dict[int, tuple[str, str]]:
    return {cid: (label, "push button") for cid, (_slug, label) in PREVIEWS.items()}

def verify_named_map(
    kind: str,
    observed: dict[int, tuple[str, str]],
    expected: dict[int, tuple[str, str]],
) -> None:
    if set(observed.keys()) != set(expected.keys()):
        raise AssertionError(f"{kind} id mismatch: {sorted(observed)} != {sorted(expected)}")
    for cid, exp in expected.items():
        if observed[cid] != exp:
            raise AssertionError(f"{kind} mismatch at {cid}: got {observed[cid]!r}, expected {exp!r}")

def run_self_test() -> dict:
    out = {}
    swapped_screens = expected_screen_msaa()
    swapped_screens[102], swapped_screens[103] = swapped_screens[103], swapped_screens[102]
    try:
        verify_named_map("screen", swapped_screens, expected_screen_msaa())
    except AssertionError as exc:
        out["swapped_screens_equal_count_rejected"] = str(exc)
    else:
        raise AssertionError("Failed to reject equal-count swapped screens")

    swapped_previews = expected_preview_msaa()
    swapped_previews[5300], swapped_previews[5301] = swapped_previews[5301], swapped_previews[5300]
    try:
        verify_named_map("preview", swapped_previews, expected_preview_msaa())
    except AssertionError as exc:
        out["swapped_previews_equal_count_rejected"] = str(exc)
    else:
        raise AssertionError("Failed to reject equal-count swapped previews")
    return out

def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--self-test", action="store_true")
    ap.parse_args()
    print(json.dumps({
        "screen_count": len(SCREENS),
        "preview_count": len(PREVIEWS),
        "self_test": run_self_test(),
    }, indent=2))
    return 0

if __name__ == "__main__":
    sys.exit(main())
