"""Differential replay over evidence the public Python projector actually exposes."""

from collections.abc import Callable, Iterable, Sequence
import json
from pathlib import Path

from workstreams.experience.receipt_replay_demo.cli import replay as demo
from workstreams.experience.runtime_receipt_projection import projection as p

SEAT = "diff-seat"
PUBLIC = (
    Path(__file__).resolve().parents[1] / "runtime_receipt_projection/golden_cases.json"
)
Run = Callable[[Path, Sequence[str], Path, bytes], bytes]


class Mismatch(Exception):
    """Differential failure at a public fixture or comparison."""


def wire(event: p.Event) -> tuple[str, ...]:
    match event:
        case p.RunStarted():
            return ("run_started",)
        case p.StepCountReported(in_flight=count):
            return ("step_count_reported", str(count), "-")
        case p.HaltRequested(request_id=request):
            return ("halt_requested", request, "-")
        case p.HaltAcknowledged(request_id=request):
            return ("halt_acknowledged", request, "-")
        case p.ContactLost():
            return ("contact_lost",)
        case p.RunCompleted():
            return ("run_completed",)
    raise AssertionError("public event inventory changed")


def encode(events: Sequence[p.Event]) -> bytes:
    rows = (
        "\t".join((str(i), SEAT, event.run_id, *wire(event)))
        for i, event in enumerate(events, 1)
    )
    return "\n".join(("receipt-replay.v1", *rows, "end.receipt-replay.v1", "")).encode(
        "ascii"
    )


def row(number: int, receipt: p.Receipt) -> bytes:
    known, unknown = receipt["known"], receipt["unknown"]
    stop = "not_requested"
    if known.get("halt_requested") is True:
        stop = "confirmed" if known.get("halt_confirmed") is True else "unconfirmed"
    encoded = (
        "frame",
        str(number),
        receipt["status"],
        stop,
        "true" if known.get("contact_lost") is True else "false",
        "true" if "current_activity" in unknown else "false",
        "true" if "started_step_outcome" in unknown else "false",
        "-",
        str(known.get("last_reported_in_flight_steps", "-")),
        "-",
    )
    return "\t".join(encoded).encode("ascii")


def decode(raw: object) -> p.Event:
    match raw:
        case {"kind": "run_started", "run_id": str() as run_id, **extra} if not extra:
            return p.RunStarted(run_id)
        case {"kind": "contact_lost", "run_id": str() as run_id, **extra} if not extra:
            return p.ContactLost(run_id)
        case {
            "kind": "step_count_reported",
            "run_id": str() as run_id,
            "in_flight": int() as count,
            **extra,
        } if not extra:
            return p.StepCountReported(run_id, count)
        case {
            "kind": "halt_requested",
            "run_id": str() as run_id,
            "request_id": str() as request,
            **extra,
        } if not extra:
            return p.HaltRequested(run_id, request)
        case {
            "kind": "halt_acknowledged",
            "run_id": str() as run_id,
            "request_id": str() as request,
            **extra,
        } if not extra:
            return p.HaltAcknowledged(run_id, request)
    raise Mismatch("unsupported public event shape")


def compare_case(
    run: Run,
    binary: Path,
    cwd: Path,
    case: str,
    run_id: str,
    events: Sequence[p.Event],
    expected: Iterable[bytes],
) -> int:
    output = run(binary, ("--stdin", SEAT, run_id), cwd, encode(events))
    actual = [line for line in output.splitlines() if line.startswith(b"frame\t")]
    if actual != list(expected):
        raise Mismatch(f"public replay differs: {case}")
    return len(actual)


def prefixes(run_id: str, events: Sequence[p.Event]) -> Iterable[bytes]:
    for i, event in enumerate(events, 1):
        if event.run_id == run_id:
            yield row(i, p.project(run_id, events[:i]))
        elif p.project(run_id, events[:i]) != p.project(run_id, events[: i - 1]):
            raise Mismatch("public projection changed on an unrelated event")


def differential(run: Run, binary: Path, cwd: Path) -> tuple[int, int]:
    raw: object = json.loads(PUBLIC.read_bytes())
    match raw:
        case {
            "schema": "runtime_receipt_projection_fixtures.v1",
            "cases": list() as cases,
            **extra,
        } if not extra and len(cases) == 5:
            pass
        case _:
            raise Mismatch("public projection catalog shape changed")
    total = 0
    for case in cases:
        match case:
            case {
                "id": str() as name,
                "run_id": str() as run_id,
                "events": list() as events,
                "expected": dict() as expected,
                **extra,
            } if not extra:
                history = tuple(decode(event) for event in events)
                if p.project(run_id, history) != expected:
                    raise Mismatch("public catalog no longer matches its projector")
                total += compare_case(
                    run, binary, cwd, name, run_id, history, prefixes(run_id, history)
                )
            case _:
                raise Mismatch("invalid public projection case")

    run_id, request = "run-a", "stop"
    front = (p.RunStarted(run_id), p.HaltRequested(run_id, request))
    demos = {
        "normal": (*front, p.HaltAcknowledged(run_id, request)),
        "stale-ack": (*front, p.HaltAcknowledged(run_id, "older")),
        "contact-loss": (*front, p.StepCountReported(run_id, 0), p.ContactLost(run_id)),
    }
    for name, scenario in demos.items():
        expected_frames = demo(name)
        if len(expected_frames) != len(scenario):
            raise Mismatch("public demo prefix count changed")
        total += compare_case(
            run,
            binary,
            cwd,
            name,
            run_id,
            scenario,
            (row(frame["step"], frame["receipt"]) for frame in expected_frames),
        )

    extra_scenarios = {
        "complete-with-pending-stop": (
            *front,
            p.RunCompleted(run_id),
            p.HaltAcknowledged(run_id, request),
            p.ContactLost(run_id),
        ),
        "earlier-and-duplicate-ack": (
            front[0],
            p.HaltAcknowledged(run_id, request),
            front[1],
            p.ContactLost("other"),
            p.HaltAcknowledged(run_id, request),
            p.HaltAcknowledged(run_id, request),
        ),
    }
    for name, extra_history in extra_scenarios.items():
        total += compare_case(
            run,
            binary,
            cwd,
            name,
            run_id,
            extra_history,
            prefixes(run_id, extra_history),
        )
    return len(cases) + len(demos) + len(extra_scenarios), total
