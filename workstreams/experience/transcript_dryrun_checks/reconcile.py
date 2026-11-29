"""Check observed Stop evidence in one already scoped synthetic transcript."""

from dataclasses import dataclass
from typing import Literal

from workstreams.experience.transcript_dryrun_checks.validate import validate_transcript


@dataclass(frozen=True)
class Reconciliation:
    verdict: Literal["consistent", "ambiguous"]
    stop_confirmed: bool


def reconcile_transcript(value: object) -> Reconciliation | None:
    """Return the supported conclusion, or None without any partial result."""
    if not validate_transcript(value):
        return None

    previous: str | None = None
    confirmed = False
    lost = False
    missing_support = False
    for step in value["steps"]:
        status, facts, unknown = step["status"], step["facts"], step["unknown"]
        confirmation = "stop_confirmed" in facts
        loss_observed = status == "contact_lost" or "contact_lost" in facts
        unconfirmed = (
            "halt_confirmation" in unknown or "stop_unconfirmed_after_ack" in facts
        )
        if (status == "halt_confirmed" or confirmation or confirmed) and unconfirmed:
            return None
        if confirmation and status != "halt_confirmed":
            return None
        if confirmed and status not in ("halt_confirmed", "contact_lost"):
            return None

        if confirmation and not confirmed:
            if lost:
                return None
            if previous == "halt_requested" and not loss_observed:
                confirmed = True
            else:
                missing_support = True
        if status == "halt_confirmed" and not confirmed:
            missing_support = True
        if loss_observed:
            lost = True
        previous = status

    verdict: Literal["consistent", "ambiguous"] = "consistent"
    if missing_support or lost or previous == "halt_requested":
        verdict = "ambiguous"
    return Reconciliation(verdict, confirmed)
