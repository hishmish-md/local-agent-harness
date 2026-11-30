from hashlib import sha256
from pathlib import Path
from unittest.mock import patch
import stat
import tempfile
import unittest
from zipfile import ZipFile, ZipInfo

from runner import (
    EXE,
    INVENTORY,
    Pin,
    Refused,
    create_workspace,
    digest,
    extract_verified,
    exchange,
)


def listing(rows):
    return "".join(
        f"{sha256(data).hexdigest()}  {name}\n" for name, data in rows
    ).encode()


class Intake(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name).resolve()
        self.zip = self.root / "fixture.zip"
        self.out = self.root / "new"
        self.entries = [(EXE, b"inert fixture"), ("runtime/README.txt", b"docs")]

    def archive(self, entries, raw=None):
        if raw is None:
            raw = listing(entries)
        with ZipFile(self.zip, "w") as z:
            z.writestr(INVENTORY, raw)
            for name, data in entries:
                z.writestr(name, data)
        return Pin(digest(self.zip), sha256(raw).hexdigest())

    def test_valid_archive_extracted_and_verified(self):
        pin = self.archive(self.entries)
        extract_verified(self.zip, pin, self.out)
        for name, value in self.entries:
            self.assertEqual((self.out / name).read_bytes(), value)

    def test_payload_corruption_is_rejected_before_target_exists(self):
        pin = self.archive(
            [(EXE, b"INERT fixture"), self.entries[1]], listing(self.entries)
        )
        with self.assertRaisesRegex(Refused, "^payload_digest$"):
            extract_verified(self.zip, pin, self.out)
        self.assertFalse(self.out.exists())

    def test_reject_unsafe_or_alias_paths(self):
        for name in (
            "../escape",
            "runtime/../../escape",
            "C:/escape",
            "runtime/CON.txt",
            "runtime/ok.txt.",
            "runtime/p:q",
            "runtime\\script",
            "Crew-Native.exe",
            "Runtime/extra.txt",
        ):
            with self.subTest(name=name):
                pin = self.archive([*self.entries, (name, b"x")])
                with self.assertRaisesRegex(Refused, "^unsafe_name$"):
                    extract_verified(self.zip, pin, self.out)
                self.assertFalse(self.out.exists())
        self.assertFalse((self.root / "escape").exists())

    def test_exact_inventory_and_archive_pins(self):
        pin = self.archive(self.entries)
        for wrong, message in (
            (Pin("0" * 64, pin.inventory), "archive_digest"),
            (Pin(pin.archive, "0" * 64), "inventory_digest"),
        ):
            with (
                self.subTest(message=message),
                self.assertRaisesRegex(Refused, "^" + message + "$"),
            ):
                extract_verified(self.zip, wrong, self.out)
        self.assertFalse(self.out.exists())
        pin = self.archive([*self.entries, ("extra.txt", b"x")], listing(self.entries))
        with self.assertRaisesRegex(Refused, "^inventory_members$"):
            extract_verified(self.zip, pin, self.out)
        self.assertFalse(self.out.exists())

    def test_activation_rename_failure_restores_prior_and_keeps_stage(self):
        active = self.root / "active"
        prior = self.root / "retained"
        stage = self.root / "stage"
        active.mkdir()
        stage.mkdir()
        (active / "file").write_bytes(b"first")
        (stage / "file").write_bytes(b"second")
        original = Path.rename

        def fail_second(source, destination):
            if source == stage:
                raise OSError("test-only rename failure")
            return original(source, destination)

        with patch.object(Path, "rename", fail_second), self.assertRaises(OSError):
            exchange(active, prior, stage)
        self.assertEqual((active / "file").read_bytes(), b"first")
        self.assertEqual((stage / "file").read_bytes(), b"second")
        self.assertFalse(prior.exists())

    def test_zip_link_rejected(self):
        link = ZipInfo("runtime/README.txt")
        link.create_system = 3
        link.external_attr = (stat.S_IFLNK | 0o777) << 16
        pin = self.archive(
            [self.entries[0], (link, b"/outside")], listing(self.entries)
        )
        with self.assertRaisesRegex(Refused, "^unsafe_member$"):
            extract_verified(self.zip, pin, self.out)
        self.assertFalse(self.out.exists())

    def test_preexisting_workspace_and_target_are_never_changed(self):
        self.out.mkdir()
        marker = self.out / "user.txt"
        marker.write_bytes(b"outside test ownership")
        pin = self.archive(self.entries)
        for operation in (
            lambda: create_workspace(self.out),
            lambda: extract_verified(self.zip, pin, self.out),
        ):
            with self.assertRaisesRegex(Refused, "^destination_exists$"):
                operation()
            self.assertEqual(list(self.out.iterdir()), [marker])
            self.assertEqual(marker.read_bytes(), b"outside test ownership")
        self.assertEqual(create_workspace(self.root / "fresh"), self.root / "fresh")
