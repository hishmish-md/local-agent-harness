"""Translate public replay receipts without replaying or projecting events."""

from collections.abc import Mapping
from typing import Literal, TypedDict

from workstreams.experience.receipt_replay_demo import cli as replay_cli

_SCENARIOS = ("normal", "stale-ack", "contact-loss")
_STATUSES = (
    "ready",
    "running",
    "halt_requested",
    "halt_confirmed",
    "completed",
    "contact_lost",
)
_UNKNOWN = ("halt_confirmation", "current_activity", "started_step_outcome")
_COUNTS = ("last_reported_completed_steps", "last_reported_in_flight_steps")


class TranscriptUnavailable(RuntimeError):
    """The requested transcript could not be built from the public replay."""


class Step(TypedDict):
    step: int
    status: str
    facts: list[str]
    unknown: list[str]
    counts: dict[str, int]


class Transcript(TypedDict):
    schema_version: Literal[1]
    scenario: str
    simulated: Literal[True]
    executed: Literal[False]
    steps: list[Step]


def _counts(known: Mapping[str, object]) -> dict[str, int]:
    counts = {}
    for key in _COUNTS:
        if key not in known:
            continue
        value = known[key]
        if type(value) is not int or value < 0:
            raise TranscriptUnavailable
        counts[key] = value
    return counts


def _steps(frames: tuple[replay_cli.Frame, ...]) -> list[Step]:
    steps: list[Step] = []
    previous = None
    contact_was_lost = False
    for position, frame in enumerate(frames, 1):
        receipt = frame["receipt"]
        status = receipt["status"]
        if (
            type(frame["step"]) is not int
            or frame["step"] != position
            or status not in _STATUSES
        ):
            raise TranscriptUnavailable
        event = frame["event"]
        known = receipt["known"]
        unknown = receipt["unknown"]
        if not isinstance(known, dict) or not isinstance(unknown, list):
            raise TranscriptUnavailable
        if (status == "halt_requested" and known.get("halt_requested") is False) or (
            status == "completed" and known.get("run_completed") is False
        ):
            raise TranscriptUnavailable
        if status == "halt_confirmed" and (
            known.get("halt_confirmed") is not True or "halt_confirmation" in unknown
        ):
            raise TranscriptUnavailable
        loss_observed = known.get("contact_lost") is True
        if status == "halt_confirmed" and previous != status:
            if contact_was_lost or previous != "halt_requested":
                raise TranscriptUnavailable
            if loss_observed:
                # A single observation cannot establish which came first.
                status = "contact_lost"
                unknown = [*unknown, "halt_confirmation", "current_activity"]
            elif event != "halt_acknowledged":
                raise TranscriptUnavailable
        counts = _counts(known)
        facts: list[str] = []
        if event == "run_started" and status == "running" and previous != status:
            facts.append("run_started")
        if status == "halt_requested" and previous != status:
            facts.append("stop_requested")
        if status == "halt_confirmed" and previous != status:
            facts.append("stop_confirmed")
        if event == "halt_acknowledged" and previous == status == "halt_requested":
            facts.append("stop_unconfirmed_after_ack")
        if status == "completed" and previous != status:
            facts.append("run_completed")
        if event == "step_count_reported" and "last_reported_in_flight_steps" in counts:
            facts.append("in_flight_count_reported")
        if loss_observed and not contact_was_lost:
            facts.append("contact_lost")
            contact_was_lost = True
        steps.append(
            Step(
                step=position,
                status=status,
                facts=facts,
                unknown=[code for code in _UNKNOWN if code in unknown],
                counts=counts,
            )
        )
        previous = status
    return steps


def build_transcript(scenario: str) -> Transcript:
    if scenario not in _SCENARIOS or not callable(getattr(replay_cli, "replay", None)):
        raise TranscriptUnavailable
    try:
        frames = replay_cli.replay(scenario)
        if not frames:
            raise TranscriptUnavailable
        steps = _steps(frames)
    except (KeyError, TypeError, OSError, RuntimeError):
        raise TranscriptUnavailable from None
    return Transcript(
        schema_version=1, scenario=scenario, simulated=True, executed=False, steps=steps
    )
