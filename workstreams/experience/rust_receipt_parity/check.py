"""Run offline Rust tests and compare independent Rust receipts to Python."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from typing import TypedDict

from workstreams.experience.transcript_dryrun_checks.validate import validate_transcript
from workstreams.experience.transcript_user_summary.examples import build_case

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
NAMES = ("normal", "stale-ack", "contact-loss", "refusal")
REFERENCE = "workstreams.experience.transcript_user_summary.examples"
MANIFEST = "workstreams/experience/rust_receipt_parity/Cargo.toml"


class Result(TypedDict):
    exit: int
    stdout: str


class ParityError(Exception):
    """A prerequisite or a verdict comparison failed."""


def observations(name: str) -> bytes:
    """Encode only public evidence, never the scenario label or expected verdict."""
    value = build_case(name)
    if not validate_transcript(value):
        raise ParityError(f"{name}: reference evidence shape is invalid")
    lines = []
    for step in value["steps"]:
        facts, unknown, counts = step["facts"], step["unknown"], step["counts"]
        flags = "".join(
            flag
            for flag, present in (
                ("A", "stop_confirmed" in facts),
                (
                    "U",
                    "halt_confirmation" in unknown
                    or "stop_unconfirmed_after_ack" in facts,
                ),
                ("L", "contact_lost" in facts),
                ("C", "current_activity" in unknown),
                ("S", "started_step_outcome" in unknown),
            )
            if present
        )
        in_flight = counts.get("last_reported_in_flight_steps")
        completed = counts.get("last_reported_completed_steps")
        lines.append(
            f"{step['status']} {flags or '-'} "
            f"{'-' if in_flight is None else in_flight} "
            f"{'-' if completed is None else completed}\n"
        )
    return "".join(lines).encode("ascii")


def result(command: list[str], data: bytes = b"") -> Result:
    run = subprocess.run(command, cwd=ROOT, input=data, capture_output=True, timeout=30)
    if run.stderr:
        raise ParityError(f"{Path(command[0]).name}: unexpected stderr: {run.stderr!r}")
    return {"exit": run.returncode, "stdout": run.stdout.decode("utf-8")}


def compare(name: str, expected: Result, actual: Result) -> None:
    if actual != expected:
        raise ParityError(f"{name}: expected {expected!r}, got {actual!r}")


def check() -> None:
    reference = {
        name: result([sys.executable, "-B", "-m", REFERENCE, "--demo", name])
        for name in NAMES
    }
    exported: object = json.loads((HERE / "expected.json").read_bytes())
    # Compare canonical JSON to prevent bool/float values matching integers.
    if json.dumps(exported, sort_keys=True) != json.dumps(reference, sort_keys=True):
        raise ParityError(
            "Python reference no longer matches the exported expectations"
        )

    with tempfile.TemporaryDirectory(prefix="rust-receipt-parity-") as directory:
        env = {**os.environ, "CARGO_TARGET_DIR": directory}
        options = ["--locked", "--offline", "--manifest-path", MANIFEST]
        for action in ("test", "build"):
            subprocess.run(
                ["cargo", action, *options], cwd=ROOT, env=env, check=True, timeout=120
            )
        suffix = ".exe" if os.name == "nt" else ""
        binary = [str(Path(directory) / "debug" / f"rust_receipt_parity{suffix}")]
        actual = {name: result(binary, observations(name)) for name in NAMES}
        for name in NAMES:
            compare(name, reference[name], actual[name])
            print(
                f"PASS {name}: exit {actual[name]['exit']}, stdout byte-for-byte, empty stderr"
            )

        # Remove just the matching ACK evidence. Rust must compute an otherwise
        # identical receipt with the opposite Stop verdict, and comparison must fail.
        normal = observations("normal")
        wrong_input = normal.replace(b"halt_confirmed AS ", b"halt_confirmed S ", 1)
        if wrong_input == normal:
            raise ParityError("wrong-verdict control could not remove the matching ACK")
        wrong = result(binary, wrong_input)
        restored = wrong["stdout"].replace(
            "Stop not confirmed.\n", "Stop confirmed.\n", 1
        )
        if (
            restored == wrong["stdout"]
            or {**wrong, "stdout": restored} != reference["normal"]
        ):
            raise ParityError("wrong-verdict control did not isolate the Stop verdict")
        try:
            compare("wrong-verdict control", reference["normal"], wrong)
        except ParityError:
            print(
                "PASS wrong-verdict control: changing only the Stop verdict fails parity"
            )
        else:
            raise ParityError("wrong-verdict control was accepted")


def main() -> int:
    if len(sys.argv) != 1:
        print("This check takes no arguments.", file=sys.stderr)
        return 2
    try:
        check()
    except (OSError, ValueError, subprocess.SubprocessError, ParityError) as error:
        print(f"FAIL: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
