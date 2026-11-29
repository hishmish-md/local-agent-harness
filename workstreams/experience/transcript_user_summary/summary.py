"""Render validated synthetic evidence as a short tester receipt."""

from workstreams.experience.transcript_dryrun_checks.reconcile import (
    reconcile_transcript,
)
from workstreams.experience.transcript_dryrun_checks.validate import validate_transcript


def render_summary(value: object) -> str | None:
    """Return the complete summary, or None without exposing partial facts."""
    if not validate_transcript(value):
        return None
    result = reconcile_transcript(value)
    if result is None:
        return None

    steps = value["steps"]
    last = steps[-1]
    lines = ["Simulated receipt (no live execution)."]
    lost = any(
        step["status"] == "contact_lost" or "contact_lost" in step["facts"]
        for step in steps
    )
    if lost:
        lines.append("Contact lost. Current activity is unknown.")
    elif "current_activity" in last["unknown"]:
        lines.append("Current activity is unknown.")
    if result.stop_confirmed:
        lines.append("Stop confirmed.")
    elif any(
        step["status"] in ("halt_requested", "halt_confirmed")
        or "halt_confirmation" in step["unknown"]
        for step in steps
    ):
        lines.append("Stop not confirmed.")
    if any("started_step_outcome" in step["unknown"] for step in steps):
        lines.append("The outcome of the step that already started is unknown.")

    counts = last["counts"]
    in_flight = counts.get("last_reported_in_flight_steps")
    completed = counts.get("last_reported_completed_steps")
    lines.append(
        "No in-flight count reported."
        if in_flight is None
        else f"Last reported: {in_flight} in flight"
    )
    lines.append(
        "No completed-step count reported."
        if completed is None
        else f"Last reported completed steps: {completed}"
    )
    return "\n".join(lines) + "\n"
