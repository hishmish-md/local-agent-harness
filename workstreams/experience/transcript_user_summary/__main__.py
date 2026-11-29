"""Show fixed successful and refused tester receipt demos."""

import sys

from workstreams.experience.transcript_user_summary.summary import render_summary

REFUSAL = b"Tester receipt unavailable.\n"


def _demo(name: str) -> object:
    from workstreams.experience.run_receipt_transcript.transcript import (
        build_transcript,
    )

    if name == "valid":
        return build_transcript("contact-loss")
    transcript = build_transcript("stale-ack")
    steps = transcript["steps"]
    return {
        **transcript,
        "steps": [*steps[:-1], {**steps[-1], "status": "halt_confirmed"}],
    }


def main() -> int:
    args = sys.argv[1:]
    if len(args) == 2 and args[0] == "--demo" and args[1] in ("valid", "invalid"):
        try:
            text = render_summary(_demo(args[1]))
        except (ImportError, RuntimeError):
            text = None
        if text is not None:
            sys.stdout.buffer.write(text.encode("utf-8"))
            return 0
    sys.stdout.buffer.write(REFUSAL)
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
