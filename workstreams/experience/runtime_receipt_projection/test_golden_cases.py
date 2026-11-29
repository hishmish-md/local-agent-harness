"""Replay the bundled golden catalog; this decoder is not a runtime API."""

import json
import unittest
from dataclasses import dataclass
from pathlib import Path

from workstreams.experience.runtime_receipt_projection import projection as p

_RUN = "run-a"
_REQUEST_ID = "halt-a"
_START = p.RunStarted(_RUN)
_REQUEST = p.HaltRequested(_RUN, _REQUEST_ID)
_LOSS = p.ContactLost(_RUN)
_HISTORIES: dict[str, tuple[p.Event, ...]] = {
    "confirmed-halt-then-contact-loss": (
        _START,
        p.StepCountReported(_RUN, 2),
        _REQUEST,
        p.HaltAcknowledged(_RUN, _REQUEST_ID),
        _LOSS,
    ),
    "lost-contact-count-absent": (_START, _REQUEST, _LOSS),
    "lost-contact-reported-zero": (
        _START,
        _REQUEST,
        p.StepCountReported(_RUN, 0),
        _LOSS,
    ),
    "wrong-request-acknowledgment": (
        _START,
        _REQUEST,
        p.HaltAcknowledged(_RUN, "halt-b"),
    ),
    "wrong-run-acknowledgment": (
        _START,
        _REQUEST,
        p.HaltAcknowledged("run-b", _REQUEST_ID),
    ),
}


@dataclass(frozen=True)
class Case:
    case_id: str
    run_id: str
    events: tuple[p.Event, ...]
    expected: object


def _event(raw: object) -> p.Event:
    match raw:
        case {"kind": "run_started", "run_id": str() as run, **extra} if not extra:
            return p.RunStarted(run)
        case {"kind": "contact_lost", "run_id": str() as run, **extra} if not extra:
            return p.ContactLost(run)
        case {
            "kind": "step_count_reported",
            "run_id": str() as run,
            "in_flight": int() as count,
            **extra,
        } if not extra:
            return p.StepCountReported(run, count)
        case {
            "kind": "halt_requested",
            "run_id": str() as run,
            "request_id": str() as request,
            **extra,
        } if not extra:
            return p.HaltRequested(run, request)
        case {
            "kind": "halt_acknowledged",
            "run_id": str() as run,
            "request_id": str() as request,
            **extra,
        } if not extra:
            return p.HaltAcknowledged(run, request)
        case _:
            raise ValueError("invalid bundled event")


def _case(raw: object) -> Case:
    match raw:
        case {
            "id": str() as case_id,
            "run_id": str() as run,
            "events": list() as events,
            "expected": dict() as expected,
            **extra,
        } if not extra:
            return Case(
                case_id, run, tuple(_event(event) for event in events), expected
            )
        case _:
            raise ValueError("invalid bundled case")


def _load_cases() -> list[Case]:
    manifest = Path(__file__).with_name("golden_cases.json")
    raw: object = json.loads(manifest.read_text(encoding="utf-8"))
    match raw:
        case {
            "schema": "runtime_receipt_projection_fixtures.v1",
            "cases": list() as cases,
            **extra,
        } if not extra:
            return [_case(case) for case in cases]
        case _:
            raise ValueError("invalid bundled catalog")


class GoldenCasesTests(unittest.TestCase):
    def test_catalog_ids_bind_to_intended_histories(self) -> None:
        cases = _load_cases()
        self.assertEqual([case.case_id for case in cases], sorted(_HISTORIES))
        for case in cases:
            with self.subTest(case=case.case_id):
                self.assertEqual(case.run_id, _RUN)
                self.assertEqual(case.events, _HISTORIES[case.case_id])

    def test_catalog_replay_matches_expected_receipts(self) -> None:
        for case in _load_cases():
            with self.subTest(case=case.case_id):
                actual = p.project(case.run_id, case.events)
                self.assertEqual(
                    json.dumps(actual, sort_keys=True),
                    json.dumps(case.expected, sort_keys=True),
                )
