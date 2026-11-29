import json
import os
import subprocess
import sys
import unittest
from pathlib import Path
from typing import cast

from workstreams.experience.runtime_receipt_projection import projection as p

_RUN = "synthetic-run-marker"
_OTHER = "other-run-marker"
_REQUEST = "synthetic-request-marker"
_WRONG = "other-request-marker"
_START = p.RunStarted(_RUN)
_REQUESTED = p.HaltRequested(_RUN, _REQUEST)
_ACK = p.HaltAcknowledged(_RUN, _REQUEST)
_LOST = p.ContactLost(_RUN)
_DEMO = (
    '{"status":"halt_confirmed","known":{"halt_requested":true,'
    '"halt_confirmed":true,"contact_lost":true,"last_reported_in_flight_steps":0},'
    '"unknown":["current_activity","started_step_outcome"]}\n'
)
_USAGE = "Usage: projection.py --demo\n"
_GUARD = """
import os
import runpy
import sys

def guard(event, args):
    if event == 'open' and args[2] & (os.O_WRONLY | os.O_RDWR | os.O_CREAT | os.O_TRUNC | os.O_APPEND):
        raise AssertionError('runtime file write')
    if event in {'os.mkdir', 'os.remove', 'os.rename', 'os.rmdir', 'os.link', 'os.symlink', 'os.chmod', 'os.utime', 'socket.__new__', 'subprocess.Popen'}:
        raise AssertionError('runtime side effect')

sys.addaudithook(guard)
sys.argv = sys.argv[1:]
runpy.run_path(sys.argv[0], run_name='__main__')
"""


def run_cli(*args: str) -> tuple[int, bytes, bytes]:
    env = {**os.environ, "PYTHONIOENCODING": "utf-8"}
    result = subprocess.run(
        [
            sys.executable,
            "-B",
            "-c",
            _GUARD,
            str(Path(__file__).with_name("projection.py")),
            *args,
        ],
        input=b"synthetic-stdin-marker\n",
        capture_output=True,
        env=env,
        timeout=15,
        check=False,
    )
    return result.returncode, result.stdout, result.stderr


class ProjectionTests(unittest.TestCase):
    def test_no_run_and_running(self) -> None:
        self.assertEqual(
            p.project(_RUN, (p.RunStarted(_OTHER), _ACK, _LOST)),
            {"status": "ready", "known": {}, "unknown": []},
        )
        self.assertEqual(
            p.project(_RUN, (_START, _ACK, p.StepCountReported(_OTHER, 9))),
            {"status": "running", "known": {}, "unknown": []},
        )

    def test_requires_prior_request_and_matching_run_and_request(self) -> None:
        expected = {
            "status": "halt_requested",
            "known": {"halt_requested": True, "last_reported_in_flight_steps": 0},
            "unknown": ["halt_confirmation"],
        }
        history = (
            _START,
            _ACK,
            p.HaltRequested(_OTHER, _REQUEST),
            _ACK,
            _REQUESTED,
            p.HaltRequested(_RUN, _WRONG),
            p.HaltAcknowledged(_OTHER, _REQUEST),
            p.HaltAcknowledged(_RUN, _WRONG),
            p.StepCountReported(_RUN, 0),
        )
        self.assertEqual(p.project(_RUN, history), expected)
        self.assertEqual(p.project(_RUN, (*history, _ACK))["status"], "halt_confirmed")

    def test_empty_run_id_cannot_confirm_halt(self) -> None:
        self.assertEqual(
            p.project(
                "",
                (
                    p.RunStarted(""),
                    p.HaltRequested("", _REQUEST),
                    p.HaltAcknowledged("", _REQUEST),
                ),
            ),
            {"status": "ready", "known": {}, "unknown": []},
        )

    def test_empty_request_id_cannot_confirm_or_block_valid_request(self) -> None:
        history = (_START, p.HaltRequested(_RUN, ""), p.HaltAcknowledged(_RUN, ""))
        self.assertEqual(
            p.project(_RUN, history), {"status": "running", "known": {}, "unknown": []}
        )
        self.assertEqual(
            p.project(_RUN, (*history, _REQUESTED, _ACK))["status"], "halt_confirmed"
        )

    def test_null_acknowledgment_without_request_is_not_a_halt(self) -> None:
        self.assertEqual(
            p.project(_RUN, (_START, p.HaltAcknowledged(_RUN, cast(str, None)))),
            {"status": "running", "known": {}, "unknown": []},
        )

    def test_nonstring_ids_are_ignored_without_disclosure(self) -> None:
        for value in (None, 42, True, b"synthetic-malformed-id-marker"):
            with self.subTest(value=value):
                bad = cast(str, value)
                self.assertEqual(
                    p.project(
                        bad,
                        (
                            p.RunStarted(bad),
                            p.HaltRequested(bad, _REQUEST),
                            p.HaltAcknowledged(bad, _REQUEST),
                        ),
                    ),
                    {"status": "ready", "known": {}, "unknown": []},
                )
                self.assertEqual(
                    p.project(
                        _RUN,
                        (
                            _START,
                            p.HaltRequested(_RUN, bad),
                            p.HaltAcknowledged(_RUN, bad),
                        ),
                    ),
                    {"status": "running", "known": {}, "unknown": []},
                )

    def test_halt_remains_confirmed_after_loss_without_claiming_step_outcome(
        self,
    ) -> None:
        history = (_START, p.StepCountReported(_RUN, 3), _REQUESTED, _ACK, _LOST)
        expected = {
            "status": "halt_confirmed",
            "known": {
                "halt_requested": True,
                "halt_confirmed": True,
                "contact_lost": True,
                "last_reported_in_flight_steps": 3,
            },
            "unknown": ["current_activity", "started_step_outcome"],
        }
        self.assertEqual(p.project(_RUN, history), expected)
        self.assertEqual(p.project(_RUN, (*history, p.RunCompleted(_RUN))), expected)

    def test_lost_contact_preserves_last_report_including_zero_but_not_absence(
        self,
    ) -> None:
        for counts in ((), (2,), (2, 0)):
            with self.subTest(counts=counts):
                reports = tuple(p.StepCountReported(_RUN, c) for c in counts)
                history: tuple[p.Event, ...] = (
                    _START,
                    _REQUESTED,
                    *reports,
                    _LOST,
                    _ACK,
                    p.StepCountReported(_RUN, 7),
                )
                known: dict[str, bool | int] = {
                    "halt_requested": True,
                    "contact_lost": True,
                }
                if counts:
                    known["last_reported_in_flight_steps"] = counts[-1]
                self.assertEqual(
                    p.project(_RUN, history),
                    {
                        "status": "contact_lost",
                        "known": known,
                        "unknown": ["halt_confirmation", "current_activity"],
                    },
                )

    def test_terminal_completion_is_not_a_halt(self) -> None:
        for terminal_tail in ((), (_LOST,)):
            with self.subTest(terminal_tail=terminal_tail):
                known = {"run_completed": True}
                if terminal_tail:
                    known["contact_lost"] = True
                self.assertEqual(
                    p.project(_RUN, (_START, p.RunCompleted(_RUN), *terminal_tail)),
                    {
                        "status": "completed",
                        "known": known,
                        "unknown": ["current_activity"] if terminal_tail else [],
                    },
                )
        self.assertEqual(
            p.project(_RUN, (_START, _REQUESTED, p.RunCompleted(_OTHER)))["status"],
            "halt_requested",
        )

    def test_redaction_and_repeat_reads(self) -> None:
        history: list[p.Event] = [
            _START,
            p.StepCountReported(_RUN, 2),
            _REQUESTED,
            _ACK,
        ]
        original = list(history)
        first = p.project(_RUN, history)
        self.assertEqual(first, p.project(_RUN, history))
        self.assertEqual(history, original)
        other_history = (
            p.RunStarted(_OTHER),
            p.StepCountReported(_OTHER, 2),
            p.HaltRequested(_OTHER, _WRONG),
            p.HaltAcknowledged(_OTHER, _WRONG),
        )
        self.assertEqual(first, p.project(_OTHER, other_history))
        encoded = json.dumps(first)
        for marker in (_RUN, _REQUEST, _OTHER, _WRONG):
            self.assertNotIn(marker, encoded)

    def test_counts_are_exact_nonnegative_integers(self) -> None:
        for bad in (-1, True, 1.0, None, "synthetic-rejected-marker"):
            with self.subTest(bad=bad):
                with self.assertRaisesRegex(ValueError, "^invalid step count$"):
                    p.StepCountReported(_RUN, cast(int, bad))

    def test_demo_and_refusals_do_not_write(self) -> None:
        self.assertEqual(run_cli("--demo"), (0, _DEMO.encode(), b""))
        for args in (
            (),
            ("synthetic-argument-marker",),
            ("--demo", "synthetic-argument-marker"),
        ):
            with self.subTest(args=args):
                self.assertEqual(run_cli(*args), (2, _USAGE.encode(), b""))
