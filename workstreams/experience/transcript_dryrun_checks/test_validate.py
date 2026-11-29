import copy
import subprocess
import sys
import unittest

from workstreams.experience.run_receipt_transcript.transcript import build_transcript

_MODULE = "workstreams.experience.transcript_dryrun_checks"
_VALID = b"Transcript schema valid.\n"
_REFUSAL = b"Transcript validation refused.\n"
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


def _run(*args: str, guarded: bool = False) -> tuple[int, bytes, bytes]:
    cmd = (
        [sys.executable, "-B", "-c", _GUARD]
        if guarded
        else [sys.executable, "-B", "-m"]
    )
    child = subprocess.run(
        [*cmd, _MODULE, *args],
        input=b"synthetic-stdin-marker\n",
        capture_output=True,
        check=False,
        timeout=15,
    )
    return child.returncode, child.stdout, child.stderr


class TranscriptValidationTests(unittest.TestCase):
    def test_valid_and_invalid_demos(self) -> None:
        self.assertEqual(_run("--demo", "valid"), (0, _VALID, b""))
        self.assertEqual(_run("--demo", "invalid"), (2, _REFUSAL, b""))

    def test_upstream_envelopes_are_valid_without_mutating_them(self) -> None:
        from workstreams.experience.transcript_dryrun_checks.validate import (
            validate_transcript,
        )

        for scenario in ("normal", "stale-ack", "contact-loss"):
            with self.subTest(scenario=scenario):
                source = build_transcript(scenario)
                before = copy.deepcopy(source)
                self.assertTrue(validate_transcript(source))
                self.assertEqual(source, before)
        source = build_transcript("contact-loss")
        key = "last_reported_in_flight_steps"
        self.assertNotIn(key, source["steps"][0]["counts"])
        self.assertIs(type(source["steps"][-1]["counts"][key]), int)
        self.assertEqual(source["steps"][-1]["counts"][key], 0)

    def test_count_keys_are_optional_independent_and_strict(self) -> None:
        from workstreams.experience.transcript_dryrun_checks.validate import (
            validate_transcript,
        )

        source = build_transcript("contact-loss")
        for counts in (
            {},
            {"last_reported_in_flight_steps": 0},
            {"last_reported_completed_steps": 0},
            {"last_reported_completed_steps": 4, "last_reported_in_flight_steps": 0},
        ):
            final = {**source["steps"][-1], "counts": counts}
            self.assertTrue(
                validate_transcript({**source, "steps": [*source["steps"][:-1], final]})
            )
        for key in ("last_reported_completed_steps", "last_reported_in_flight_steps"):
            for bad in (False, True, 0.0, None, -1, "synthetic-count-marker"):
                with self.subTest(key=key, bad=bad):
                    final = {**source["steps"][-1], "counts": {key: bad}}
                    self.assertFalse(
                        validate_transcript(
                            {**source, "steps": [*source["steps"][:-1], final]}
                        )
                    )
        final = {**source["steps"][-1], "counts": {"synthetic-count-marker": 0}}
        self.assertFalse(
            validate_transcript({**source, "steps": [*source["steps"][:-1], final]})
        )

    def test_schema_rejects_bad_envelope_and_step_shapes(self) -> None:
        from workstreams.experience.transcript_dryrun_checks.validate import (
            validate_transcript,
        )

        source = build_transcript("normal")
        invalid_envelopes: tuple[object, ...] = (
            None,
            [],
            {},
            {**source, "schema_version": True},
            {**source, "schema_version": 2},
            {**source, "simulated": 1},
            {**source, "executed": 0},
            {**source, "scenario": "synthetic-scenario-marker"},
            {**source, "steps": []},
            {**source, "extra": True},
        )
        for bad in invalid_envelopes:
            with self.subTest(bad=bad):
                self.assertFalse(validate_transcript(bad))
        final = source["steps"][-1]
        for bad_step in (
            {**final, "step": 3.0},
            {**final, "step": 2},
            {**final, "status": "synthetic-status-marker"},
            {**final, "counts": None},
            {**final, "facts": ["synthetic-fact-marker"]},
            {**final, "facts": "stop_confirmed"},
            {**final, "unknown": [None]},
            {**final, "extra": True},
        ):
            with self.subTest(bad_step=bad_step):
                self.assertFalse(
                    validate_transcript(
                        {**source, "steps": [*source["steps"][:-1], bad_step]}
                    )
                )
        self.assertFalse(
            validate_transcript(
                {
                    **source,
                    "steps": [
                        {
                            key: value
                            for key, value in source["steps"][0].items()
                            if key != "counts"
                        }
                    ],
                }
            )
        )

    def test_schema_does_not_reconcile_adjacent_statuses(self) -> None:
        from workstreams.experience.transcript_dryrun_checks.validate import (
            validate_transcript,
        )

        source = build_transcript("normal")
        final = {**source["steps"][-1], "step": 2}
        self.assertTrue(
            validate_transcript({**source, "steps": [source["steps"][0], final]})
        )

    def test_fixed_cli_paths_do_not_echo_write_or_open_sockets(self) -> None:
        for args in (
            (),
            ("--demo",),
            ("--demo", "synthetic-refusal-marker"),
            ("--demo", "valid", "synthetic-extra-marker"),
            ("--input", "synthetic-path-marker"),
        ):
            with self.subTest(args=args):
                self.assertEqual(_run(*args), (2, _REFUSAL, b""))
        for demo, expected in (
            ("valid", (0, _VALID, b"")),
            ("invalid", (2, _REFUSAL, b"")),
            ("unknown", (2, _REFUSAL, b"")),
        ):
            self.assertEqual(_run("--demo", demo, guarded=True), expected)
