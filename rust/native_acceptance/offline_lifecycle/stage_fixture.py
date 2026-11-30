"""Create deterministic native QA ZIPs from explicitly pinned local EXEs (not releases)."""

import argparse
from dataclasses import asdict
import hashlib
import json
from pathlib import Path
import stat
from zipfile import ZIP_STORED, ZipFile, ZipInfo

from runner import (
    EXE,
    INVENTORY,
    Pin,
    Refused,
    create_workspace,
    digest,
    require_regular,
)

MANIFEST = (
    Path(__file__).resolve().parents[2]
    / "app/src/views/crew_run_panel/crew_qa.manifest"
)


def stage(exe: Path, expected: str, output: Path) -> Pin:
    require_regular(exe)
    data = exe.read_bytes()
    if data[:2] != b"MZ" or hashlib.sha256(data).hexdigest() != expected:
        raise Refused("fixture_exe_pin")
    files = {
        EXE: data,
        EXE + ".manifest": MANIFEST.read_bytes(),
        "START-HERE.txt": b"Native lifecycle QA fixture. For synthetic tests only. No model or runtime.\n",
    }
    raw = "".join(
        f"{hashlib.sha256(payload).hexdigest()}  {name}\n"
        for name, payload in sorted(files.items())
    ).encode("ascii")
    files[INVENTORY] = raw
    with ZipFile(output, "x", compression=ZIP_STORED) as z:
        for name, payload in sorted(files.items()):
            info = ZipInfo(name)
            info.create_system = 3
            info.external_attr = (stat.S_IFREG | 0o644) << 16
            z.writestr(info, payload)
    return Pin(digest(output), hashlib.sha256(raw).hexdigest())


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", required=True, type=Path)
    for role in ("prior", "candidate"):
        parser.add_argument("--" + role, required=True, type=Path)
        parser.add_argument("--" + role + "-exe-sha256", required=True)
    args = parser.parse_args()
    if args.prior_exe_sha256 == args.candidate_exe_sha256:
        raise Refused("identical_executables")
    root = create_workspace(args.out)
    pins = {
        role: asdict(
            stage(
                getattr(args, role),
                getattr(args, role + "_exe_sha256"),
                root / (role + ".zip"),
            )
        )
        for role in ("prior", "candidate")
    }
    raw = json.dumps(pins, indent=2) + "\n"
    with (root / "pins.json").open("x", encoding="ascii", newline="\n") as out:
        out.write(raw)
    print(raw, end="")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
