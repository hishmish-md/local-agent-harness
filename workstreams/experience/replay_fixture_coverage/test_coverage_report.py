import json
import subprocess
import sys
import unittest
from unittest.mock import patch

from workstreams.experience.receipt_replay_demo import cli as replay_cli

_MODULE = "workstreams.experience.replay_fixture_coverage"
_USAGE = b"Usage: python -B -m workstreams.experience.replay_fixture_coverage --demo\n"
_EXPECTED = [
    {
        "demo": "contact-loss",
        "matching_stop": "not_covered",
        "stale_acknowledgment": "not_covered",
        "contact_loss": "covered",
        "missing_count": "covered",
        "explicit_zero": "covered",
    },
    {
        "demo": "normal",
        "matching_stop": "covered",
        "stale_acknowledgment": "not_covered",
        "contact_loss": "not_covered",
        "missing_count": "covered",
        "explicit_zero": "not_covered",
    },
    {
        "demo": "stale-ack",
        "matching_stop": "not_covered",
        "stale_acknowledgment": "unknown",
        "contact_loss": "not_covered",
        "missing_count": "covered",
        "explicit_zero": "not_covered",
    },
]
_REPORT = (json.dumps({"scenarios": _EXPECTED}, separators=(",", ":")) + "\n").encode()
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
    response = subprocess.run(
        [*cmd, _MODULE, *args],
        input=b"synthetic-stdin-marker\n",
        capture_output=True,
        check=False,
        timeout=15,
    )
    return response.returncode, response.stdout, response.stderr


class CoverageReportTests(unittest.TestCase):
    def test_demo_is_exact_and_repeatable(self) -> None:
        self.assertEqual(run_cli("--demo"), (0, _REPORT, b""))
        self.assertEqual(run_cli("--demo"), (0, _REPORT, b""))

    def test_report_uses_frames_not_scenario_names(self) -> None:
        from workstreams.experience.replay_fixture_coverage import report

        actual = replay_cli.replay
        renamed = {"normal": "stale-ack", "stale-ack": "normal"}

        def swapped(name: str) -> tuple[replay_cli.Frame, ...]:
            return actual(renamed.get(name, name))

        with patch.object(replay_cli, "replay", side_effect=swapped):
            rows = report.build_report()
        self.assertEqual(rows[0], _EXPECTED[0])
        self.assertEqual(rows[1], {**_EXPECTED[2], "demo": "normal"})
        self.assertEqual(rows[2], {**_EXPECTED[1], "demo": "stale-ack"})

    def test_explicit_zero_only_does_not_count_as_missing(self) -> None:
        from workstreams.experience.replay_fixture_coverage import report

        coverage = report.observe(replay_cli.replay("contact-loss")[2:3])
        self.assertEqual(coverage["explicit_zero"], "covered")
        self.assertEqual(coverage["missing_count"], "not_covered")
        self.assertEqual(set(report.observe(()).values()), {"unknown"})

    def test_invalid_options_refuse_without_echo_or_partial_report(self) -> None:
        for args in (
            (),
            ("--input", "synthetic-path-marker"),
            ("--demo", "normal"),
            ("\x1b[31msynthetic-marker",),
        ):
            with self.subTest(args=args):
                self.assertEqual(run_cli(*args), (2, _USAGE, b""))

    def test_demo_and_refusal_paths_do_not_write_or_open_sockets(self) -> None:
        self.assertEqual(run_cli("--demo", guarded=True), (0, _REPORT, b""))
        self.assertEqual(
            run_cli("--demo", "synthetic-marker", guarded=True), (2, _USAGE, b"")
        )
