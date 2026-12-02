import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

from rust.native_acceptance.offline_setup import verify as base
from rust.native_acceptance.release_inventory import inventory
from rust.native_acceptance.sol_finish.operator import bind
from rust.native_acceptance.sol_finish.seats import verify


class SeatsTests(unittest.TestCase):
    def test_same_payload_swaps_refused(self) -> None:
        result = verify.self_test()
        self.assertEqual(result["bound_fixture_seats"], 4)
        self.assertEqual(result["identity_refusals"], 2)
        self.assertEqual(result["actual_guest"], "not_evaluated")

    def test_missing_private_inputs_and_redacted_bad_argument(self) -> None:
        for flags, expected_code, reason in (
            ([], 3, "missing_prerequisites"),
            (["--invented-secret"], 2, "arguments"),
        ):
            result = subprocess.run(
                [
                    sys.executable,
                    "-B",
                    "-m",
                    "rust.native_acceptance.sol_finish.seats.verify",
                    *flags,
                ],
                capture_output=True,
                check=False,
            )
            self.assertEqual((result.returncode, result.stderr), (expected_code, b""))
            self.assertEqual(json.loads(result.stdout)["reason"], reason)
            self.assertNotIn(b"secret", result.stdout)

    def test_non_unique_profiles_are_not_distinct_seats(self) -> None:
        from dataclasses import replace

        rows = [
            verify.Identity(
                seat, f"{3 * i:032x}", f"{3 * i + 1:032x}", f"{3 * i + 2:032x}"
            )
            for i, seat in enumerate(bind.SEATS, 1)
        ]
        rows[2] = replace(rows[2], profile_id=rows[0].profile_id)
        with self.assertRaisesRegex(base.Refusal, "^identity_reused$"):
            verify.four_rows(rows)

    def test_real_files_four_bound_captures_and_refusals(self) -> None:
        with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as tmp:
            root = Path(tmp)

            def put(relative: str, raw: bytes) -> str:
                path = root / relative
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(raw)
                return sha256(raw).hexdigest()

            def document(relative: str, body: object) -> str:
                return put(relative, json.dumps(body).encode("utf-8"))

            source = "594a45f96c84e3c0d7207ba55d40275796712f8d"
            shared = dict(
                source_revision=source,
                contract_revision=source,
                app_sha256="c" * 64,
                inventory_sha256="d" * 64,
                package_sha256=put("candidate.zip", b"inert package"),
                model_sha256=put("model.gguf", b"inert model"),
                model_revision="e" * 40,
                projector_sha256=put("projector.exe", b"inert helper, not executed"),
            )
            (root / "staged").mkdir()
            iso = put("isolation.trace", b"inert witness record")
            planned, observed = [], []
            common = dict(schema_version=1, mode="observed_private")
            for i, seat in enumerate(bind.SEATS, 1):
                f = f"seat-{i}"
                ids = dict(
                    seat=seat, case_id=f"{3 * i:032x}", run_id=f"{3 * i + 1:032x}"
                )
                profile = dict(profile_id=f"{3 * i + 2:032x}")
                pin = document(f + "/plan.json", {**common, **ids, **shared})
                planned.append({**ids, **profile, "plan_sha256": pin})
                t = put(
                    f + "/qat.trace",
                    "".join(
                        f"{j} {name}\n" for j, name in enumerate(bind.NEEDED)
                    ).encode(),
                )
                saved = put(f + "/saved.json", verify.RECEIPT)
                reopened = put(f + "/reopened.json", verify.RECEIPT)
                witness_pin = document(
                    f + "/observation.json",
                    dict(
                        common,
                        **ids,
                        plan_sha256=pin,
                        app_sha256=shared["app_sha256"],
                        trace_sha256=t,
                        isolation_trace_sha256=iso,
                        saved_sha256=saved,
                        reopened_sha256=reopened,
                        ordered_preview=True,
                        matching_consent=True,
                        fresh_process_reopen=True,
                        guest_disconnected=True,
                    ),
                )
                observed.append(
                    {
                        **ids,
                        **profile,
                        "observation_sha256": witness_pin,
                        "saved_sha256": saved,
                    }
                )
            plan_pin = document(
                "plan.json",
                dict(common, **shared, rows=planned, stage1_revision=verify.STAGE1),
            )
            witness = dict(
                common,
                rows=observed,
                plan_sha256=plan_pin,
                isolation_trace_sha256=iso,
                **dict.fromkeys(verify.ISOLATION.split(), True),
            )
            args = argparse.Namespace(
                root=str(root),
                guest_opt_in=True,
                plan_sha256=plan_pin,
                witness_sha256=document("witness.json", witness),
            )
            report = SimpleNamespace(
                payload=[
                    SimpleNamespace(kind="application", sha256=shared["app_sha256"])
                ],
                external_model={
                    "sha256": shared["model_sha256"],
                    "snapshot": shared["model_revision"],
                },
            )
            with (
                patch.object(inventory, "inspect", return_value=report),
                patch.object(bind, "project") as project,
            ):
                result = verify.private(args)
                self.assertEqual(result["bound_seats"], 4)
                self.assertEqual(project.call_count, 4)
                project.reset_mock()
                for key, replacement, reason in (
                    ("seat", bind.SEATS[1], "seat_set"),
                    ("run_id", "f" * 32, "run_binding"),
                ):
                    wrong = dict(
                        witness,
                        rows=[dict(observed[0], **{key: replacement}), *observed[1:]],
                    )
                    args.witness_sha256 = document("witness.json", wrong)
                    with self.assertRaisesRegex(base.Refusal, f"^{reason}$"):
                        verify.private(args)
                args.witness_sha256 = document(
                    "witness.json", dict(witness, guest_outbound_denied=False)
                )
                with self.assertRaises(FileNotFoundError):
                    verify.private(args)
                args.witness_sha256 = document("witness.json", witness)
                reopened_path = root / "seat-2/reopened.json"
                reopened_path.unlink()
                os.link(root / "seat-1/saved.json", reopened_path)
                with self.assertRaisesRegex(base.Refusal, "^shared_capture$"):
                    verify.private(args)
                project.assert_not_called()
