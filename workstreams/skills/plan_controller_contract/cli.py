"""Offline CLI for PLAN-CONTROLLER-CONTRACT (plan_controller_input_v1)."""

from __future__ import annotations

import sys
from typing import Sequence

_NORM = __file__.replace("\\", "/")
_DIR = _NORM.rsplit("/", 1)[0]
if _DIR not in sys.path:
    sys.path.insert(0, _DIR)

from contract import (
    CONTRACT_DEMO_CASES,
    reject_controller_input,
    run_contract_demo,
    serialize_contract,
)


def run_cli(argv: Sequence[str] | None = None) -> tuple[str, int]:
    """Parse fixed demo arguments and return (json_output, exit_code)."""
    args = list(sys.argv[1:] if argv is None else argv)
    if len(args) == 1 and args[0] == "--demo":
        payload, code = run_contract_demo("all")
        return serialize_contract(payload), code

    if len(args) == 2 and args[0] == "--demo":
        case_name = args[1]
        if case_name not in CONTRACT_DEMO_CASES:
            payload, code = reject_controller_input("unknown_demo")
            return serialize_contract(payload), code
        payload, code = run_contract_demo(case_name)
        return serialize_contract(payload), code

    payload, code = reject_controller_input("invalid_argument")
    return serialize_contract(payload), code


def main(argv: Sequence[str] | None = None) -> int:
    """Emit canonical LF UTF-8 JSON output and return exit code."""
    output, code = run_cli(argv)
    sys.stdout.buffer.write((output + "\n").encode("utf-8"))
    return code


if __name__ == "__main__":
    raise SystemExit(main())
