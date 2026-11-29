"""Print coverage of the fixed offline replay catalog."""

import json
import sys

from workstreams.experience.replay_fixture_coverage.report import build_report

_USAGE = b"Usage: python -B -m workstreams.experience.replay_fixture_coverage --demo\n"


def main() -> int:
    if sys.argv[1:] != ["--demo"]:
        sys.stdout.buffer.write(_USAGE)
        return 2
    text = json.dumps({"scenarios": build_report()}, separators=(",", ":"))
    sys.stdout.buffer.write((text + "\n").encode("utf-8"))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
