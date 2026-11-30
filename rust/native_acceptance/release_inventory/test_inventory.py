from hashlib import sha256
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

CLI = Path(__file__).with_name("inventory.py")
DLLS = ("llama.dll", "ggml.dll", "ggml-base.dll", "ggml-cpu-x64.dll")
MODEL = {
    "repository": "fixture/test-model",
    "snapshot": "a" * 40,
    "file": "external.gguf",
    "bytes": 99,
    "sha256": "b" * 64,
    "contains_weights": False,
    "verification_source": "test fixture",
}


class InventoryTests(unittest.TestCase):
    def setUp(self) -> None:
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.stage = self.root / "stage"
        (self.stage / "runtime").mkdir(parents=True)
        self.files = {
            **{f"runtime/{name}": name.encode() for name in DLLS},
            "crew-native.exe": b"synthetic app",
            "runtime/crew_qat_adapter.dll": b"synthetic adapter",
            "runtime/LICENSE-llama.cpp.txt": b"synthetic terms",
            "runtime/THIRD_PARTY_LICENSES.txt": b"synthetic notices",
            "runtime/RELEASE.txt": b"synthetic release",
            "START-HERE.txt": b"synthetic guide",
            "MODEL-PIN.json": json.dumps(MODEL).encode(),
        }
        for path, data in self.files.items():
            (self.stage / path).write_bytes(data)
        self.pin = self.reindex()
        self.source = self.root / "source"
        (self.source / "rust/app/native").mkdir(parents=True)
        constants = {name: sha256(name.encode()).hexdigest() for name in DLLS}
        (self.source / "rust/stage_qat.py").write_text(
            f"RUNTIME = {constants!r}\nSOURCE_COMMIT = {'c' * 40!r}\n"
            f"RELEASE = 'fixture-release'\nMODEL = {MODEL!r}\n"
            "raise AssertionError('source must never be executed')\n",
            encoding="utf-8",
        )
        (self.source / "rust/app/Cargo.lock").write_text(
            'version = 4\n[[package]]\nname = "crew-native"\nversion = "0.1.0"\n'
            '[[package]]\nname = "example-crate"\nversion = "1.2.3"\n'
            f'source = "registry+https://github.com/rust-lang/crates.io-index"\nchecksum = "{"d" * 64}"\n',
            encoding="utf-8",
        )
        (self.source / "rust/app/native/qat_adapter.cpp").write_bytes(b"fixture source")
        self.git("init", "-q")
        self.git("add", "rust")
        self.git(
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--no-verify",
            "-qm",
            "fixture",
        )
        self.rev = self.git("rev-parse", "HEAD").decode().strip()

    def git(self, *args: str) -> bytes:
        return subprocess.check_output(
            ["git", "-C", str(self.source), *args],
            stderr=subprocess.PIPE,
        )

    def reindex(self) -> str:
        listing = b"".join(
            f"{sha256(data).hexdigest()}  {path}\n".encode()
            for path, data in sorted(self.files.items())
        )
        (self.stage / "SHA256SUMS").write_bytes(listing)
        return sha256(listing).hexdigest()

    def run_cli(
        self, fmt: str = "json", rev: str | None = None
    ) -> subprocess.CompletedProcess[bytes]:
        return subprocess.run(
            [
                sys.executable,
                "-B",
                str(CLI),
                "--candidate",
                str(self.stage),
                "--source-revision",
                rev or self.rev,
                "--inventory-sha256",
                self.pin,
                "--format",
                fmt,
            ],
            cwd=self.source,
            capture_output=True,
            check=False,
        )

    def refusal(self, code: str) -> None:
        result = self.run_cli()
        self.assertEqual(
            (result.returncode, result.stdout, result.stderr),
            (2, b"", f"Inventory refused: {code}.\n".encode()),
        )

    def test_verified_inventory_and_index(self) -> None:
        result = self.run_cli()
        self.assertEqual((result.returncode, result.stderr), (0, b""))
        data = json.loads(result.stdout)
        self.assertEqual(data["inventory_sha256"], self.pin)
        self.assertEqual(data["source_revision"], self.rev)
        self.assertEqual(data["redistribution_clearance"], "not_assessed")
        self.assertEqual({c["path"] for c in data["payload"]}, set(self.files))
        for row in data["payload"]:
            expected = self.files[row["path"]]
            self.assertEqual(
                (row["bytes"], row["sha256"]),
                (len(expected), sha256(expected).hexdigest()),
            )
        self.assertEqual(data["external_model"]["file"], "external.gguf")
        self.assertIs(data["external_model"]["shipped"], False)
        self.assertEqual(data["cargo_lock"]["packages"][1]["version"], "1.2.3")
        index = self.run_cli("notices")
        self.assertEqual((index.returncode, index.stderr), (0, b""))
        self.assertIn(b"runtime/THIRD_PARTY_LICENSES.txt", index.stdout)
        self.assertIn(b"external.gguf", index.stdout)
        self.assertIn(b"not assessed", index.stdout)
        self.assertNotIn(os.fsencode(self.root), result.stdout + index.stdout)
        self.assertEqual(result.stdout, self.run_cli().stdout)

    def test_missing_refused(self) -> None:
        (self.stage / "runtime/THIRD_PARTY_LICENSES.txt").unlink()
        self.refusal("missing_payload")

    def test_unlisted_extra_refused(self) -> None:
        (self.stage / "runtime/private-marker.txt").write_bytes(b"synthetic")
        self.refusal("unexpected_payload")

    def test_hard_link_refused_even_with_matching_bytes(self) -> None:
        existing = self.root / "outside.exe"
        existing.write_bytes(self.files["crew-native.exe"])
        destination = self.stage / "crew-native.exe"
        destination.unlink()
        destination.hardlink_to(existing)
        self.refusal("unsafe_path")

    def test_only_committed_lock_is_used(self) -> None:
        (self.source / "rust/app/Cargo.lock").write_bytes(b"not the committed lock")
        result = self.run_cli()
        self.assertEqual((result.returncode, result.stderr), (0, b""))
        self.assertEqual(
            json.loads(result.stdout)["cargo_lock"]["packages"][0]["version"], "0.1.0"
        )

    def test_extra_even_if_reindexed(self) -> None:
        self.files["extra.gguf"] = b"invented bundled model"
        (self.stage / "extra.gguf").write_bytes(self.files["extra.gguf"])
        self.pin = self.reindex()
        self.refusal("unexpected_payload")

    def test_app_substitution_detected(self) -> None:
        (self.stage / "crew-native.exe").write_bytes(b"substituted!")
        self.refusal("payload_digest")

    def test_app_reindex_still_needs_original_pin(self) -> None:
        self.files["crew-native.exe"] = b"substituted!"
        (self.stage / "crew-native.exe").write_bytes(self.files["crew-native.exe"])
        self.reindex()
        self.refusal("inventory_digest")

    def test_runtime_substitution_even_with_reindex_and_new_pin(self) -> None:
        path = "runtime/llama.dll"
        self.files[path] = b"different bytes"
        (self.stage / path).write_bytes(self.files[path])
        self.pin = self.reindex()
        self.refusal("runtime_pin")

    def test_model_boolean_not_integer(self) -> None:
        inspected = dict(MODEL)
        inspected["contains_weights"] = 0
        self.files["MODEL-PIN.json"] = json.dumps(inspected).encode()
        (self.stage / "MODEL-PIN.json").write_bytes(self.files["MODEL-PIN.json"])
        self.pin = self.reindex()
        self.refusal("model_pin")

    def test_malformed_manifest_refused(self) -> None:
        path = self.stage / "SHA256SUMS"
        listing = path.read_bytes()
        path.write_bytes(listing + listing.splitlines()[0] + b"\n")
        self.pin = sha256(path.read_bytes()).hexdigest()
        self.refusal("inventory_format")

    def test_refuse_unpinned_revision(self) -> None:
        result = self.run_cli(rev="HEAD")
        self.assertEqual(
            (result.returncode, result.stdout, result.stderr),
            (2, b"", b"Inventory refused: bad_pin.\n"),
        )


if __name__ == "__main__":
    unittest.main()
