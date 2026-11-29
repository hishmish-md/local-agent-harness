import subprocess
import sys
import unittest

from workstreams.experience.run_receipt_transcript.transcript import build_transcript
from workstreams.experience.transcript_dryrun_checks.validate import validate_transcript
from workstreams.experience.transcript_user_summary.examples import build_case
from workstreams.experience.transcript_user_summary.summary import render_summary

_MODULE = "workstreams.experience.transcript_user_summary.examples"
_REFUSAL = "Tester receipt unavailable.\n"
_PREFIX = "Simulated receipt (no live execution).\n"
_NO_COUNTS = "No in-flight count reported.\nNo completed-step count reported.\n"


class IntegrationExamplesTests(unittest.TestCase):
    def test_four_cases_through_the_real_cli(self) -> None:
        cases = (
            (
                "normal",
                0,
                _PREFIX
                + "Stop confirmed.\nThe outcome of the step that already started is unknown.\n"
                + _NO_COUNTS,
                "step was cancelled",
            ),
            (
                "stale-ack",
                0,
                _PREFIX + "Stop not confirmed.\n" + _NO_COUNTS,
                "Stop confirmed.",
            ),
            (
                "contact-loss",
                0,
                _PREFIX
                + "Contact lost. Current activity is unknown.\nStop not confirmed.\nLast reported: 0 in flight\nNo completed-step count reported.\n",
                "Current activity: 0",
            ),
            ("refusal", 2, _REFUSAL, "Simulated receipt"),
        )
        for name, exit_code, expected, forbidden in cases:
            with self.subTest(name=name):
                result = subprocess.run(
                    [sys.executable, "-B", "-m", _MODULE, "--demo", name],
                    input=b"synthetic-marker\n",
                    capture_output=True,
                    check=False,
                    timeout=20,
                )
                self.assertEqual(
                    (result.returncode, result.stdout, result.stderr),
                    (exit_code, expected.encode(), b""),
                )
                self.assertNotIn(forbidden.encode(), result.stdout)

    def test_same_alias_changes_when_evidence_changes(self) -> None:
        normal = build_transcript("normal")
        stale = build_transcript("stale-ack")
        changed = {**normal, "steps": [*normal["steps"][:-1], stale["steps"][-1]]}
        self.assertEqual(changed["scenario"], "normal")
        self.assertIn("Stop confirmed.\n", render_summary(normal) or "")
        self.assertEqual(
            render_summary(changed), _PREFIX + "Stop not confirmed.\n" + _NO_COUNTS
        )

    def test_refusal_is_a_reconciliation_failure_not_a_schema_or_startup_failure(
        self,
    ) -> None:
        candidate = build_case("refusal")
        self.assertTrue(validate_transcript(candidate))
        self.assertIsNone(render_summary(candidate))
        result = subprocess.run(
            [sys.executable, "-B", "-m", _MODULE, "--demo", "synthetic-unknown-marker"],
            capture_output=True,
            check=False,
            timeout=20,
        )
        self.assertEqual(
            (result.returncode, result.stdout, result.stderr),
            (2, _REFUSAL.encode(), b""),
        )
