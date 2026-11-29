"""Offline CLI for dryrun_plan_envelope_v1 fixed demos."""

from __future__ import annotations

import sys
from typing import Sequence

_NORM = __file__.replace("\\", "/")
_DIR = _NORM.rsplit("/", 1)[0]
if _DIR not in sys.path:
    sys.path.insert(0, _DIR)

from envelope import (
    DEMO_ALIASES,
    build_demo_envelope,
    refuse_envelope,
    serialize_envelope,
)


def run_cli(argv: Sequence[str] | None = None) -> tuple[str, int]:
    """Parse fixed demo arguments and return (json_output, exit_code)."""
    args = list(sys.argv[1:] if argv is None else argv)
    if len(args) == 1 and args[0] == "--demo":
        payload, code = build_demo_envelope("valid")
        return serialize_envelope(payload), code

    if len(args) == 2 and args[0] == "--demo":
        alias = args[1]
        if alias not in DEMO_ALIASES:
            payload, code = refuse_envelope("unknown_alias")
            return serialize_envelope(payload), code
        payload, code = build_demo_envelope(alias)
        return serialize_envelope(payload), code

    payload, code = refuse_envelope("invalid_argument")
    return serialize_envelope(payload), code


def main(argv: Sequence[str] | None = None) -> int:
    """Emit deterministic JSON envelope to stdout and return exit code."""
    output, code = run_cli(argv)
    sys.stdout.write(output + "\n")
    return code


if __name__ == "__main__":
    raise SystemExit(main())
