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

from rust.native_acceptance.offline_setup import verify as v
from rust.native_acceptance.release_inventory import inventory
from rust.native_acceptance.sol_finish.operator import bind

BASE = "594a45f96c84e3c0d7207ba55d40275796712f8d"


def trace(events: tuple[str, ...]) -> bytes:
    return "".join(f"{i} {code}\n" for i, code in enumerate(events)).encode("ascii")


class BindingTests(unittest.TestCase):
    def test_binder_checks_distinct_exact_reopen_bytes(self) -> None:
        with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as tmp:
            root = Path(tmp)
            paths = {
                name: root / name
                for name in (
                    "plan",
                    "observation",
                    "trace",
                    "isolation_trace",
                    "saved",
                    "reopened",
                    "package",
                    "staged",
                    "model",
                    "projector",
                )
            }
            paths["staged"].mkdir()
            raw = b'{"simulated":true,"status":"dispatched","initial_queued":2,"dispatches":["first","second"],"completed":null}'

            def put(name: str, data: bytes) -> str:
                paths[name].write_bytes(data)
                return sha256(data).hexdigest()

            plan = dict(
                schema_version=1,
                mode="observed_private",
                case_id="a" * 32,
                run_id="b" * 32,
                seat="Chief",
                source_revision=BASE,
                contract_revision=BASE,
                app_sha256="c" * 64,
                inventory_sha256="d" * 64,
                package_sha256=put("package", b"inert approved package"),
                model_sha256=put("model", b"inert model"),
                model_revision="e" * 40,
                projector_sha256=put(
                    "projector", b"inert helper bytes, never executed"
                ),
            )
            plan_pin = put("plan", json.dumps(plan).encode())
            obs = {
                **{
                    key: plan[key]
                    for key in (
                        "schema_version",
                        "mode",
                        "case_id",
                        "run_id",
                        "seat",
                        "app_sha256",
                    )
                },
                "plan_sha256": plan_pin,
                "trace_sha256": put("trace", trace(bind.NEEDED)),
                "isolation_trace_sha256": put(
                    "isolation_trace", b"inert isolation record"
                ),
                "saved_sha256": put("saved", raw),
                "reopened_sha256": put("reopened", raw),
                "ordered_preview": True,
                "matching_consent": True,
                "fresh_process_reopen": True,
                "guest_disconnected": True,
            }
            obs_pin = put("observation", json.dumps(obs).encode())
            args = argparse.Namespace(
                **paths,
                guest_opt_in=True,
                plan_sha256=plan_pin,
                observation_sha256=obs_pin,
                case_id=plan["case_id"],
                run_id=plan["run_id"],
            )
            with (
                patch.object(
                    inventory,
                    "inspect",
                    return_value=SimpleNamespace(
                        payload=[
                            SimpleNamespace(
                                kind="application", sha256=plan["app_sha256"]
                            )
                        ],
                        external_model={
                            "sha256": plan["model_sha256"],
                            "snapshot": plan["model_revision"],
                        },
                    ),
                ),
                patch.object(bind, "project") as projector,
            ):
                self.assertEqual(
                    bind.evaluate(args)["verdict"], "private_observations_consistent"
                )
                projector.assert_called_once_with(paths["projector"], raw)
                projector.reset_mock()
                args.reopened = paths["saved"]
                with self.assertRaisesRegex(v.Refusal, "^reopen_not_independent$"):
                    bind.evaluate(args)
                args.reopened = paths["reopened"]
                put("reopened", raw + b" ")
                with self.assertRaisesRegex(v.Refusal, "^reopen_bytes$"):
                    bind.evaluate(args)
                projector.assert_not_called()

    def test_contract_source_and_bytes(self) -> None:
        bind.check_contracts(BASE, BASE)
        with self.assertRaisesRegex(v.Refusal, "^contract_revision$"):
            bind.check_contracts("0" * 40)

    def test_trace_order_and_duplicate_signal(self) -> None:
        bind.check_trace(trace(bind.NEEDED))
        for altered in (tuple(reversed(bind.NEEDED)), bind.NEEDED + ("receipt_saved",)):
            with (
                self.subTest(altered=altered),
                self.assertRaisesRegex(v.Refusal, "^trace_order$"),
            ):
                bind.check_trace(trace(altered))

    def test_timed_or_hash_only_is_never_inference(self) -> None:
        for events in (
            ("model_hash_ok",),
            tuple(x for x in bind.NEEDED if x != "model_generate_ok"),
        ):
            # The first row is timed generation start followed by hashing only.
            if events == ("model_hash_ok",):
                events = ("generation_started", *events)
            with self.subTest(events=events), self.assertRaises(FileNotFoundError):
                bind.check_trace(trace(events))

    def test_bad_trace_refuses_without_private_echo(self) -> None:
        with self.assertRaisesRegex(v.Refusal, "^trace_format$"):
            bind.check_trace(b"0 INVENTED_PRIVATE_INPUT_SOL_1\n")
        with self.assertRaisesRegex(v.Refusal, "^trace_conflict$"):
            bind.check_trace(trace(bind.NEEDED + ("receipt_save_failed",)))

    def test_observation_binds_seat_run_and_witnesses(self) -> None:
        plan: dict[str, object] = dict(
            case_id="a" * 32, run_id="b" * 32, seat="Chief", app_sha256="c" * 64
        )
        pin = "d" * 64
        obs = dict(
            **plan,
            schema_version=1,
            mode="observed_private",
            plan_sha256=pin,
            trace_sha256="e" * 64,
            isolation_trace_sha256="f" * 64,
            saved_sha256="1" * 64,
            reopened_sha256="1" * 64,
            ordered_preview=True,
            matching_consent=True,
            fresh_process_reopen=True,
            guest_disconnected=True,
        )
        self.assertEqual(bind.check_observation(obs, plan, pin), obs)
        for key, val, reason in (
            ("seat", "Coder", "run_binding"),
            ("run_id", "3" * 32, "run_binding"),
            ("reopened_sha256", "2" * 64, "reopen_bytes"),
            ("mode", "synthetic", "plan_binding"),
        ):
            with (
                self.subTest(key=key),
                self.assertRaisesRegex(v.Refusal, f"^{reason}$"),
            ):
                bind.check_observation({**obs, key: val}, plan, pin)
        for flag in (
            "ordered_preview",
            "matching_consent",
            "fresh_process_reopen",
            "guest_disconnected",
        ):
            with self.subTest(flag=flag), self.assertRaises(FileNotFoundError):
                bind.check_observation({**obs, flag: False}, plan, pin)

    def test_unavailable_preflight_does_not_open_inputs(self) -> None:
        args = argparse.Namespace(guest_opt_in=True, **dict.fromkeys(bind.FIELDS))
        args.plan = "INVENTED_PRIVATE_INPUT_SOL_1"
        with patch.object(
            v, "read_input", side_effect=AssertionError("unexpected read")
        ):
            with self.assertRaises(FileNotFoundError):
                bind.evaluate(args)

    def test_cli_hides_bad_flag_and_defaults_to_not_evaluated(self) -> None:
        argv = [
            sys.executable,
            "-B",
            "-m",
            "rust.native_acceptance.sol_finish.operator.bind",
        ]
        for extra, status, verdict in (
            ([], 3, "not_evaluated"),
            (["--INVENTED_PRIVATE_INPUT_SOL_1"], 2, "refused"),
        ):
            with self.subTest(status=status):
                result = subprocess.run(
                    [*argv, *extra], capture_output=True, timeout=10, check=False
                )
                self.assertEqual((result.returncode, result.stderr), (status, b""))
                self.assertEqual(json.loads(result.stdout)["verdict"], verdict)
                self.assertNotIn(b"INVENTED_PRIVATE_INPUT_SOL_1", result.stdout)
