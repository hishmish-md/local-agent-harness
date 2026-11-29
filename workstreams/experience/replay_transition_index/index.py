"""Index adjacent status transitions from the public synthetic replay API."""

from __future__ import annotations

from typing import TYPE_CHECKING

from workstreams.experience.receipt_replay_demo import cli as replay_cli

if TYPE_CHECKING:
    from workstreams.experience.runtime_receipt_projection.projection import Status

_ALIASES = ("contact-loss", "normal", "stale-ack")
_TRANSITIONS: dict[str, tuple[Status, Status]] = {
    "requested-to-confirmed": ("halt_requested", "halt_confirmed"),
    "running-to-requested": ("running", "halt_requested"),
    "requested-to-contact-lost": ("halt_requested", "contact_lost"),
    "confirmed-to-contact-lost": ("halt_confirmed", "contact_lost"),
}


class ReplayUnavailable(RuntimeError):
    """An enumerated scenario no longer supplies replay frames."""


def matching_aliases(selection: str) -> tuple[str, ...] | None:
    """Return sorted matches, or None for an unrecognized selection."""
    transition = _TRANSITIONS.get(selection)
    if transition is None:
        return None
    if not callable(getattr(replay_cli, "replay", None)):
        raise ReplayUnavailable("Replay interface unavailable.")

    matches: list[str] = []
    for alias in _ALIASES:
        frames = replay_cli.replay(alias)
        if not frames:
            raise ReplayUnavailable("Replay interface unavailable.")
        statuses = tuple(frame["receipt"]["status"] for frame in frames)
        if transition in zip(statuses, statuses[1:]):
            matches.append(alias)
    return tuple(matches)
