"""Emit a machine-readable synthetic receipt transcript."""

import json
import sys

_REFUSAL = b"Transcript unavailable.\n"


def main() -> int:
    args = sys.argv[1:]
    if len(args) != 2 or args[0] != "--demo":
        sys.stdout.buffer.write(_REFUSAL)
        return 2
    try:
        from workstreams.experience.run_receipt_transcript import transcript
    except ImportError:
        sys.stdout.buffer.write(_REFUSAL)
        return 2
    try:
        envelope = transcript.build_transcript(args[1])
    except transcript.TranscriptUnavailable:
        sys.stdout.buffer.write(_REFUSAL)
        return 2
    text = json.dumps(envelope, separators=(",", ":"))
    sys.stdout.buffer.write((text + "\n").encode("utf-8"))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
