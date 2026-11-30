"""Compare evidence without improving or reconstructing the observations."""

from dataclasses import dataclass
import hashlib
from pathlib import Path
import subprocess
import sys
import tempfile
from typing import Literal

from .schema import Capture, Policy, Scope, Snapshot, SEATS, read

Verdict = Literal["pass", "fail", "not_observable"]
PASS: Verdict = "pass"
FAIL: Verdict = "fail"
UNKNOWN: Verdict = "not_observable"
ROOT = Path(__file__).resolve().parents[3]
REPLAY = "workstreams.experience.rust_receipt_replay.check"
DIMENSIONS = (
    "identity",
    "visible_surface",
    "seat_isolation",
    "timed_no_confirmation",
    "raw_replay",
    "stale_ack_attempt",
    "confirmed_before_loss",
    "persisted_reopen",
    "native_observations",
    "physical_input",
)
RUNS: dict[str, str] = dict(zip(SEATS, ("run-shared", "run-shared", "run-c", "run-d")))


def result(value: bool) -> Verdict:
    return PASS if value else FAIL


def combine(*values: Verdict) -> Verdict:
    if FAIL in values:
        return FAIL
    return UNKNOWN if UNKNOWN in values else PASS


def isolation(policy: Policy, capture: Capture) -> Verdict:
    expected = tuple(zip(policy.journey, policy.journey[1:]))
    if len(capture.switches) > len(expected):
        return FAIL
    previous: Snapshot | None = None
    for switch, (source, target) in zip(capture.switches, expected):
        before, after, update = switch.before, switch.after, switch.shared_update
        if (before.selected, after.selected) != (
            source,
            target,
        ) or before.time >= after.time:
            return FAIL
        if previous is not None and (
            before.time < previous.time or before.shared != previous.shared
        ):
            return FAIL
        for seat in SEATS:
            if (
                before.histories[seat].run != RUNS[seat]
                or after.histories[seat].run != RUNS[seat]
            ):
                return FAIL
            if seat != target and before.histories[seat] != after.histories[seat]:
                return FAIL
        if before.shared != after.shared:
            if update is None or update not in policy.shared_updates:
                return FAIL
        elif update is not None:
            return FAIL
        previous = after
    return PASS if len(capture.switches) == len(expected) else UNKNOWN


@dataclass(frozen=True)
class Event:
    seq: int
    scope: Scope
    kind: str
    fields: tuple[str, ...]


def raw_check(data: bytes, cache: dict[bytes, Verdict]) -> Verdict:
    if data in cache:
        return cache[data]
    try:
        # Read once; give the predecessor the exact hashed bytes, not a path it
        # could reopen after a collector replaces the file. Never forward output.
        with tempfile.TemporaryDirectory(prefix="crew-replay-") as directory:
            copy = Path(directory) / "bound-v1.tsv"
            copy.write_bytes(data)
            check = subprocess.run(
                [sys.executable, "-B", "-m", REPLAY, "--verify", str(copy)],
                cwd=ROOT,
                capture_output=True,
                timeout=180,
            )
        verdict = (
            PASS
            if check.returncode == 0 and not check.stderr
            else FAIL
            if check.returncode == 1
            else UNKNOWN
        )
    except (OSError, subprocess.SubprocessError):
        verdict = UNKNOWN
    cache[data] = verdict
    return verdict


def events(data: bytes) -> tuple[Event, ...]:
    # Only inspect already admitted raw TSV. Do not create events from UI claims.
    rows = data.decode("ascii").splitlines()[1:-1]
    parsed = []
    for row in rows:
        seq, seat, run, kind, *fields = row.split("\t")
        parsed.append(Event(int(seq), Scope(seat, run), kind, tuple(fields)))
    return tuple(parsed)


def in_scope(scope: Scope, seat: str) -> bool:
    return scope == Scope(seat, RUNS[seat])


def attempt_checks(capture: Capture, raw: tuple[Event, ...]) -> tuple[Verdict, Verdict]:
    stale = UNKNOWN
    if capture.stale_ack is not None:
        case = capture.stale_ack
        stale = result(
            in_scope(case.scope, "seat-c")
            and case.request < case.ack
            and case.requested < case.observed
        )
        if stale == PASS and not raw:
            stale = UNKNOWN
        elif stale == PASS:
            own = [event for event in raw if event.scope == case.scope]
            requests = [e for e in own if e.kind == "halt_requested"]
            acks = [
                e for e in own if e.seq == case.ack and e.kind == "halt_acknowledged"
            ]
            stale = result(
                bool(
                    requests
                    and requests[0].seq == case.request
                    and len(acks) == 1
                    and requests[0].fields != acks[0].fields
                )
            )
    confirmed = UNKNOWN
    if capture.confirmed_loss is not None:
        c = capture.confirmed_loss
        confirmed = result(
            in_scope(c.scope, "seat-b")
            and c.request < c.ack < c.loss
            and c.ack_time < c.loss_time
        )
        if confirmed == PASS and not raw:
            confirmed = UNKNOWN
        elif confirmed == PASS:
            own = [event for event in raw if event.scope == c.scope]
            requests = [e for e in own if e.kind == "halt_requested"]
            losses = [e for e in own if e.kind == "contact_lost"]
            acks = [e for e in own if e.seq == c.ack]
            confirmed = result(
                bool(
                    requests
                    and requests[0].seq == c.request
                    and losses
                    and losses[0].seq == c.loss
                    and len(acks) == 1
                    and acks[0].kind == "halt_acknowledged"
                    and acks[0].fields == requests[0].fields
                )
            )
    return stale, confirmed


def assess(
    p: Policy,
    c: Capture | None,
    role: str,
    raw: Path | None,
    cache: dict[bytes, Verdict],
) -> dict[str, Verdict]:
    checks: dict[str, Verdict] = dict.fromkeys(DIMENSIONS, UNKNOWN)
    if c is None:
        return checks
    sha = p.canonical if role == "canonical" else p.candidate
    checks["identity"] = result(
        c.role == role and c.sha == sha and c.mode == p.mode and c.origin == p.origin
    )
    checks["visible_surface"] = (
        FAIL
        if c.surface != "build23_crew"
        else UNKNOWN
        if c.landmarks is None
        else result(c.landmarks == p.landmarks)
    )
    checks["seat_isolation"] = isolation(p, c)
    if c.timed is not None:
        t = c.timed
        checks["timed_no_confirmation"] = result(
            in_scope(t.scope, "seat-a")
            and t.stop == "unconfirmed"
            and t.through - t.requested >= p.min_wait
        )
    if c.reopened is not None:
        r = c.reopened
        checks["persisted_reopen"] = result(
            in_scope(r.scope, "seat-b")
            and r.read_only
            and r.writer != r.reader
            and r.saved == r.reopened
            and r.saved_time < r.reopened_time
        )
    normalized: tuple[Event, ...] = ()
    if raw is not None:
        data = read(raw, 32768)
        checks["raw_replay"] = (
            UNKNOWN
            if c.raw is None
            else FAIL
            if hashlib.sha256(data).hexdigest() != c.raw
            else raw_check(data, cache)
        )
        if checks["raw_replay"] == PASS:
            normalized = events(data)
    checks["stale_ack_attempt"], checks["confirmed_before_loss"] = attempt_checks(
        c, normalized
    )
    # Native/input status is conditional on verified binding to the intended
    # surface and capture kind, not on the success of a synthetic simulator.
    if (
        c.mode == p.mode == "native"
        and checks["identity"] == PASS
        and checks["visible_surface"] == PASS
    ):
        checks["native_observations"] = PASS
        if c.origin == "physical_input" and checks["seat_isolation"] == PASS:
            checks["physical_input"] = PASS
    return checks


def compare(
    p: Policy,
    a: Capture | None,
    b: Capture | None,
    raw_a: Path | None,
    raw_b: Path | None,
) -> tuple[int, object]:
    cache: dict[bytes, Verdict] = {}
    canonical = assess(p, a, "canonical", raw_a, cache)
    candidate = assess(p, b, "candidate", raw_b, cache)
    paired: dict[str, Verdict] = dict.fromkeys(DIMENSIONS, UNKNOWN)
    if a is not None and b is not None:
        paired = {key: combine(canonical[key], candidate[key]) for key in DIMENSIONS}
        if a.id == b.id or a.sha == b.sha or p.canonical == p.candidate:
            paired["identity"] = FAIL
        if paired["identity"] != PASS:
            paired = {
                key: UNKNOWN if key != "identity" and value == PASS else value
                for key, value in paired.items()
            }
        if paired["seat_isolation"] == PASS:
            paired["seat_isolation"] = result(
                tuple(s.shared_update for s in a.switches)
                == tuple(s.shared_update for s in b.switches)
            )
    if p.canonical == p.candidate:
        paired["identity"] = FAIL
    gate = [
        paired[key]
        for key in DIMENSIONS
        if key not in {"native_observations", "physical_input"}
    ]
    if p.mode == "native":
        gate.append(paired["native_observations"])
        if p.origin == "physical_input":
            gate.append(paired["physical_input"])
    summary = combine(*gate)
    failed = FAIL in (*canonical.values(), *candidate.values(), *paired.values())
    if failed:
        summary = FAIL
    return {PASS: 0, FAIL: 1, UNKNOWN: 3}[summary], {
        "schema": "visible-crew-report.v1",
        "mode": p.mode,
        "status": summary,
        "canonical": canonical,
        "candidate": candidate,
        "paired": paired,
    }
