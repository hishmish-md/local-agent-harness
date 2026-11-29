import io
import json
import subprocess
import sys
import unittest
from types import SimpleNamespace
from typing import cast
from unittest.mock import patch

from workstreams.experience.receipt_replay_demo import cli as replay_cli
from workstreams.experience.run_receipt_transcript import __main__ as cli
from workstreams.experience.runtime_receipt_projection.projection import Receipt

_MODULE = "workstreams.experience.run_receipt_transcript"
_REFUSAL = b"Transcript unavailable.\n"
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
module = sys.argv.pop(1)
runpy.run_module(module, run_name='__main__', alter_sys=True)
"""


def _command(*args: str, guarded: bool = False) -> tuple[int, bytes, bytes]:
    cmd = (
        [sys.executable, "-B", "-c", _GUARD]
        if guarded
        else [sys.executable, "-B", "-m"]
    )
    completed = subprocess.run(
        [*cmd, _MODULE, *args],
        input=b"synthetic-stdin-marker\n",
        capture_output=True,
        timeout=15,
        check=False,
    )
    return completed.returncode, completed.stdout, completed.stderr


def _step(
    step: int, status: str, fact: str, unknown: list[str], **counts: int
) -> dict[str, object]:
    return {
        "step": step,
        "status": status,
        "facts": [fact],
        "unknown": unknown,
        "counts": counts,
    }


_PREFIX = [
    _step(1, "running", "run_started", []),
    _step(2, "halt_requested", "stop_requested", ["halt_confirmation"]),
]
_EXPECTED = {
    "normal": [
        *_PREFIX,
        _step(3, "halt_confirmed", "stop_confirmed", ["started_step_outcome"]),
    ],
    "stale-ack": [
        *_PREFIX,
        _step(3, "halt_requested", "stop_unconfirmed_after_ack", ["halt_confirmation"]),
    ],
    "contact-loss": [
        *_PREFIX,
        _step(
            3,
            "halt_requested",
            "in_flight_count_reported",
            ["halt_confirmation"],
            last_reported_in_flight_steps=0,
        ),
        _step(
            4,
            "contact_lost",
            "contact_lost",
            ["halt_confirmation", "current_activity"],
            last_reported_in_flight_steps=0,
        ),
    ],
}


def _encoded(scenario: str) -> bytes:
    envelope = {
        "schema_version": 1,
        "scenario": scenario,
        "simulated": True,
        "executed": False,
        "steps": _EXPECTED[scenario],
    }
    return (json.dumps(envelope, separators=(",", ":")) + "\n").encode()


def _in_process_demo(name: str) -> tuple[int, bytes]:
    out = io.BytesIO()
    with (
        patch.object(sys, "argv", [_MODULE, "--demo", name]),
        patch.object(sys, "stdout", SimpleNamespace(buffer=out)),
    ):
        code = cli.main()
    return code, out.getvalue()


class TranscriptTests(unittest.TestCase):
    def test_fixed_demos_match_v1_envelope_exactly(self) -> None:
        for name in _EXPECTED:
            with self.subTest(name=name):
                self.assertEqual(_command("--demo", name), (0, _encoded(name), b""))
        self.assertEqual(_command("--demo", "normal"), (0, _encoded("normal"), b""))

    def test_observed_frames_not_alias_determine_stop_fact(self) -> None:
        stale = replay_cli.replay("stale-ack")
        with patch.object(replay_cli, "replay", return_value=stale) as reader:
            code, raw = _in_process_demo("normal")
        self.assertEqual(code, 0)
        reader.assert_called_once_with("normal")
        self.assertEqual(json.loads(raw)["steps"], _EXPECTED["stale-ack"])

    def _assert_confirmation_refused(self, receipt: Receipt) -> None:
        frames = replay_cli.replay("normal")
        frame: replay_cli.Frame = {**frames[-1], "receipt": receipt}
        error = io.StringIO()
        with (
            patch.object(replay_cli, "replay", return_value=(*frames[:-1], frame)),
            patch.object(sys, "stderr", error),
        ):
            self.assertEqual(_in_process_demo("normal"), (2, _REFUSAL))
        self.assertEqual(error.getvalue(), "")

    def test_confirmed_status_with_explicit_false_is_refused(self) -> None:
        receipt = replay_cli.replay("normal")[-1]["receipt"]
        self._assert_confirmation_refused(
            {**receipt, "known": {**receipt["known"], "halt_confirmed": False}}
        )

    def test_confirmed_status_with_explicit_unknown_is_refused(self) -> None:
        receipt = replay_cli.replay("normal")[-1]["receipt"]
        self._assert_confirmation_refused(
            {**receipt, "unknown": ["halt_confirmation", *receipt["unknown"]]}
        )

    def test_requested_status_refuses_explicit_false_without_partial_transcript(
        self,
    ) -> None:
        start, requested, _ = replay_cli.replay("normal")
        self.assertEqual(requested["receipt"]["known"].get("halt_requested"), True)
        contradicted: replay_cli.Frame = {
            **requested,
            "receipt": {**requested["receipt"], "known": {"halt_requested": False}},
        }
        error = io.StringIO()
        with (
            patch.object(replay_cli, "replay", return_value=(start, contradicted)),
            patch.object(sys, "stderr", error),
        ):
            self.assertEqual(_in_process_demo("normal"), (2, _REFUSAL))
        self.assertEqual(error.getvalue(), "")

    def test_completed_status_refuses_explicit_false_without_partial_transcript(
        self,
    ) -> None:
        start = replay_cli.replay("normal")[0]
        completed: replay_cli.Frame = {
            "step": 2,
            "event": "run_completed",
            "receipt": {
                "status": "completed",
                "known": {"run_completed": False},
                "unknown": [],
            },
        }
        error = io.StringIO()
        with (
            patch.object(replay_cli, "replay", return_value=(start, completed)),
            patch.object(sys, "stderr", error),
        ):
            self.assertEqual(_in_process_demo("normal"), (2, _REFUSAL))
        self.assertEqual(error.getvalue(), "")

    def test_confirmation_observed_with_loss_does_not_establish_stop(self) -> None:
        start, requested, confirmed = replay_cli.replay("normal")
        combined: replay_cli.Frame = {
            **confirmed,
            "receipt": {
                **confirmed["receipt"],
                "known": {**confirmed["receipt"]["known"], "contact_lost": True},
                "unknown": ["current_activity", "started_step_outcome"],
            },
        }
        for event in ("halt_acknowledged", "contact_lost"):
            with (
                self.subTest(event=event),
                patch.object(
                    replay_cli,
                    "replay",
                    return_value=(start, requested, {**combined, "event": event}),
                ),
            ):
                code, raw = _in_process_demo("normal")
            self.assertEqual(code, 0)
            self.assertEqual(
                json.loads(raw)["steps"][-1],
                _step(
                    3,
                    "contact_lost",
                    "contact_lost",
                    ["halt_confirmation", "current_activity", "started_step_outcome"],
                ),
            )
            self.assertNotIn(b"stop_confirmed", raw)

    def test_later_contact_loss_preserves_earlier_confirmation(self) -> None:
        frames = replay_cli.replay("normal")
        confirmed = frames[-1]["receipt"]
        lost: replay_cli.Frame = {
            "step": 4,
            "event": "contact_lost",
            "receipt": {
                **confirmed,
                "known": {**confirmed["known"], "contact_lost": True},
                "unknown": ["current_activity", "started_step_outcome"],
            },
        }
        with patch.object(replay_cli, "replay", return_value=(*frames, lost)):
            code, raw = _in_process_demo("normal")
        self.assertEqual(code, 0)
        self.assertEqual(
            json.loads(raw)["steps"],
            [
                *_EXPECTED["normal"],
                _step(
                    4,
                    "halt_confirmed",
                    "contact_lost",
                    ["current_activity", "started_step_outcome"],
                ),
            ],
        )

    def test_count_kinds_are_separate_and_zero_is_retained(self) -> None:
        frames = replay_cli.replay("contact-loss")
        with_completed: replay_cli.Frame = {
            **frames[2],
            "receipt": cast(
                Receipt,
                {
                    **frames[2]["receipt"],
                    "known": {
                        "halt_requested": True,
                        "last_reported_completed_steps": 7,
                        "last_reported_in_flight_steps": 0,
                        "raw": "synthetic-payload-marker",
                    },
                },
            ),
        }
        with patch.object(
            replay_cli, "replay", return_value=(*frames[:2], with_completed, frames[3])
        ):
            code, raw = _in_process_demo("contact-loss")
        self.assertEqual(code, 0)
        steps = json.loads(raw)["steps"]
        self.assertEqual(steps[0]["counts"], {})
        self.assertEqual(
            steps[2]["counts"],
            {"last_reported_completed_steps": 7, "last_reported_in_flight_steps": 0},
        )
        self.assertEqual(steps[3]["counts"], {"last_reported_in_flight_steps": 0})
        self.assertNotIn(b"synthetic-payload-marker", raw)

    def test_unavailable_or_incompatible_replay_has_no_partial_output(self) -> None:
        frames = replay_cli.replay("normal")
        for bad_count in (False, 0.0, None, "synthetic-count-marker", -1):
            bad: replay_cli.Frame = {
                **frames[-1],
                "receipt": cast(
                    Receipt,
                    {
                        **frames[-1]["receipt"],
                        "known": {"last_reported_completed_steps": bad_count},
                    },
                ),
            }
            with (
                self.subTest(bad_count=bad_count),
                patch.object(replay_cli, "replay", return_value=(*frames[:-1], bad)),
            ):
                self.assertEqual(_in_process_demo("normal"), (2, _REFUSAL))
        with patch.object(replay_cli, "replay", return_value=()):
            self.assertEqual(_in_process_demo("normal"), (2, _REFUSAL))
        with patch.object(replay_cli, "replay", None):
            self.assertEqual(_in_process_demo("normal"), (2, _REFUSAL))

    def test_unknown_or_extra_arguments_never_echo(self) -> None:
        for args in (
            (),
            ("--demo",),
            ("--demo", "synthetic-argument-marker"),
            ("--demo", "normal", "synthetic-extra-marker"),
            ("--input", "synthetic-path-marker"),
        ):
            with self.subTest(args=args):
                self.assertEqual(_command(*args), (2, _REFUSAL, b""))

    def test_completed_status_does_not_invent_a_completed_count(self) -> None:
        starting = replay_cli.replay("normal")[0]
        completed: replay_cli.Frame = {
            "step": 2,
            "event": "run_completed",
            "receipt": {
                "status": "completed",
                "known": {"run_completed": True},
                "unknown": [],
            },
        }
        with patch.object(replay_cli, "replay", return_value=(starting, completed)):
            code, raw = _in_process_demo("normal")
        self.assertEqual(code, 0)
        self.assertEqual(
            json.loads(raw)["steps"][1], _step(2, "completed", "run_completed", [])
        )

    def test_cli_paths_do_not_write_or_open_sockets(self) -> None:
        for name in _EXPECTED:
            with self.subTest(name=name):
                self.assertEqual(
                    _command("--demo", name, guarded=True), (0, _encoded(name), b"")
                )
        self.assertEqual(
            _command("--demo", "synthetic-refusal-marker", guarded=True),
            (2, _REFUSAL, b""),
        )
