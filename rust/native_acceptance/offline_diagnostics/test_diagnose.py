from hashlib import sha256
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from diagnose import AMD64, HOST_DLLS, Host, classify_host, inspect

CLI = Path(__file__).with_name("diagnose.py")
MARKER = "INVENTED_PRIVATE_MARKER_15"
FILES = (
    "crew-native.exe",
    "START-HERE.txt",
    "MODEL-PIN.json",
    "runtime/crew_qat_adapter.dll",
    "runtime/llama.dll",
    "runtime/ggml.dll",
    "runtime/ggml-base.dll",
    "runtime/ggml-cpu-x64.dll",
    "runtime/RELEASE.txt",
    "runtime/LICENSE-llama.cpp.txt",
    "runtime/THIRD_PARTY_LICENSES.txt",
)


class Fixture(unittest.TestCase):
    def setUp(self) -> None:
        temp = tempfile.TemporaryDirectory(prefix=MARKER)
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.stage = self.root / MARKER
        (self.stage / "runtime").mkdir(parents=True)
        self.model = self.root / (MARKER + ".gguf")
        self.model.write_bytes(b"invented model bytes")
        self.data = dict.fromkeys(FILES, MARKER.encode())
        self.descriptor = {
            "file": self.model.name,
            "bytes": self.model.stat().st_size,
            "sha256": sha256(self.model.read_bytes()).hexdigest(),
            "contains_weights": False,
            "verification_source": MARKER,
        }
        self.data["MODEL-PIN.json"] = json.dumps(self.descriptor).encode()
        for name, data in self.data.items():
            (self.stage / name).write_bytes(data)
        self.sums = self.stage / "SHA256SUMS"
        self.pin = self.index()
        (self.stage / "prompt.txt").write_text(MARKER, encoding="utf-8")
        (self.stage / "receipt.json").write_text(MARKER, encoding="utf-8")

    def index(self) -> str:
        raw = "".join(
            f"{sha256(content).hexdigest()}  {name}\n"
            for name, content in sorted(self.data.items())
        ).encode()
        self.sums.write_bytes(raw)
        return sha256(raw).hexdigest()

    def args(
        self, *extra: str, model: bool = True, pin: str | None = None
    ) -> list[str]:
        args = ["--package", str(self.stage), "--inventory-sha256", pin or self.pin]
        return args + (["--model", str(self.model)] if model else []) + list(extra)

    def invoke(
        self, args: list[str], guard: bool = False
    ) -> subprocess.CompletedProcess[bytes]:
        prefix = [sys.executable, "-I", "-B"]
        env = dict(os.environ, CREW_GGUF_MODEL=MARKER, PRIVATE_TOKEN=MARKER)
        if guard:
            prefix += ["-c", AUDIT]
        out = subprocess.run(
            prefix + [str(CLI), *args],
            env=env,
            capture_output=True,
            check=False,
            timeout=15,
        )
        self.assertNotIn(MARKER.encode(), out.stdout + out.stderr)
        return out

    def test_cli_verified_package_and_model(self) -> None:
        result = self.invoke(self.args())
        self.assertIn(result.returncode, (0, 1))
        self.assertEqual(result.stderr, b"")
        report = json.loads(result.stdout)
        self.assertEqual(
            set(report),
            {"schema_version", "status", "checks", "findings", "next_steps"},
        )
        self.assertEqual(report["checks"]["inventory"], "matched")
        self.assertEqual(report["checks"]["bundled_runtime"], "matched")
        self.assertEqual(report["checks"]["external_model"], "matched")
        self.assertEqual(result.stdout, self.invoke(self.args(), guard=True).stdout)

    def test_missing_runtime_and_model_both_reported(self) -> None:
        (self.stage / "runtime/ggml.dll").unlink()
        self.model.unlink()
        result = self.invoke(self.args(), guard=True)
        self.assertEqual((result.returncode, result.stderr), (1, b""))
        report = json.loads(result.stdout)
        self.assertIn("bundled_runtime_missing", report["findings"])
        self.assertIn("external_model_missing", report["findings"])

    def test_wrong_inventory_stops_payload_checks(self) -> None:
        result = self.invoke(self.args(pin="0" * 64), guard=True)
        self.assertEqual((result.returncode, result.stderr), (1, b""))
        report = json.loads(result.stdout)
        self.assertEqual(report["checks"]["inventory"], "mismatch")
        self.assertEqual(report["checks"]["bundled_runtime"], "not_checked")
        self.assertEqual(report["checks"]["external_model"], "not_checked")
        self.assertIn("inventory_checksum_mismatch", report["findings"])

    def test_substitution_of_equal_length_and_missing_runtime_not_masked(self) -> None:
        (self.stage / "runtime/llama.dll").write_bytes(
            b"x" * len(self.data["runtime/llama.dll"])
        )
        (self.stage / "runtime/ggml.dll").unlink()
        self.model.write_bytes(b"X" + self.model.read_bytes()[1:])
        result = self.invoke(self.args(), guard=True)
        self.assertEqual((result.returncode, result.stderr), (1, b""))
        report = json.loads(result.stdout)
        for finding in (
            "bundled_runtime_missing",
            "bundled_runtime_checksum_mismatch",
            "external_model_checksum_mismatch",
        ):
            self.assertIn(finding, report["findings"])

    def test_invalid_descriptor_and_omitted_model(self) -> None:
        self.descriptor["bytes"] = True
        self.data["MODEL-PIN.json"] = json.dumps(self.descriptor).encode()
        (self.stage / "MODEL-PIN.json").write_bytes(self.data["MODEL-PIN.json"])
        self.pin = self.index()
        result = self.invoke(self.args())
        self.assertEqual(
            json.loads(result.stdout)["checks"]["external_model"], "pin_invalid"
        )
        result = self.invoke(self.args(model=False), guard=True)
        self.assertEqual(
            json.loads(result.stdout)["checks"]["external_model"], "not_provided"
        )

    def test_reject_private_argument_and_malformed_pin_without_echo(self) -> None:
        for args in (self.args("--" + MARKER), self.args(pin=MARKER)):
            with self.subTest(args=args):
                result = self.invoke(args, guard=True)
                self.assertEqual(
                    (result.returncode, result.stdout, result.stderr),
                    (2, b"", b"Diagnostics refused: invalid arguments.\n"),
                )

    def test_host_states_and_recovery_actions(self) -> None:
        system_dir = self.root / "synthetic-system32"
        system_dir.mkdir()
        with self.subTest(state="missing_runtime"):
            for name in HOST_DLLS[:-1]:
                (system_dir / name).write_bytes(MARKER.encode())
            host = classify_host("win32", AMD64, system_dir)
            self.assertEqual(host, Host("windows_x64_detected", "missing"))
            result = inspect(self.stage, self.pin, self.model, host)
            self.assertEqual(result["findings"], ["host_runtime_missing"])
            self.assertIn("VCOMP140", json.dumps(result["next_steps"]))
        (system_dir / HOST_DLLS[-1]).write_bytes(MARKER.encode())
        states: tuple[tuple[Host, list[str], str], ...] = (
            (classify_host("win32", AMD64, system_dir), [], "checks_passed"),
            (classify_host("win32", None, None), ["host_unknown"], "action_required"),
            (
                classify_host("win32", AMD64, None),
                ["host_runtime_unknown"],
                "action_required",
            ),
            (
                classify_host("win32", 0xAA64, system_dir),
                ["host_unsupported"],
                "action_required",
            ),
            (
                classify_host("linux", None, None),
                ["host_unsupported"],
                "action_required",
            ),
        )
        for host, expected, verdict in states:
            with self.subTest(host=host):
                result = inspect(self.stage, self.pin, self.model, host)
                self.assertEqual(
                    (result["findings"], result["status"]), (expected, verdict)
                )
                self.assertNotIn(MARKER, json.dumps(result))

    def test_manifest_path_is_neither_read_nor_echoed(self) -> None:
        raw = self.sums.read_bytes() + f"{'f' * 64}  {MARKER}/receipt.json\n".encode()
        self.sums.write_bytes(raw)
        result = self.invoke(self.args(pin=sha256(raw).hexdigest()), guard=True)
        self.assertEqual((result.returncode, result.stderr), (1, b""))
        report = json.loads(result.stdout)
        self.assertEqual(report["checks"]["inventory"], "invalid")
        self.assertEqual(report["checks"]["external_model"], "not_checked")

    def test_tampered_model_descriptor_cannot_authorize_read(self) -> None:
        descriptor = self.stage / "MODEL-PIN.json"
        descriptor.write_bytes(b"X" + descriptor.read_bytes()[1:])
        protected = self.stage / "do-not-read.gguf"
        protected.write_bytes(self.model.read_bytes())
        model_arg = str(protected)
        result = self.invoke(self.args("--model", model_arg, model=False), guard=True)
        self.assertEqual((result.returncode, result.stderr), (1, b""))
        report = json.loads(result.stdout)
        self.assertEqual(report["checks"]["external_model"], "pin_unavailable")
        self.assertIn("payload_checksum_mismatch", report["findings"])

    def test_receipt_is_not_accepted_as_model_input(self) -> None:
        receipt = self.stage / "receipt.json"
        receipt.write_bytes(self.model.read_bytes())
        args = self.args("--model", str(receipt), model=False)
        result = self.invoke(args, guard=True)
        self.assertEqual((result.returncode, result.stderr), (1, b""))
        self.assertEqual(
            json.loads(result.stdout)["checks"]["external_model"], "unreadable"
        )


AUDIT = r"""
import os, runpy, sys

def deny(event, args):
    if event == 'open':
        path, _, flags = args
        if flags & (os.O_WRONLY | os.O_RDWR | os.O_CREAT | os.O_TRUNC | os.O_APPEND):
            raise AssertionError('write')
        if os.fsdecode(path).endswith(('prompt.txt', 'receipt.json', 'do-not-read.gguf')):
            raise AssertionError('unexpected read')
    if event.startswith('socket.') or event in ('subprocess.Popen', 'os.system', 'os.remove', 'os.rename', 'os.mkdir', 'os.rmdir', 'os.putenv', 'os.unsetenv'):
        raise AssertionError('side effect')

sys.argv = sys.argv[1:]
sys.addaudithook(deny)
runpy.run_path(sys.argv[0], run_name='__main__')
"""
