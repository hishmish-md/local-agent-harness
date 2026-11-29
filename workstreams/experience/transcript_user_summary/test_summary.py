import subprocess
import sys
import unittest

from workstreams.experience.run_receipt_transcript.transcript import build_transcript
from workstreams.experience.transcript_user_summary.summary import render_summary

_MODULE = "workstreams.experience.transcript_user_summary"
_REFUSAL = b"Tester receipt unavailable.\n"
_LOSS = (
    "Simulated receipt (no live execution).\n"
    "Contact lost. Current activity is unknown.\n"
    "Stop not confirmed.\n"
    "Last reported: 0 in flight\n"
    "No completed-step count reported.\n"
)
_NORMAL = (
    "Simulated receipt (no live execution).\n"
    "Stop confirmed.\n"
    "The outcome of the step that already started is unknown.\n"
    "No in-flight count reported.\n"
    "No completed-step count reported.\n"
)
_GUARD = """
import os, runpy, sys

def guard(event, args):
    if event == 'open' and args[2] & (os.O_WRONLY | os.O_RDWR | os.O_CREAT | os.O_TRUNC | os.O_APPEND):
        raise AssertionError('runtime write')
    if event in {'os.mkdir', 'os.remove', 'os.rename', 'os.rmdir', 'os.link', 'os.symlink', 'os.chmod', 'os.utime', 'socket.__new__', 'subprocess.Popen'}:
        raise AssertionError('runtime side effect')

sys.addaudithook(guard)
module = sys.argv.pop(1)
runpy.run_module(module, run_name='__main__', alter_sys=True)
"""


def _run(*args: str, guarded: bool = False) -> tuple[int, bytes, bytes]:
    cmd = (
        [sys.executable, "-B", "-c", _GUARD]
        if guarded
        else [sys.executable, "-B", "-m"]
    )
    result = subprocess.run(
        [*cmd, _MODULE, *args],
        input=b"synthetic-stdin-marker\n",
        check=False,
        capture_output=True,
        timeout=20,
    )
    return result.returncode, result.stdout, result.stderr


class SummaryTests(unittest.TestCase):
    def test_exact_readable_demos(self) -> None:
        self.assertEqual(_run("--demo", "valid"), (0, _LOSS.encode(), b""))
        self.assertEqual(_run("--demo", "invalid"), (2, _REFUSAL, b""))
        self.assertEqual(render_summary(build_transcript("normal")), _NORMAL)

    def test_completed_and_in_flight_stay_separate(self) -> None:
        source = build_transcript("contact-loss")
        steps = source["steps"]
        adjusted = {
            **steps[-1],
            "counts": {
                "last_reported_completed_steps": 0,
                "last_reported_in_flight_steps": 4,
            },
        }
        self.assertEqual(
            render_summary({**source, "steps": [*steps[:-1], adjusted]}),
            _LOSS.replace("0 in flight", "4 in flight").replace(
                "No completed-step count reported.", "Last reported completed steps: 0"
            ),
        )
        absent = {**steps[-1], "counts": {}}
        self.assertEqual(
            render_summary({**source, "steps": [*steps[:-1], absent]}),
            _LOSS.replace("Last reported: 0 in flight", "No in-flight count reported."),
        )

    def test_shape_and_inconsistent_evidence_refuse_without_partial_output(
        self,
    ) -> None:
        source = build_transcript("normal")
        steps = source["steps"]
        self.assertIsNone(
            render_summary(
                {
                    **source,
                    "steps": [
                        *steps[:-1],
                        {**steps[-1], "unknown": ["halt_confirmation"]},
                    ],
                }
            )
        )
        self.assertIsNone(
            render_summary({**source, "scenario": "synthetic-private-id-marker"})
        )
        self.assertEqual(
            _run("--demo", "synthetic-private-id-marker"), (2, _REFUSAL, b"")
        )
        self.assertEqual(_run("--demo", "valid", "extra"), (2, _REFUSAL, b""))

    def test_guarded_paths_match_real_demo_outputs(self) -> None:
        self.assertEqual(
            _run("--demo", "valid", guarded=True), (0, _LOSS.encode(), b"")
        )
        self.assertEqual(_run("--demo", "invalid", guarded=True), (2, _REFUSAL, b""))
