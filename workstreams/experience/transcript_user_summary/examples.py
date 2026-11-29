"""Run the fixed receipt integration examples through the public APIs."""

import sys

from workstreams.experience.transcript_user_summary.__main__ import REFUSAL
from workstreams.experience.transcript_user_summary.summary import render_summary

_NAMES = ("normal", "stale-ack", "contact-loss", "refusal")


def build_case(name: str) -> object:
    if name not in _NAMES:
        return None
    from workstreams.experience.run_receipt_transcript.transcript import (
        build_transcript,
    )

    if name != "refusal":
        return build_transcript(name)
    stale = build_transcript("stale-ack")
    steps = stale["steps"]
    # Keep the stale evidence; change only the last status to claim confirmation.
    return {**stale, "steps": [*steps[:-1], {**steps[-1], "status": "halt_confirmed"}]}


def main() -> int:
    args = sys.argv[1:]
    if len(args) == 2 and args[0] == "--demo" and args[1] in _NAMES:
        try:
            summary = render_summary(build_case(args[1]))
        except (ImportError, RuntimeError):
            summary = None
        if summary is not None:
            sys.stdout.buffer.write(summary.encode("utf-8"))
            return 0
    sys.stdout.buffer.write(REFUSAL)
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
