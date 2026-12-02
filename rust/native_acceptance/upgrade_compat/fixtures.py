"""Disposable inert bytes for upgrade/repair; never runs an installer."""

from __future__ import annotations

from hashlib import sha256
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from uuid import uuid4

from ..offline_lifecycle import runner as inventories

MODULE = "rust.native_acceptance.upgrade_compat.verify"
EXE = inventories.EXE
OLD = "extras/obsolete.txt"
NEW = "extras/new.txt"
OTHER = "preferences/unrelated.txt"
PRIOR = {EXE: b"inert previous app", OLD: b"old owned tool"}
TARGET = {EXE: b"inert current app", NEW: b"new owned tool"}
CASES = {
    "good": (0, 0, 0, "observations_consistent"),
    "leftover": (0, 2, None, "obsolete_owned_present"),
    "resurrected": (0, 0, 2, "obsolete_owned_present"),
    "changed_user_data": (0, 0, 2, "protected_changed"),
    "lost_shared_runtime": (0, 0, 2, "protected_changed"),
    "unrelated_changed": (0, 0, 2, "unrelated_changed"),
    "unrelated_added": (0, 0, 2, "unrelated_changed"),
    "unrepaired": (0, 0, 2, "target_owned_mismatch"),
    "undamaged": (0, 2, None, "repair_damage_unproven"),
    "downgrade": (2, None, None, "version_not_upgrade"),
    "same_version": (2, None, None, "version_not_upgrade"),
    "same_name_different_product": (2, None, None, "product_mismatch"),
    "missing_product": (2, None, None, "product_unproven"),
    "mixed_run": (0, 0, 2, "run_binding"),
    "stale_boot": (0, 0, 2, "boot_binding"),
    "reboot_pending": (0, 0, 2, "reboot_pending"),
}


def pack(value: object) -> bytes:
    return (
        json.dumps(value, ensure_ascii=True, sort_keys=True, separators=(",", ":"))
        + "\n"
    ).encode("ascii")


def hash_bytes(raw: bytes) -> str:
    return sha256(raw).hexdigest()


def write(path: Path, data: bytes) -> str:
    path.write_bytes(data)
    return hash_bytes(data)


def put(root: Path, name: str, data: bytes) -> None:
    path = root / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)


def inventory(files: dict[str, bytes]) -> bytes:
    return "".join(
        f"{hash_bytes(data)}  {name}\n" for name, data in sorted(files.items())
    ).encode("ascii")


class Fixture:
    def __init__(self, root: Path) -> None:
        root.mkdir(exist_ok=False)
        self.root = root
        self.installed = root / "installed"
        self.installed.mkdir()
        self.sentinels = {kind: root / kind for kind in ("user_data", "shared_runtime")}
        for key, path in self.sentinels.items():
            write(path, ("invented protected " + key).encode("ascii"))
        for name, data in PRIOR.items():
            put(self.installed, name, data)
        put(self.installed, OTHER, b"unrelated saved data")
        self.case, self.upgrade, self.repair, self.scope, self.boot, self.product = (
            uuid4().hex for _ in range(6)
        )
        self.prior: dict[str, object] = self.package("prior", "1.9.0", PRIOR)
        self.target: dict[str, object] = self.package("target", "1.10.0", TARGET)
        self.plan: dict[str, object] = {
            "schema_version": 1,
            "mode": "synthetic",
            "case_id": self.case,
            "upgrade_run_id": self.upgrade,
            "repair_run_id": self.repair,
            "scope_id": self.scope,
            "prior": self.prior,
            "target": self.target,
            "repair_file": EXE,
            "protected": self.protected(),
            "upgrade_exit": 0,
            "repair_exit": 0,
        }
        self.last: dict[str, object] = {}

    def package(
        self, kind: str, version: str, files: dict[str, bytes]
    ) -> dict[str, object]:
        # Inert media distinguishes the two approved byte identities; no EXE media is run.
        return {
            "product_id": self.product,
            "version": version,
            "media_sha256": write(
                self.root / (kind + ".sample"),
                ("inert same display name " + version).encode("ascii"),
            ),
            "inventory_sha256": write(self.root / (kind + ".sums"), inventory(files)),
        }

    def protected(self) -> dict[str, str | None]:
        return {
            kind: inventories.digest(path) if path.is_file() else None
            for kind, path in self.sentinels.items()
        }

    def state(self, role: dict[str, object], run: str, order: int) -> dict[str, object]:
        return {
            "case_id": self.case,
            "run_id": run,
            "order": order,
            "boot_id": self.boot,
            "scope_id": self.scope,
            "product_id": role["product_id"],
            "version": role["version"],
            "reboot_pending": False,
            "files": inventories.tree(self.installed),
            "protected": self.protected(),
        }

    def event(self, run: str, order: int) -> dict[str, object]:
        return {
            "case_id": self.case,
            "run_id": run,
            "order": order,
            "image_sha256": self.target["media_sha256"],
            "exit_code": 0,
            "completed": True,
            "reboot_pending": False,
        }

    def cli(
        self, command: str, *, audit: bool = False, extra: tuple[str, ...] = ()
    ) -> subprocess.CompletedProcess[bytes]:
        if audit:
            prefix = [sys.executable, "-B", "-c", AUDIT, MODULE]
        else:
            prefix = [sys.executable, "-B", "-m", MODULE]
        args = [
            *prefix,
            command,
            "--plan",
            str(self.root / "plan.json"),
            "--plan-sha256",
            self.plan_pin,
            "--case-id",
            self.case,
            "--prior-media",
            str(self.root / "prior.sample"),
            "--target-media",
            str(self.root / "target.sample"),
            "--prior-inventory",
            str(self.root / "prior.sums"),
            "--target-inventory",
            str(self.root / "target.sums"),
            "--before",
            str(self.root / "before.json"),
            "--before-sha256",
            self.before_pin,
        ]
        if command != "preflight":
            args += [
                "--repair-checkpoint",
                str(self.root / "checkpoint.json"),
                "--repair-checkpoint-sha256",
                self.checkpoint_pin,
            ]
        if command == "verify":
            args += [
                "--receipt",
                str(self.root / "receipt.json"),
                "--receipt-sha256",
                self.last_pin,
            ]
        return subprocess.run(
            [*args, *extra], capture_output=True, check=False, timeout=30
        )

    def journey(self, case: str) -> tuple[int, int | None, int | None, str]:
        if case in ("downgrade", "same_version"):
            self.target["version"] = (
                "1.8.0" if case == "downgrade" else self.prior["version"]
            )
        if case in ("same_name_different_product", "missing_product"):
            self.target["product_id"] = (
                uuid4().hex if case == "same_name_different_product" else None
            )
        self.plan_pin = write(self.root / "plan.json", pack(self.plan))
        header = {
            "schema_version": 1,
            "mode": "synthetic",
            "plan_sha256": self.plan_pin,
        }
        self.before_pin = write(
            self.root / "before.json",
            pack({**header, "state": self.state(self.prior, self.upgrade, 1)}),
        )
        header["before_sha256"] = self.before_pin
        return self.initial_refusal_or_upgrade(case, header)

    def initial_refusal_or_upgrade(
        self, case: str, header: dict[str, object]
    ) -> tuple[int, int | None, int | None, str]:
        before = inventories.tree(self.root)
        preflight = self.cli("preflight", audit=True)
        if preflight.returncode:
            if inventories.tree(self.root) != before or preflight.stderr:
                raise AssertionError(
                    "preflight refusal changed bytes or emitted diagnostics"
                )
            # No synthetic action was attempted; remaining stages are gated.
            return preflight.returncode, None, None, reason(preflight)
        for name, data in TARGET.items():
            put(self.installed, name, data)
        if case != "leftover":
            (self.installed / OLD).unlink()
        upgraded = self.state(self.target, self.upgrade, 3)
        if case != "undamaged":
            put(self.installed, EXE, b"deliberately damaged fixture")
        self.checkpoint_pin = write(
            self.root / "checkpoint.json",
            pack(
                {
                    **header,
                    "upgrade": self.event(self.upgrade, 2),
                    "after_upgrade": upgraded,
                    "before_repair": self.state(self.target, self.repair, 4),
                }
            ),
        )
        before = inventories.tree(self.root)
        gate = self.cli("preflight-repair", audit=True)
        if gate.returncode:
            if inventories.tree(self.root) != before or gate.stderr:
                raise AssertionError(
                    "repair gate refusal changed bytes or emitted diagnostics"
                )
            return preflight.returncode, gate.returncode, None, reason(gate)
        if case != "unrepaired":
            put(self.installed, EXE, TARGET[EXE])
        if case == "resurrected":
            put(self.installed, OLD, PRIOR[OLD])
        if case == "changed_user_data":
            write(self.sentinels["user_data"], b"corrupted invented user data")
        if case == "lost_shared_runtime":
            self.sentinels["shared_runtime"].unlink()
        if case == "unrelated_changed":
            put(self.installed, OTHER, b"changed unrelated profile")
        if case == "unrelated_added":
            put(self.installed, "unrelated-added.txt", b"unexpected extra")
        final = self.state(self.target, self.repair, 6)
        if case == "mixed_run":
            final["run_id"] = self.upgrade
        if case == "stale_boot":
            final["boot_id"] = uuid4().hex
        if case == "reboot_pending":
            final["reboot_pending"] = True
        self.last = {
            **header,
            "repair_checkpoint_sha256": self.checkpoint_pin,
            "repair": self.event(self.repair, 5),
            "after_repair": final,
            "isolation": {
                "kind": "fixture",
                "network_disabled": None,
                "trace_sha256": None,
            },
        }
        self.last_pin = write(self.root / "receipt.json", pack(self.last))
        before = inventories.tree(self.root)
        verify = self.cli("verify", audit=True)
        if inventories.tree(self.root) != before or verify.stderr:
            raise AssertionError("verification changed bytes or emitted diagnostics")
        return preflight.returncode, gate.returncode, verify.returncode, reason(verify)


def reason(result: subprocess.CompletedProcess[bytes]) -> str:
    if result.stderr:
        raise AssertionError("unexpected diagnostics")
    parsed = json.loads(result.stdout)
    value = parsed.get("reason", parsed["verdict"])
    assert isinstance(value, str)
    return value


AUDIT = r"""
import os, runpy, sys

def guard(event, args):
    if event == 'open':
        flags = args[2]
        denied = os.O_WRONLY | os.O_RDWR | os.O_CREAT | os.O_TRUNC | os.O_APPEND
        if flags & denied:
            raise RuntimeError('verifier attempted a write')
    if event in ('os.remove', 'os.rmdir', 'os.mkdir', 'os.rename', 'os.link', 'os.symlink',
                 'os.chmod', 'os.truncate', 'os.utime', 'socket.__new__', 'subprocess.Popen'):
        raise RuntimeError('verifier attempted a side effect')

sys.addaudithook(guard)
module = sys.argv.pop(1)
runpy.run_module(module, run_name='__main__', alter_sys=True)
"""


def main() -> int:
    # Use the runtime's designated scratch via TMPDIR (not an arbitrary user path).
    with tempfile.TemporaryDirectory(
        prefix="upgrade-compat-", dir=os.environ.get("TMPDIR")
    ) as scratch:
        observed = {name: Fixture(Path(scratch) / name).journey(name) for name in CASES}
    print(
        json.dumps(
            {
                "mode": "synthetic",
                "process_events": "invented",
                "private_installer_cases_evaluated": 0,
                "cases": observed,
            },
            sort_keys=True,
        )
    )
    return int(observed != CASES)


if __name__ == "__main__":
    raise SystemExit(main())
