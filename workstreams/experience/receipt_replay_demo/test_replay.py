import json
import subprocess
import sys
import unittest
from collections.abc import Mapping
from unittest.mock import patch

from workstreams.experience.receipt_replay_demo import cli
from workstreams.experience.runtime_receipt_projection import projection as p

_MODULE = "workstreams.experience.receipt_replay_demo.cli"
_USAGE = b"Usage: python -B -m workstreams.experience.receipt_replay_demo.cli --demo {normal,stale-ack,contact-loss}\n"
_RUNNING = {"status": "running", "known": {}, "unknown": []}
_PENDING = {
    "status": "halt_requested",
    "known": {"halt_requested": True},
    "unknown": ["halt_confirmation"],
}
_CONFIRMED = {
    "status": "halt_confirmed",
    "known": {"halt_requested": True, "halt_confirmed": True},
    "unknown": ["started_step_outcome"],
}
_REPORTED_ZERO = {
    "status": "halt_requested",
    "known": {"halt_requested": True, "last_reported_in_flight_steps": 0},
    "unknown": ["halt_confirmation"],
}
_LOST = {
    "status": "contact_lost",
    "known": {
        "halt_requested": True,
        "contact_lost": True,
        "last_reported_in_flight_steps": 0,
    },
    "unknown": ["halt_confirmation", "current_activity"],
}


def lines(*frames: tuple[str, Mapping[str, object]]) -> bytes:
    return "".join(
        json.dumps(
            {"step": n, "event": kind, "receipt": receipt}, separators=(",", ":")
        )
        + "\n"
        for n, (kind, receipt) in enumerate(frames, 1)
    ).encode()


_PREFIX = (("run_started", _RUNNING), ("halt_requested", _PENDING))
_NORMAL = lines(*_PREFIX, ("halt_acknowledged", _CONFIRMED))
_STALE = lines(*_PREFIX, ("halt_acknowledged", _PENDING))
_CONTACT_LOSS = lines(
    *_PREFIX, ("step_count_reported", _REPORTED_ZERO), ("contact_lost", _LOST)
)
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


def run_cli(*args: str, guarded: bool = False) -> tuple[int, bytes, bytes]:
    cmd = (
        [sys.executable, "-B", "-c", _GUARD]
        if guarded
        else [sys.executable, "-B", "-m"]
    )
    result = subprocess.run(
        [*cmd, _MODULE, *args],
        capture_output=True,
        input=b"synthetic-stdin-marker\n",
        timeout=15,
        check=False,
    )
    return result.returncode, result.stdout, result.stderr


class ReplayTests(unittest.TestCase):
    def test_replay_frames_are_ordered_exact_and_repeatable(self) -> None:
        for name, expected in (
            ("normal", _NORMAL),
            ("stale-ack", _STALE),
            ("contact-loss", _CONTACT_LOSS),
        ):
            with self.subTest(name=name):
                self.assertEqual(run_cli("--demo", name), (0, expected, b""))
        self.assertEqual(run_cli("--demo", "normal"), (0, _NORMAL, b""))

    def test_projects_each_prefix_using_the_shared_projector(self) -> None:
        with patch.object(p, "project", wraps=p.project) as project:
            frames = cli.replay("normal")
        calls = [call.args for call in project.call_args_list]
        self.assertEqual(len(calls), len(frames))
        self.assertEqual(len(calls), 3)
        target, history = calls[-1]
        self.assertEqual(
            [kind for kind in map(type, history)],
            [p.RunStarted, p.HaltRequested, p.HaltAcknowledged],
        )
        self.assertEqual(calls, [(target, history[:end]) for end in range(1, 4)])

    def test_invalid_selection_is_fixed_and_does_not_echo_or_emit_frames(self) -> None:
        for args in (
            (),
            ("--demo",),
            ("normal",),
            ("--demo", "\x1b[31msynthetic-argument-marker"),
            ("--demo", "normal", "synthetic-extra-marker"),
            ("--demo", "golden_cases.json"),
        ):
            with self.subTest(args=args):
                self.assertEqual(run_cli(*args), (2, _USAGE, b""))

    def test_demo_and_refusal_paths_do_not_write_or_open_sockets(self) -> None:
        for name, expected in (
            ("normal", _NORMAL),
            ("stale-ack", _STALE),
            ("contact-loss", _CONTACT_LOSS),
        ):
            with self.subTest(name=name):
                self.assertEqual(
                    run_cli("--demo", name, guarded=True), (0, expected, b"")
                )
        self.assertEqual(
            run_cli("--demo", "synthetic-refusal-marker", guarded=True),
            (2, _USAGE, b""),
        )
