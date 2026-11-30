"""Offline conformance check for a fixed four-seat synthetic export."""

from collections.abc import Sequence
from pathlib import Path
import os
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
FIXTURES = HERE / "fixtures"
MANIFEST = HERE / "Cargo.toml"
SEATS = (
    ("seat-a", "run-shared"),
    ("seat-b", "run-shared"),
    ("seat-c", "run-c"),
    ("seat-d", "run-d"),
)


class Mismatch(Exception):
    """Contains a known case name, never untrusted candidate bytes."""


def read_record(path: Path) -> bytes:
    if not path.is_file():
        raise ValueError
    with path.open("rb") as record:
        data = record.read(32769)
    if len(data) > 32768:
        raise ValueError
    return data


def run(binary: Path, args: Sequence[str], cwd: Path, data: bytes = b"") -> bytes:
    result = subprocess.run(
        [str(binary), *args], cwd=cwd, input=data, capture_output=True, timeout=20
    )
    if result.returncode != 0 or result.stderr:
        raise Mismatch("candidate output unavailable")
    return result.stdout


def same(case: str, expected: bytes, observed: bytes) -> None:
    if expected != observed:
        raise Mismatch(case)


def verify(binary: Path, data: bytes, cwd: Path) -> None:
    for seat, run_id in SEATS:
        try:
            actual = run(binary, ("--stdin", seat, run_id), cwd, data)
        except Mismatch:
            raise Mismatch(f"{seat}: receipt refused") from None
        # Checkout line-ending conversion is not a difference in the golden.
        expected = (
            (FIXTURES / f"{seat}.view.v1.tsv")
            .read_text(encoding="ascii")
            .encode("ascii")
        )
        same(f"{seat}: ordered receipt or labels differ", expected, actual)


def mutated(data: bytes, old: bytes, new: bytes) -> bytes:
    if data.count(old) != 1:
        raise Mismatch("mutation input was not uniquely bound")
    return data.replace(old, new, 1)


def negative_controls(binary: Path, data: bytes, cwd: Path) -> None:
    cross_seat = mutated(
        data,
        b"13\tseat-b\trun-shared\thalt_acknowledged",
        b"13\tseat-a\trun-shared\thalt_acknowledged",
    )
    cross_run = mutated(
        data,
        b"13\tseat-b\trun-shared\thalt_acknowledged",
        b"13\tseat-b\tother-run\thalt_acknowledged",
    )
    same_count = mutated(
        data,
        b"20\tseat-c\trun-c\tsimulated_step_observed\talpha",
        b"20\tseat-c\trun-c\tsimulated_step_observed\tdelta",
    )
    wrong = run(binary, ("--stdin", "seat-c", "run-c"), cwd, same_count)
    expected = (
        (FIXTURES / "seat-c.view.v1.tsv").read_text(encoding="ascii").encode("ascii")
    )
    # All output other than the ordered alias is identical (including count 2).
    same(
        "same-count control did not isolate the ordered alias",
        expected,
        mutated(wrong, b"steps\tdelta\tbravo\n", b"steps\talpha\tbravo\n"),
    )
    a = run(binary, ("--stdin", "seat-a", "run-shared"), cwd, cross_seat)
    b = run(binary, ("--stdin", "seat-b", "run-shared"), cwd, cross_run)
    if b"frame\t13\thalt_confirmed\tconfirmed" not in a or b"halt_confirmed" in b:
        raise Mismatch("cross-scope control did not change the Stop verdict")
    for name, changed, expected_case in (
        ("cross-seat ACK", cross_seat, "seat-a"),
        ("cross-run ACK", cross_run, "seat-b"),
        ("wrong same-count alias", same_count, "seat-c"),
    ):
        try:
            verify(binary, changed, cwd)
        except Mismatch as exc:
            if str(exc) != f"{expected_case}: ordered receipt or labels differ":
                raise
        else:
            raise Mismatch(f"negative control accepted: {name}")
        print(f"PASS: rejected {name}")


def check(export: Path | None) -> None:
    data = (
        read_record(export)
        if export is not None
        else read_record(FIXTURES / "four_seat.v1.tsv")
    )
    with tempfile.TemporaryDirectory(prefix="receipt-verifier-") as directory:
        cwd = Path(directory)
        env = {**os.environ, "CARGO_TARGET_DIR": directory}
        options = ["--quiet", "--locked", "--offline", "--manifest-path", str(MANIFEST)]
        for action in ("test", "build") if export is None else ("build",):
            subprocess.run(
                ["cargo", action, *options], cwd=ROOT, env=env, check=True, timeout=160
            )
        binary = (
            cwd
            / "debug"
            / ("rust_receipt_replay.exe" if os.name == "nt" else "rust_receipt_replay")
        )
        verify(binary, data, cwd)
        print("PASS: all four ordered receipts and labels match")
        if export is None:
            from workstreams.experience.rust_receipt_replay.reference import (
                Mismatch as ReferenceMismatch,
                differential,
            )

            try:
                cases, frames = differential(run, binary, cwd)
            except ReferenceMismatch as exc:
                raise Mismatch(str(exc)) from None
            print(
                f"PASS: Python/Rust differential: {cases} cases, {frames} scoped prefixes"
            )
            negative_controls(binary, data.replace(b"\r\n", b"\n"), cwd)


def main() -> int:
    args = sys.argv[1:]
    if args and (len(args) != 2 or args[0] != "--verify"):
        print("Usage: check.py [--verify FILE]")
        return 2
    try:
        check(Path(args[1]) if args else None)
    except Mismatch as error:
        print(f"FAIL: {error}")
        return 1
    except (OSError, ValueError, subprocess.SubprocessError):
        print("Receipt verification unavailable.")
        return 2
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
