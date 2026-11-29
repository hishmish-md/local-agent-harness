"""Run a fixed synthetic case through the transcript schema check."""

import sys

from workstreams.experience.transcript_dryrun_checks.validate import validate_transcript

_REFUSAL = b"Transcript validation refused.\n"


def _demo_is_valid(name: str) -> bool:
    try:
        from workstreams.experience.run_receipt_transcript import transcript
    except ImportError:
        return False
    try:
        source = transcript.build_transcript("contact-loss")
    except transcript.TranscriptUnavailable:
        return False
    if not validate_transcript(source):
        return False
    if name == "valid":
        return True
    steps = source["steps"]
    invalid_step = {
        **steps[-1],
        "counts": {**steps[-1]["counts"], "last_reported_in_flight_steps": False},
    }
    return validate_transcript({**source, "steps": [*steps[:-1], invalid_step]})


def main() -> int:
    args = sys.argv[1:]
    if len(args) == 2 and args[0] == "--demo" and args[1] in ("valid", "invalid"):
        if _demo_is_valid(args[1]):
            sys.stdout.buffer.write(b"Transcript schema valid.\n")
            return 0
    sys.stdout.buffer.write(_REFUSAL)
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
