"""Offline CLI for PLAN-PREVIEW-CARD (plan_preview_card_v1)."""

from __future__ import annotations

import sys
from typing import Sequence

_NORM = __file__.replace("\\", "/")
_DIR = _NORM.rsplit("/", 1)[0]
if _DIR not in sys.path:
    sys.path.insert(0, _DIR)

from preview_card import (
    CARD_DEMO_CASES,
    refuse_card,
    render_card_json,
    render_card_text,
    run_card_demo,
)


def _render(card: dict[str, object], fmt: str) -> str:
    if fmt == "json":
        return render_card_json(card)
    return render_card_text(card)


def run_cli(argv: Sequence[str] | None = None) -> tuple[str, int]:
    """Parse fixed demo arguments and return (rendered_output, exit_code)."""
    args = list(sys.argv[1:] if argv is None else argv)
    if len(args) == 1 and args[0] == "--demo":
        card, code = run_card_demo("valid")
        return _render(card, "text"), code

    if len(args) == 2 and args[0] == "--demo":
        case_name = args[1]
        if case_name not in CARD_DEMO_CASES:
            card, code = refuse_card("unknown_demo")
            return _render(card, "text"), code
        card, code = run_card_demo(case_name)
        return _render(card, "text"), code

    if len(args) == 4 and args[0] == "--demo" and args[2] == "--format":
        case_name, fmt = args[1], args[3]
        if fmt not in ("text", "json"):
            card, code = refuse_card("invalid_argument")
            return _render(card, "text"), code
        if case_name not in CARD_DEMO_CASES:
            card, code = refuse_card("unknown_demo")
            return _render(card, fmt), code
        card, code = run_card_demo(case_name)
        return _render(card, fmt), code

    card, code = refuse_card("invalid_argument")
    return _render(card, "text"), code


def main(argv: Sequence[str] | None = None) -> int:
    """Emit canonical LF UTF-8 preview card and return exit code."""
    output, code = run_cli(argv)
    sys.stdout.buffer.write((output + "\n").encode("utf-8"))
    return code


if __name__ == "__main__":
    raise SystemExit(main())
