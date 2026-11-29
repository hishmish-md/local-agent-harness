"""Validate the shape of a decoded synthetic run receipt transcript."""

from __future__ import annotations

from typing import TYPE_CHECKING, TypeGuard

if TYPE_CHECKING:
    from workstreams.experience.run_receipt_transcript.transcript import Transcript

_ENVELOPE = frozenset({"schema_version", "scenario", "simulated", "executed", "steps"})
_STEP = frozenset({"step", "status", "facts", "unknown", "counts"})
_SCENARIOS = ("normal", "stale-ack", "contact-loss")
_STATUSES = (
    "ready",
    "running",
    "halt_requested",
    "halt_confirmed",
    "completed",
    "contact_lost",
)
_FACTS = (
    "run_started",
    "stop_requested",
    "stop_confirmed",
    "stop_unconfirmed_after_ack",
    "run_completed",
    "in_flight_count_reported",
    "contact_lost",
)
_UNKNOWNS = ("halt_confirmation", "current_activity", "started_step_outcome")
_COUNTS = ("last_reported_completed_steps", "last_reported_in_flight_steps")


def _record(value: object, keys: frozenset[str]) -> TypeGuard[dict[str, object]]:
    return type(value) is dict and value.keys() == keys


def _count_fields(value: object) -> bool:
    return type(value) is dict and all(
        type(key) is str and key in _COUNTS and type(count) is int and count >= 0
        for key, count in value.items()
    )


def _labels(value: object, allowed: tuple[str, ...]) -> TypeGuard[list[str]]:
    return (
        type(value) is list
        and all(type(label) is str and label in allowed for label in value)
        and len(set(value)) == len(value)
    )


def _valid_step(value: object, position: int) -> bool:
    if not _record(value, _STEP):
        return False
    step, status, unknown = value["step"], value["status"], value["unknown"]
    return (
        type(step) is int
        and step == position
        and type(status) is str
        and status in _STATUSES
        and _labels(value["facts"], _FACTS)
        and _labels(unknown, _UNKNOWNS)
        and unknown == [label for label in _UNKNOWNS if label in unknown]
        and _count_fields(value["counts"])
    )


def validate_transcript(value: object) -> TypeGuard[Transcript]:
    """Check v1 shape, without normalizing values or checking state transitions."""
    if not _record(value, _ENVELOPE):
        return False
    version, scenario, steps = (
        value["schema_version"],
        value["scenario"],
        value["steps"],
    )
    return (
        type(version) is int
        and version == 1
        and type(scenario) is str
        and scenario in _SCENARIOS
        and value["simulated"] is True
        and value["executed"] is False
        and type(steps) is list
        and bool(steps)
        and all(_valid_step(step, position) for position, step in enumerate(steps, 1))
    )
