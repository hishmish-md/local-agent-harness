import io
import json
import subprocess
import sys
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

from workstreams.experience.receipt_replay_demo import cli as replay_cli
from workstreams.experience.replay_transition_index import cli

_SCRIPT = Path(__file__).with_name("cli.py")
_USAGE = b"Usage: cli.py --demo [requested-to-confirmed|running-to-requested|requested-to-contact-lost|confirmed-to-contact-lost]\n"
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


def run_cli(*args: str, guarded: bool = False) -> tuple[int, bytes, bytes]:
    cmd = [sys.executable, "-B"]
    if guarded:
        cmd.extend(("-c", _GUARD))
    proc = subprocess.run(
        [*cmd, str(_SCRIPT), *args],
        input=b"synthetic-stdin-marker\n",
        capture_output=True,
        timeout=15,
        check=False,
    )
    return proc.returncode, proc.stdout, proc.stderr


def result(query: str, *aliases: str) -> tuple[int, bytes, bytes]:
    data = json.dumps({"transition": query, "matches": aliases}, separators=(",", ":"))
    return 0, (data + "\n").encode(), b""


class TransitionIndexTests(unittest.TestCase):
    def test_default_matches_only_normal_and_is_repeatable(self) -> None:
        expected = result("requested-to-confirmed", "normal")
        self.assertEqual(run_cli("--demo"), expected)
        self.assertEqual(run_cli("--demo", "requested-to-confirmed"), expected)

    def test_multiple_matches_have_stable_order(self) -> None:
        self.assertEqual(
            run_cli("--demo", "running-to-requested"),
            result("running-to-requested", "contact-loss", "normal", "stale-ack"),
        )

    def test_contact_loss_and_valid_empty_match(self) -> None:
        self.assertEqual(
            run_cli("--demo", "requested-to-contact-lost"),
            result("requested-to-contact-lost", "contact-loss"),
        )
        self.assertEqual(
            run_cli("--demo", "confirmed-to-contact-lost"),
            result("confirmed-to-contact-lost"),
        )

    def test_refused_selections_never_echo_or_emit_results(self) -> None:
        for args in (
            (),
            ("requested-to-confirmed",),
            ("--demo", "normal"),
            ("--demo", "\x1b[31msynthetic-argument-marker"),
            ("--demo", "requested-to-confirmed", "synthetic-extra-marker"),
        ):
            with self.subTest(args=args):
                self.assertEqual(run_cli(*args), (2, _USAGE, b""))

    def test_reader_uses_observed_adjacent_statuses_not_event_kinds(self) -> None:
        from workstreams.experience.replay_transition_index import index

        normal = replay_cli.replay("normal")
        stale = replay_cli.replay("stale-ack")
        lost = replay_cli.replay("contact-loss")
        # An intervening contact loss makes the two statuses nonadjacent.
        synthetic = (normal[0], normal[1], lost[-1], normal[-1])
        histories = {"contact-loss": lost, "normal": synthetic, "stale-ack": stale}
        with patch.object(
            replay_cli, "replay", side_effect=histories.__getitem__
        ) as read:
            self.assertEqual(index.matching_aliases("requested-to-confirmed"), ())
        self.assertEqual(
            [call.args for call in read.call_args_list],
            [("contact-loss",), ("normal",), ("stale-ack",)],
        )

    def test_unavailable_replay_is_not_an_empty_match_or_partial_result(self) -> None:
        actual = replay_cli.replay
        output = io.BytesIO()
        with (
            patch.object(
                replay_cli,
                "replay",
                side_effect=lambda alias: () if alias == "stale-ack" else actual(alias),
            ),
            patch.object(sys, "argv", [str(_SCRIPT), "--demo", "running-to-requested"]),
            patch.object(sys, "stdout", SimpleNamespace(buffer=output)),
        ):
            self.assertEqual(cli.main(), 2)
        self.assertEqual(output.getvalue(), b"Replay interface unavailable.\n")

    def test_missing_public_reader_is_reported_without_results(self) -> None:
        output = io.BytesIO()
        with (
            patch.object(replay_cli, "replay", None),
            patch.object(sys, "argv", [str(_SCRIPT), "--demo"]),
            patch.object(sys, "stdout", SimpleNamespace(buffer=output)),
        ):
            self.assertEqual(cli.main(), 2)
        self.assertEqual(output.getvalue(), b"Replay interface unavailable.\n")

    def test_exercised_paths_do_not_write_or_use_sockets(self) -> None:
        for args, expected in (
            (("--demo",), result("requested-to-confirmed", "normal")),
            (
                ("--demo", "confirmed-to-contact-lost"),
                result("confirmed-to-contact-lost"),
            ),
            (("--demo", "synthetic-refusal-marker"), (2, _USAGE, b"")),
        ):
            with self.subTest(args=args):
                self.assertEqual(run_cli(*args, guarded=True), expected)
