"""Offline, observation-only gate; never runs either package."""

import json
from pathlib import Path
import sys

from .gate import compare
from .schema import Invalid, capture, load, policy


def path(value: str) -> Path | None:
    return None if value == "-" else Path(value)


def evaluate(args: list[str]) -> tuple[int, object]:
    if len(args) == 3:
        raw_a = raw_b = None
    elif len(args) == 6 and args[3] == "--raw":
        raw_a, raw_b = path(args[4]), path(args[5])
    else:
        raise Invalid
    pin, a, b = Path(args[0]), path(args[1]), path(args[2])
    if (a is None and raw_a is not None) or (b is None and raw_b is not None):
        raise Invalid
    return compare(
        policy(load(pin)),
        None if a is None else capture(load(a)),
        None if b is None else capture(load(b)),
        raw_a,
        raw_b,
    )


def main() -> int:
    try:
        code, report = evaluate(sys.argv[1:])
    except (OSError, ValueError, RecursionError):
        code, report = 2, {"status": "invalid_input"}
    sys.stdout.buffer.write(
        json.dumps(report, separators=(",", ":")).encode("ascii") + b"\n"
    )
    return code


if __name__ == "__main__":
    raise SystemExit(main())
