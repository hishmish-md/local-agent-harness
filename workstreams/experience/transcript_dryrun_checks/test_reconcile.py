import subprocess
import sys
import unittest

from workstreams.experience.run_receipt_transcript.transcript import build_transcript

_MODULE = "workstreams.experience.transcript_dryrun_checks.reconcile_cli"
_REFUSAL = b"Transcript reconciliation refused.\n"


def _run(*args: str) -> tuple[int, bytes, bytes]:
    result = subprocess.run(
        [sys.executable, "-B", "-m", _MODULE, *args],
        input=b"synthetic-stdin\n",
        capture_output=True,
        check=False,
        timeout=15,
    )
    return result.returncode, result.stdout, result.stderr


class ReconciliationTests(unittest.TestCase):
    def test_cli_distinguishes_three_outcomes(self) -> None:
        self.assertEqual(_run("--demo", "valid"), (0, b"Transcript consistent.\n", b""))
        self.assertEqual(_run("--demo", "inconsistent"), (2, _REFUSAL, b""))
        self.assertEqual(
            _run("--demo", "ambiguous"),
            (0, b"Transcript permitted; evidence incomplete.\n", b""),
        )

    def test_refusal_arguments_are_fixed(self) -> None:
        for args in (
            (),
            ("--demo", "synthetic-rejected-marker"),
            ("--demo", "valid", "extra"),
        ):
            self.assertEqual(_run(*args), (2, _REFUSAL, b""))

    def test_supported_stop_with_unknown_step_outcome(self) -> None:
        from workstreams.experience.transcript_dryrun_checks.reconcile import (
            Reconciliation,
            reconcile_transcript,
        )

        receipt = build_transcript("normal")
        self.assertEqual(
            reconcile_transcript(receipt), Reconciliation("consistent", True)
        )
        self.assertEqual(receipt["steps"][-1]["unknown"], ["started_step_outcome"])

    def test_stale_missing_or_unknown_are_not_proof_of_stop(self) -> None:
        from workstreams.experience.transcript_dryrun_checks.reconcile import (
            Reconciliation,
            reconcile_transcript,
        )

        stale = build_transcript("stale-ack")
        self.assertEqual(
            reconcile_transcript(stale), Reconciliation("ambiguous", False)
        )
        steps = stale["steps"]
        for facts, unknown in (
            ([], []),
            ([], ["halt_confirmation"]),
            (["stop_unconfirmed_after_ack"], []),
        ):
            final = {
                **steps[-1],
                "status": "halt_confirmed",
                "facts": facts,
                "unknown": unknown,
            }
            expected = (
                Reconciliation("ambiguous", False)
                if not facts and not unknown
                else None
            )
            self.assertEqual(
                reconcile_transcript({**stale, "steps": [*steps[:-1], final]}), expected
            )
        confirmed = build_transcript("normal")
        without_request = {
            **confirmed,
            "steps": [confirmed["steps"][0], {**confirmed["steps"][-1], "step": 2}],
        }
        self.assertEqual(
            reconcile_transcript(without_request), Reconciliation("ambiguous", False)
        )

    def test_rejects_false_evidence_and_conflicts_without_partial_result(self) -> None:
        from workstreams.experience.transcript_dryrun_checks.reconcile import (
            reconcile_transcript,
        )
        from workstreams.experience.transcript_dryrun_checks.validate import (
            validate_transcript,
        )

        source = build_transcript("normal")
        steps = source["steps"]
        final = steps[-1]
        for changes in (
            {"unknown": ["halt_confirmation"]},
            {"facts": ["stop_confirmed", "stop_unconfirmed_after_ack"]},
            {"status": "running"},
        ):
            candidate = {**source, "steps": [*steps[:-1], {**final, **changes}]}
            self.assertTrue(validate_transcript(candidate))
            self.assertIsNone(reconcile_transcript(candidate))
        known_false = {
            **source,
            "steps": [*steps[:-1], {**final, "known": {"halt_confirmed": False}}],
        }
        self.assertIsNone(reconcile_transcript(known_false))
        regression = {**source, "steps": [*steps, {**steps[0], "step": 4}]}
        self.assertIsNone(reconcile_transcript(regression))

    def test_same_observation_cannot_establish_order_of_confirmation_and_loss(
        self,
    ) -> None:
        from workstreams.experience.transcript_dryrun_checks.reconcile import (
            Reconciliation,
            reconcile_transcript,
        )

        source = build_transcript("normal")
        steps = source["steps"]
        for facts in (
            ["stop_confirmed", "contact_lost"],
            ["contact_lost", "stop_confirmed"],
        ):
            with self.subTest(facts=facts):
                combined = {**steps[-1], "facts": facts}
                self.assertEqual(
                    reconcile_transcript({**source, "steps": [*steps[:-1], combined]}),
                    Reconciliation("ambiguous", False),
                )
                later = {**combined, "step": 4}
                self.assertEqual(
                    reconcile_transcript({**source, "steps": [*steps, later]}),
                    Reconciliation("ambiguous", True),
                )

    def test_contact_loss_preserves_only_previously_supported_confirmation(
        self,
    ) -> None:
        from workstreams.experience.transcript_dryrun_checks.reconcile import (
            Reconciliation,
            reconcile_transcript,
        )

        loss = build_transcript("contact-loss")
        self.assertEqual(reconcile_transcript(loss), Reconciliation("ambiguous", False))
        normal = build_transcript("normal")
        for status in ("contact_lost", "halt_confirmed"):
            last: dict[str, object] = {
                "step": 4,
                "status": status,
                "facts": ["contact_lost"],
                "unknown": ["current_activity", "started_step_outcome"],
                "counts": {},
            }
            self.assertEqual(
                reconcile_transcript({**normal, "steps": [*normal["steps"], last]}),
                Reconciliation("ambiguous", True),
            )
