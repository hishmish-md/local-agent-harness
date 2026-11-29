"""Summarize only evidence visible in the public replay frames."""

from collections.abc import Sequence
from typing import Literal, TypedDict

from workstreams.experience.receipt_replay_demo import cli as replay_cli

Coverage = Literal["covered", "not_covered", "unknown"]
_DEMOS = ("contact-loss", "normal", "stale-ack")


class Observations(TypedDict):
    matching_stop: Coverage
    stale_acknowledgment: Coverage
    contact_loss: Coverage
    missing_count: Coverage
    explicit_zero: Coverage


class Row(Observations):
    demo: str


def observe(frames: Sequence[replay_cli.Frame]) -> Observations:
    """Report exercised behavior, not a pass verdict for the scenario."""
    initial: Coverage = "not_covered" if frames else "unknown"
    matching = stale = contact = missing = zero = initial
    previous = None
    for frame in frames:
        receipt = frame["receipt"]
        status = receipt["status"]
        known = receipt["known"]
        if frame["event"] == "halt_acknowledged":
            if previous == "halt_requested" and status == "halt_confirmed":
                matching = "covered"
            else:
                # Acknowledgment is visible, but correlation IDs are not.
                stale = "unknown"
        if frame["event"] == "contact_lost":
            if known.get("contact_lost") is True:
                contact = "covered"
            elif contact != "covered":
                contact = "unknown"
        if "last_reported_in_flight_steps" not in known:
            missing = "covered"
        else:
            count = known["last_reported_in_flight_steps"]
            if type(count) is int and count == 0:
                zero = "covered"
        previous = status

    return {
        "matching_stop": matching,
        "stale_acknowledgment": stale,
        "contact_loss": contact,
        "missing_count": missing,
        "explicit_zero": zero,
    }


def build_report() -> list[Row]:
    return [{"demo": name, **observe(replay_cli.replay(name))} for name in _DEMOS]
