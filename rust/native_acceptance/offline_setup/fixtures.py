"""Build inert evidence and byte samples for the six public cases."""

from copy import deepcopy
from dataclasses import dataclass
from hashlib import sha256
import json
from pathlib import Path
from typing import Any

SCENARIOS = ("fresh", "repair", "cancel", "tampered", "reboot_required", "uninstall")
CANDIDATE = b"inert one-file Setup sample v1"
TAMPERED = b"Inert one-file Setup sample v1"


def digest(blob: bytes) -> str:
    return sha256(blob).hexdigest()


def write_json(path: Path, obj: object) -> str:
    raw = (json.dumps(obj, indent=2, sort_keys=True) + "\n").encode()
    path.write_bytes(raw)
    return digest(raw)


@dataclass
class Fixture:
    root: Path
    plan: dict[str, Any]
    evidence: dict[str, Any]

    def arguments(self) -> list[str]:
        plan, evidence = self.root / "plan.json", self.root / "observations.json"
        pin = write_json(plan, self.plan)
        self.evidence["plan_sha256"] = pin
        observed_pin = write_json(evidence, self.evidence)
        args = [
            "--candidate",
            str(self.root / "candidate.inert"),
            "--candidate-sha256",
            digest(CANDIDATE),
            "--plan",
            str(plan),
            "--plan-sha256",
            pin,
            "--evidence",
            str(evidence),
            "--evidence-sha256",
            observed_pin,
            "--run-id",
            self.plan["run_id"],
            "--scenario",
            self.plan["scenario"],
        ]
        if self.plan["scenario"] == "tampered":
            args.extend(["--media", str(self.root / "tampered.inert")])
        return args


def build(root: Path, scenario: str) -> Fixture:
    root.mkdir()
    (root / "candidate.inert").write_bytes(CANDIDATE)
    (root / "tampered.inert").write_bytes(TAMPERED)
    app = digest(b"healthy native app; never run")
    expected = {
        "app": app,
        "runtime-1": digest(b"owned runtime"),
        "uninstaller": digest(b"owned uninstaller"),
    }
    damaged = {**expected, "runtime-1": digest(b"damaged runtime")}
    protected = {
        "shared_runtime": digest(b"existing shared runtime"),
        "user_data": digest(b"synthetic user data"),
    }
    clean = digest(b"clean scoped state")
    installed = digest(b"installed scoped state")
    bad = digest(b"damaged scoped state")
    pending = digest(b"pending scoped state")
    boot = "b" * 32
    run = digest(scenario.encode())[:32]
    media = digest(TAMPERED if scenario == "tampered" else CANDIDATE)
    plan: dict[str, Any] = {
        "schema_version": 1,
        "mode": "synthetic",
        "scenario": scenario,
        "run_id": run,
        "candidate_sha256": digest(CANDIDATE),
        "media_sha256": media,
        "owned": expected,
        "protected": protected,
        "clean_scope_sha256": clean,
        "installed_scope_sha256": installed,
        "repair_target": "runtime-1" if scenario == "repair" else None,
        "exit_code": {"cancel": 17, "tampered": None, "reboot_required": 19}.get(
            scenario, 0
        ),
    }
    before: dict[str, Any] = dict(
        order=1,
        boot_id=boot,
        owned={},
        protected=protected,
        registered=False,
        reboot_pending=False,
        scope_sha256=clean,
        launch=None,
    )
    after = deepcopy(before)
    after["order"] = 3
    if scenario in ("repair", "uninstall"):
        before.update(
            owned=damaged if scenario == "repair" else expected,
            registered=True,
            scope_sha256=bad if scenario == "repair" else installed,
        )
    if scenario in ("repair", "fresh"):
        after.update(owned=expected, registered=True, scope_sha256=installed)
    if scenario == "fresh":
        after["launch"] = {"exe_sha256": app, "window_observed": True}
    if scenario == "reboot_required":
        after.update(
            owned={"app": app},
            registered=True,
            scope_sha256=pending,
            reboot_pending=True,
        )
    process = dict(
        order=2,
        media_sha256=media,
        started=scenario != "tampered",
        exit_code=plan["exit_code"],
        image_sha256=None
        if scenario == "tampered"
        else expected["uninstaller"]
        if scenario == "uninstall"
        else media,
        result={
            "cancel": "cancelled",
            "tampered": "media_refused",
            "reboot_required": "reboot_required",
        }.get(scenario, "completed"),
        auto_reboot=False,
        media_gate="rejected_before_execution"
        if scenario == "tampered"
        else "matched_before_execution",
    )
    evidence: dict[str, Any] = dict(
        schema_version=1,
        mode="synthetic",
        scenario=scenario,
        run_id=run,
        plan_sha256="",
        before=deepcopy(before),
        process=process,
        after=deepcopy(after),
        isolation={
            "kind": "fixture",
            "network_disabled": None,
            "network_attempts": None,
            "trace_sha256": None,
        },
    )
    return Fixture(root, deepcopy(plan), evidence)
