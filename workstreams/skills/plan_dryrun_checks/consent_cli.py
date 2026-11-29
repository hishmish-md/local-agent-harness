"""Offline CLI for ENVELOPE-CONSENT-CHECK (envelope_consent_check_v1)."""

from __future__ import annotations

import sys
from typing import Sequence

_NORM = __file__.replace("\\", "/")
_DIR = _NORM.rsplit("/", 1)[0]
if _DIR not in sys.path:
    sys.path.insert(0, _DIR)

from consent_check import (
    CONSENT_DEMO_CASES,
    reject_consent,
    run_consent_demo,
    serialize_consent_result,
)


def run_cli(argv: Sequence[str] | None = None) -> tuple[str, int]:
    """Parse fixed demo arguments and return (json_output, exit_code)."""
    args = list(sys.argv[1:] if argv is None else argv)
    if len(args) == 1 and args[0] == "--demo":
        payload, code = run_consent_demo("matched")
        return serialize_consent_result(payload), code

    if len(args) == 2 and args[0] == "--demo":
        case_name = args[1]
        if case_name not in CONSENT_DEMO_CASES:
            payload, code = reject_consent("unknown_demo")
            return serialize_consent_result(payload), code
        payload, code = run_consent_demo(case_name)
        return serialize_consent_result(payload), code

    payload, code = reject_consent("invalid_argument")
    return serialize_consent_result(payload), code


def main(argv: Sequence[str] | None = None) -> int:
    """Emit canonical LF UTF-8 JSON output and return exit code."""
    output, code = run_cli(argv)
    sys.stdout.buffer.write((output + "\n").encode("utf-8"))
    return code


if __name__ == "__main__":
    raise SystemExit(main())
