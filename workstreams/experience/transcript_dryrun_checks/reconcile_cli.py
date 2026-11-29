"""Demonstrate the fixed reconciliation outcomes without exposing input."""

import sys

from workstreams.experience.transcript_dryrun_checks.reconcile import (
    reconcile_transcript,
)

_REFUSAL = b"Transcript reconciliation refused.\n"


def _candidate(name: str) -> object:
    from workstreams.experience.run_receipt_transcript.transcript import (
        build_transcript,
    )

    if name == "valid":
        return build_transcript("normal")
    stale = build_transcript("stale-ack")
    if name == "ambiguous":
        return stale
    steps = stale["steps"]
    return {**stale, "steps": [*steps[:-1], {**steps[-1], "status": "halt_confirmed"}]}


def main() -> int:
    args = sys.argv[1:]
    if (
        len(args) == 2
        and args[0] == "--demo"
        and args[1] in ("valid", "inconsistent", "ambiguous")
    ):
        try:
            outcome = reconcile_transcript(_candidate(args[1]))
        except (ImportError, RuntimeError):
            outcome = None
        if outcome is not None:
            text = (
                b"Transcript consistent.\n"
                if outcome.verdict == "consistent"
                else b"Transcript permitted; evidence incomplete.\n"
            )
            sys.stdout.buffer.write(text)
            return 0
    sys.stdout.buffer.write(_REFUSAL)
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
