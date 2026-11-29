"""Read-only employee projection for an ordered synthetic lifecycle log."""

import json
import sys
from collections.abc import Iterable
from dataclasses import dataclass
from typing import Literal, TypedDict


@dataclass(frozen=True, slots=True)
class RunStarted:
    run_id: str


@dataclass(frozen=True, slots=True)
class StepCountReported:
    run_id: str
    in_flight: int

    def __post_init__(self) -> None:
        if type(self.in_flight) is not int or self.in_flight < 0:
            raise ValueError("invalid step count")


@dataclass(frozen=True, slots=True)
class HaltRequested:
    run_id: str
    request_id: str


@dataclass(frozen=True, slots=True)
class HaltAcknowledged:
    run_id: str
    request_id: str


@dataclass(frozen=True, slots=True)
class RunCompleted:
    run_id: str


@dataclass(frozen=True, slots=True)
class ContactLost:
    run_id: str


Event = (
    RunStarted
    | StepCountReported
    | HaltRequested
    | HaltAcknowledged
    | RunCompleted
    | ContactLost
)
Status = Literal[
    "ready", "running", "halt_requested", "halt_confirmed", "completed", "contact_lost"
]
Unknown = Literal["halt_confirmation", "current_activity", "started_step_outcome"]


class Known(TypedDict, total=False):
    halt_requested: bool
    halt_confirmed: bool
    run_completed: bool
    contact_lost: bool
    last_reported_in_flight_steps: int


class Receipt(TypedDict):
    status: Status
    known: Known
    unknown: list[Unknown]


def _valid_id(value: object) -> bool:
    return type(value) is str and bool(value)


def project(run_id: str, events: Iterable[Event]) -> Receipt:
    """Fold one run's trusted synthetic events in their recorded order."""
    if not _valid_id(run_id):
        return {"status": "ready", "known": {}, "unknown": []}

    started = False
    pending_request: str | None = None
    halt_confirmed = False
    completed = False
    contact_lost = False
    last_count: int | None = None

    for event in events:
        if not _valid_id(event.run_id) or event.run_id != run_id:
            continue
        if isinstance(event, RunStarted):
            started = True
        elif not started:
            continue
        elif isinstance(event, ContactLost):
            contact_lost = True
            break
        elif halt_confirmed or completed:
            continue
        elif isinstance(event, StepCountReported):
            last_count = event.in_flight
        elif (
            isinstance(event, HaltRequested)
            and pending_request is None
            and _valid_id(event.request_id)
        ):
            pending_request = event.request_id
        elif (
            isinstance(event, HaltAcknowledged)
            and pending_request is not None
            and _valid_id(event.request_id)
            and pending_request == event.request_id
        ):
            halt_confirmed = True
        elif isinstance(event, RunCompleted):
            completed = True

    status: Status
    if halt_confirmed:
        status = "halt_confirmed"
    elif completed:
        status = "completed"
    elif contact_lost:
        status = "contact_lost"
    elif pending_request is not None:
        status = "halt_requested"
    else:
        status = "running" if started else "ready"

    known: Known = {}
    unknown: list[Unknown] = []
    if pending_request is not None:
        known["halt_requested"] = True
        if halt_confirmed:
            known["halt_confirmed"] = True
        else:
            unknown.append("halt_confirmation")
    if completed:
        known["run_completed"] = True
    if contact_lost:
        known["contact_lost"] = True
        unknown.append("current_activity")
    if last_count is not None:
        known["last_reported_in_flight_steps"] = last_count
    if halt_confirmed:
        unknown.append("started_step_outcome")
    return {"status": status, "known": known, "unknown": unknown}


def main() -> int:
    if sys.argv[1:] != ["--demo"]:
        sys.stdout.buffer.write(b"Usage: projection.py --demo\n")
        return 2
    run = "demo-run"
    request = "demo-request"
    receipt = project(
        run,
        (
            RunStarted(run),
            HaltRequested(run, request),
            HaltAcknowledged(run, "unrelated-request"),
            StepCountReported(run, 0),
            HaltAcknowledged(run, request),
            ContactLost(run),
        ),
    )
    sys.stdout.buffer.write(
        (json.dumps(receipt, separators=(",", ":")) + "\n").encode("utf-8")
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
