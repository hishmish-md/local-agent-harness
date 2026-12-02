import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch
from zipfile import ZipFile

from rust.native_acceptance.offline_setup import verify as v
from rust.native_acceptance.release_inventory import inventory as inv
from rust.native_acceptance.setup_guest_evidence import collect
from rust.native_acceptance.sol_finish.repro import fixtures as f
from rust.native_acceptance.sol_finish.repro import verify as q
from rust.native_acceptance.sol_finish.repro.build import EXE, LOCK
from rust.native_acceptance.upgrade_compat.fixtures import AUDIT

MODULE = "rust.native_acceptance.sol_finish.repro.verify"


class CliTests(unittest.TestCase):
    def test_missing_independent_pins(self) -> None:
        r = subprocess.run(
            [sys.executable, "-B", "-m", MODULE], capture_output=True, check=False
        )
        self.assertEqual((r.returncode, r.stderr), (3, b""))
        self.assertEqual(json.loads(r.stdout)["verdict"], "not_evaluated")

    def test_self_test_passes_write_and_process_audit(self) -> None:
        r = subprocess.run(
            [sys.executable, "-B", "-c", AUDIT, MODULE, "--self-test"],
            capture_output=True,
            check=False,
        )
        self.assertEqual((r.returncode, r.stderr), (0, b""))
        result = json.loads(r.stdout)
        self.assertEqual(
            (
                result["positive_controls"],
                result["nondeterminism_controls"],
                result["refusal_controls"],
            ),
            (3, 1, 7),
        )


class Bundle:
    def __init__(self, root: Path) -> None:
        self.root = root
        self.plan = f.manifest()
        model = dict(
            repository="fixture/test-model",
            snapshot="1" * 40,
            file="fixture.gguf",
            bytes=99,
            sha256="e" * 64,
            contains_weights=False,
            verification_source="fixture",
        )
        self.files = {
            **{f"runtime/{name}": name.encode("ascii") for name in inv.DLLS},
            EXE: f.APP,
            inv.LICENSE: b"fixture license",
            inv.NOTICES: b"fixture notices",
            inv.MODEL: collect.encoded(model),
            "runtime/RELEASE.txt": b"fixture release",
            "START-HERE.txt": b"fixture guide",
            "runtime/crew_qat_adapter.dll": b"fixture adapter",
        }
        dll_pins = {path: f.digest(path.encode("ascii")) for path in inv.DLLS}
        self.blobs = {
            LOCK: b'version = 4\n[[package]]\nname = "crew-native"\nversion = "0.1.0"\n[[package]]\nname = "fixture-dep"\nversion = "1.2.3"\n',
            inv.STAGER: f'RUNTIME = {dll_pins!r}\nSOURCE_COMMIT = {f.SOURCE!r}\nRELEASE = "fixture-runtime"\nMODEL = {model!r}\n'.encode(
                "ascii"
            ),
            inv.ADAPTER: b"inert adapter source",
        }
        self.plan["lock_sha256"] = f.digest(self.blobs[LOCK])
        for path, raw in self.files.items():
            self.put(f"staged/{path}", raw)
        inventory_raw = "".join(
            f"{f.digest(raw)}  {path}\n" for path, raw in sorted(self.files.items())
        ).encode("ascii")
        self.plan["inventory_sha256"] = self.put("staged/SHA256SUMS", inventory_raw)
        self.entries = {**self.files, "SHA256SUMS": inventory_raw}
        self.plan["archive_sha256"] = self.zip(self.entries)
        with patch.object(inv, "blob", side_effect=self.blob):
            report = inv.inspect(
                root / "staged", f.SOURCE, str(self.plan["inventory_sha256"])
            )
        self.bill = f.sbom(q.packages(report, f.ADAPTER))
        self.plan["notices"] = self.bill["notices"]
        self.plan["sbom_sha256"] = self.doc("sbom.json", self.bill)
        self.args = argparse.Namespace(
            root=str(root),
            plan_sha256=self.doc("plan.json", self.plan),
            build_a_sha256=self.write_build("a", f.APP),
            build_b_sha256=self.write_build("b", f.APP),
            signer_report_sha256=self.doc(
                "signer-report.json", f.attestation(self.plan)
            ),
        )
        self.put("artifact.sig", f.SIGNATURE)

    def put(self, name: str, raw: bytes) -> str:
        target = self.root / name
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(raw)
        return f.digest(raw)

    def doc(self, name: str, value: object) -> str:
        return self.put(name, collect.encoded(value))

    def write_build(self, which: str, raw: bytes) -> str:
        self.put(f"build-{which}.exe", raw)
        return self.doc(f"build-{which}.json", f.receipt(self.plan, which * 32, raw))

    def zip(self, entries: dict[str, bytes]) -> str:
        path = self.root / "artifact.zip"
        with ZipFile(path, "w") as z:
            for name, raw in entries.items():
                z.writestr(name, raw)
        return f.digest(path.read_bytes())

    def blob(self, source: str, path: str) -> bytes:
        if source != f.SOURCE:
            raise AssertionError("source mismatch")
        return self.blobs[path]

    def check(self) -> tuple[int, dict[str, object]]:
        from rust.native_acceptance.offline_lifecycle.runner import tree

        before = tree(self.root)
        try:
            with patch.object(inv, "blob", side_effect=self.blob):
                return q.evaluate(self.args)
        finally:
            if tree(self.root) != before:
                raise AssertionError("evidence was modified")


class PackageTests(unittest.TestCase):
    def test_real_zip_and_stage_with_inert_bytes(self) -> None:
        with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as tmp:
            case = Bundle(Path(tmp))
            code, result = case.check()
            self.assertEqual(
                (code, result["verdict"]), (0, "package_evidence_consistent")
            )
            self.assertEqual(result["payload_members_checked"], len(case.files))
            self.assertIs(result["release_approved"], False)
            self.assertEqual(result["linked_components"], "not_attested")

    def test_build_mismatch_and_reused_capture(self) -> None:
        with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as tmp:
            case = Bundle(Path(tmp))
            case.args.build_b_sha256 = case.write_build(
                "b", b"different inert executable"
            )
            code, result = case.check()
            self.assertEqual(
                (code, result["verdict"], result["changed_files"]),
                (1, "nondeterministic_bytes", [EXE]),
            )
            b = case.root / "build-b.exe"
            b.unlink()
            b.hardlink_to(case.root / "build-a.exe")
            with self.assertRaisesRegex(v.Refusal, "^duplicate_build$"):
                case.check()

    def test_same_name_substitution_and_self_consistent_archive(self) -> None:
        with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as tmp:
            case = Bundle(Path(tmp))
            changed = case.zip({**case.entries, EXE: b"Z" + f.APP[1:]})
            updated = dict(case.plan, archive_sha256=changed)
            case.args.signer_report_sha256 = case.doc(
                "signer-report.json", f.attestation(updated)
            )
            with self.assertRaisesRegex(v.Refusal, "^signature_binding$"):
                case.check()
            case.doc("plan.json", updated)
            with self.assertRaisesRegex(v.Refusal, "^plan_digest$"):
                case.check()
            case.args.plan_sha256 = case.doc("plan.json", updated)
            with self.assertRaisesRegex(v.Refusal, "^archive_member_bytes$"):
                case.check()

    def test_re_pinned_sbom_omission_version_and_unsigned_refused(self) -> None:
        with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as tmp:
            case = Bundle(Path(tmp))
            for changed, reason in (
                (dict(case.bill, cargo_graph=f.DEPENDENCIES[:1]), "sbom_graph"),
                (
                    dict(
                        case.bill,
                        cargo_graph=[
                            f.DEPENDENCIES[0],
                            dict(f.DEPENDENCIES[1], version="2.0.0"),
                        ],
                    ),
                    "sbom_graph",
                ),
                (dict(case.bill, notices={}), "notice_membership"),
            ):
                case.plan["sbom_sha256"] = case.doc("sbom.json", changed)
                case.args.plan_sha256 = case.doc("plan.json", case.plan)
                with self.assertRaisesRegex(v.Refusal, f"^{reason}$"):
                    case.check()
            case.args.signer_report_sha256 = case.doc(
                "signer-report.json", dict(f.attestation(case.plan), status="unsigned")
            )
            with self.assertRaisesRegex(v.Refusal, "^unsigned_or_untrusted$"):
                case.check()
