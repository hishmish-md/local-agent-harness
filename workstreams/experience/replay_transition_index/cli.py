"""Read-only query of synthetic replay status changes."""

import json
import sys
from pathlib import Path

_USAGE = b"Usage: cli.py --demo [requested-to-confirmed|running-to-requested|requested-to-contact-lost|confirmed-to-contact-lost]\n"


def main() -> int:
    args = sys.argv[1:]
    if not args or args[0] != "--demo" or len(args) > 2:
        sys.stdout.buffer.write(_USAGE)
        return 2
    selection = args[1] if len(args) == 2 else "requested-to-confirmed"

    # Direct script invocation does not place the repo root on sys.path.
    if not __package__:
        sys.path.insert(0, str(Path(__file__).resolve().parents[3]))
    try:
        from workstreams.experience.replay_transition_index import index
    except ImportError:
        sys.stdout.buffer.write(b"Replay interface unavailable.\n")
        return 2
    try:
        matches = index.matching_aliases(selection)
    except index.ReplayUnavailable:
        sys.stdout.buffer.write(b"Replay interface unavailable.\n")
        return 2
    if matches is None:
        sys.stdout.buffer.write(_USAGE)
        return 2
    text = json.dumps(
        {"transition": selection, "matches": matches}, separators=(",", ":")
    )
    sys.stdout.buffer.write((text + "\n").encode("utf-8"))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
