import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest

from workstreams.experience.transcript_dryrun_checks.verify_handoff import (
    verify_handoff,
)

_MODULE = "workstreams.experience.transcript_dryrun_checks.verify_handoff"
_ROOT = Path(__file__).resolve().parents[3]


class RelocatedHandoffTests(unittest.TestCase):
    def test_runs_real_commands_in_moved_bundle_with_clean_import_paths(self) -> None:
        with TemporaryDirectory(prefix="transcript-relocated-") as temp:
            target = Path(temp) / "offline"
            child = subprocess.run(
                [sys.executable, "-B", "-m", _MODULE, str(target)],
                cwd=_ROOT,
                env={**os.environ, "PYTHONPATH": str(_ROOT)},
                capture_output=True,
                check=False,
                text=True,
                timeout=100,
            )
            self.assertEqual((child.returncode, child.stderr), (0, ""), child.stdout)
            record = json.loads(child.stdout)
            self.assertIs(record["pythonpath_cleared"], True)
            bundle = Path(record["bundle"])
            self.assertEqual(bundle, (target / "bundle").resolve())
            self.assertFalse(bundle.is_relative_to(_ROOT))
            self.assertEqual(
                {Path(path) for path in record["imports"]}, set(bundle.rglob("*.py"))
            )
            self.assertEqual(len(record["imports"]), 7)
            self.assertEqual(
                [row["actual"]["exit"] for row in record["observations"]],
                [0, 2, 0, 0, 2],
            )
            for row in record["observations"]:
                actual = row["actual"]
                self.assertEqual(Path(actual["cwd"]), bundle)
                self.assertEqual(
                    {key: actual[key] for key in ("exit", "stdout", "stderr")},
                    row["expected"],
                )
            control = record["missing_dependency"]["actual"]
            self.assertEqual((control["exit"], control["stdout"]), (1, ""))
            self.assertIn("ModuleNotFoundError:", control["stderr"])
            self.assertNotIn("Transcript validation refused.", control["stdout"])

    def test_existing_destination_is_not_touched(self) -> None:
        with TemporaryDirectory(prefix="transcript-existing-") as temp:
            target = Path(temp)
            sentinel = target / "sentinel"
            sentinel.write_bytes(b"synthetic-sentinel")
            with self.assertRaises(FileExistsError):
                verify_handoff(_ROOT, target)
            self.assertEqual(list(target.iterdir()), [sentinel])
            self.assertEqual(sentinel.read_bytes(), b"synthetic-sentinel")
