"""Adversarial test double for NEON-B23-RETURN-PACK-06 Stage D."""

from __future__ import annotations

import copy
import json
from pathlib import Path
import sys

_DIR = Path(__file__).resolve().parent
_CONTRACT_DIR = _DIR.parent / "plan_controller_contract"
if str(_CONTRACT_DIR) not in sys.path:
    sys.path.append(str(_CONTRACT_DIR))

from contract import build_controller_input  # noqa: E402


def main() -> int:
    args = sys.argv[1:]
    if len(args) != 2 or args[0] != "--lie" or args[1] not in ("order", "count", "execution"):
        sys.stdout.buffer.write(b"invalid_argument\n")
        return 2
    lie_mode = args[1]
    req = json.loads(sys.stdin.read())
    doc, _ = build_controller_input(req["envelope"], req["consent"], current_revision=req["current_revision"])
    forged = copy.deepcopy(doc)
    if lie_mode == "order" and len(forged["steps"]) >= 2:
        forged["steps"][0], forged["steps"][1] = forged["steps"][1], forged["steps"][0]
    elif lie_mode == "count" and forged["steps"]:
        forged["steps"] = forged["steps"][:-1]
    elif lie_mode == "execution":
        forged["executed"] = True
        forged["execution_triggered"] = True
    out = (json.dumps(forged, indent=2, sort_keys=False) + "\n").encode("utf-8")
    sys.stdout.buffer.write(out)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
