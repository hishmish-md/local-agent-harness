"""Offline CLI for pinned PLAN-CONTROLLER-CONTRACT boundary acceptance and manifest."""

from __future__ import annotations

import sys
from typing import Any

_NORM = __file__.replace("\\", "/")
_DIR = _NORM.rsplit("/", 1)[0]
if _DIR not in sys.path:
    sys.path.insert(0, _DIR)

from boundary_runner import (
    BOUNDARY_REPORT_SCHEMA,
    build_qualified_contract_fixture,
    run_boundary_suite,
    serialize_json,
)
from compatibility_manifest import build_compatibility_manifest


def _invalid_arg_payload() -> tuple[dict[str, Any], int]:
    return (
        {
            "schema": BOUNDARY_REPORT_SCHEMA,
            "schema_version": 1,
            "status": "rejected",
            "exit_code": 2,
            "reason": "invalid_argument",
            "simulated": True,
            "executed": False,
            "execution_triggered": False,
            "live_action_authorized": False,
            "steps": [],
        },
        2,
    )


def _write_lf(text: str) -> None:
    sys.stdout.buffer.write((text + "\n").encode("utf-8"))
    sys.stdout.buffer.flush()


def main(argv: list[str] | None = None) -> int:
    args = sys.argv[1:] if argv is None else list(argv)
    if len(args) != 1:
        payload, code = _invalid_arg_payload()
    elif args[0] == "--run":
        payload, code = run_boundary_suite()
    elif args[0] == "--fixture":
        payload, code = build_qualified_contract_fixture()
    elif args[0] == "--manifest":
        payload, code = build_compatibility_manifest()
    else:
        payload, code = _invalid_arg_payload()
    _write_lf(serialize_json(payload))
    return code


if __name__ == "__main__":
    raise SystemExit(main())
