"""Show the projected receipt after each event in a fixed synthetic run."""

import json
import sys
from typing import TypedDict

from workstreams.experience.runtime_receipt_projection import projection as p

_USAGE = b"Usage: python -B -m workstreams.experience.receipt_replay_demo.cli --demo {normal,stale-ack,contact-loss}\n"
_RUN = "synthetic-replay-run"
_REQUEST = "synthetic-replay-request"
_START = p.RunStarted(_RUN)
_STOP = p.HaltRequested(_RUN, _REQUEST)
_SCENARIOS: dict[str, tuple[p.Event, ...]] = {
    "normal": (_START, _STOP, p.HaltAcknowledged(_RUN, _REQUEST)),
    "stale-ack": (_START, _STOP, p.HaltAcknowledged(_RUN, "synthetic-older-request")),
    "contact-loss": (_START, _STOP, p.StepCountReported(_RUN, 0), p.ContactLost(_RUN)),
}
_EVENT_NAMES = {
    p.RunStarted: "run_started",
    p.HaltRequested: "halt_requested",
    p.HaltAcknowledged: "halt_acknowledged",
    p.StepCountReported: "step_count_reported",
    p.ContactLost: "contact_lost",
}


class Frame(TypedDict):
    step: int
    event: str
    receipt: p.Receipt


def replay(name: str) -> tuple[Frame, ...]:
    """Project only the evidence available at each step of the named demo."""
    events = _SCENARIOS.get(name, ())
    return tuple(
        Frame(
            step=step,
            event=_EVENT_NAMES[type(event)],
            receipt=p.project(_RUN, events[:step]),
        )
        for step, event in enumerate(events, 1)
    )


def main() -> int:
    args = sys.argv[1:]
    frames = replay(args[1]) if len(args) == 2 and args[0] == "--demo" else ()
    if not frames:
        sys.stdout.buffer.write(_USAGE)
        return 2
    text = "".join(json.dumps(frame, separators=(",", ":")) + "\n" for frame in frames)
    sys.stdout.buffer.write(text.encode("utf-8"))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
