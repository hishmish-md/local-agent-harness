"""Exercise the real collector and pinned v1 verifier with disposable inert files."""

from dataclasses import dataclass
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
import tempfile
from typing import Any

D = Path(__file__).resolve().parent
VERIFIER = D.parent / "offline_setup" / "verify.py"
MARKER = "INVENTED_PRIVATE_MARKER_17"
BOOT = "b" * 32
REGISTRATION = sha256(b"fixture registration observation").hexdigest()
SCENARIOS = ("fresh", "repair", "cancel", "tampered", "reboot_required", "uninstall")
EXPECTED = {
    "fresh": 0,
    "repair": 0,
    "cancel": 17,
    "tampered": None,
    "reboot_required": 19,
    "uninstall": 0,
}
# Action and outcome are supplied to a real child, independently of the plan.
DRIVER = """from pathlib import Path
import shutil, sys
root, action = Path(sys.argv[1]), sys.argv[2]
app, registration = root / 'owned', root / 'registered'
if action in ('fresh', 'repair', 'reboot_required'):
    app.mkdir(exist_ok=True)
    (app / 'app.inert').write_bytes(b'fixture app')
    if action != 'reboot_required':
        (app / 'remove.inert').write_bytes(Path(__file__).read_bytes())
    registration.touch()
if action == 'uninstall':
    shutil.rmtree(app)
    registration.unlink()
if action == 'reboot_required':
    (root / 'pending').touch()
if action == 'cancel':
    sys.exit(17)
if action == 'reboot_required':
    sys.exit(19)
"""


def sha(raw: bytes) -> str:
    return sha256(raw).hexdigest()


def pack(obj: object) -> bytes:
    return (json.dumps(obj, sort_keys=True, separators=(",", ":")) + "\n").encode()


def write(path: Path, obj: object) -> str:
    raw = pack(obj)
    path.write_bytes(raw)
    return sha(raw)


def run(program: Path, *args: str) -> subprocess.CompletedProcess[bytes]:
    out = subprocess.run(
        [sys.executable, "-I", "-B", str(program), *args],
        capture_output=True,
        timeout=20,
        check=False,
    )
    if MARKER.encode() in out.stdout + out.stderr:
        raise RuntimeError("fixture privacy check failed")
    return out


@dataclass
class Case:
    root: Path
    scenario: str
    candidate: Path
    candidate_pin: str
    plan: Path
    plan_pin: str
    layout: Path
    layout_pin: str
    case_id: str
    run_id: str

    def common(self) -> list[str]:
        args = [
            "--candidate",
            str(self.candidate),
            "--candidate-sha256",
            self.candidate_pin,
            "--plan",
            str(self.plan),
            "--plan-sha256",
            self.plan_pin,
            "--scenario",
            self.scenario,
            "--run-id",
            self.run_id,
        ]
        if self.scenario == "tampered":
            args += ["--media", str(self.root / "altered.inert")]
        return args

    def collector(self, phase: str, *, reboot: bool = False) -> list[str]:
        registered = (self.root / "registered").is_file()
        facts = self.root / (phase + "-facts.json")
        pin = write(
            facts,
            dict(
                case_id=self.case_id,
                run_id=self.run_id,
                phase=phase,
                boot_id=("c" * 32 if reboot else BOOT),
                registered=registered,
                registration_sha256=REGISTRATION if registered else None,
                reboot_pending=(self.root / "pending").is_file(),
            ),
        )
        return [
            phase,
            *self.common(),
            "--root",
            str(self.root),
            "--case-id",
            self.case_id,
            "--layout",
            str(self.layout),
            "--layout-sha256",
            self.layout_pin,
            "--facts",
            str(facts),
            "--facts-sha256",
            pin,
        ]

    def begin(self) -> subprocess.CompletedProcess[bytes]:
        out = run(D / "collect.py", *self.collector("begin"))
        if out.returncode == 0:
            self.before.write_bytes(out.stdout)
        return out

    @property
    def before(self) -> Path:
        return self.root / "before.json"

    def action(self) -> dict[str, Any]:
        if self.scenario == "tampered":
            # Compare actual modified bytes against the trusted original before launch.
            if sha((self.root / "altered.inert").read_bytes()) == self.candidate_pin:
                raise RuntimeError("tamper control was not altered")
            image, code = None, None
        else:
            executable = (
                self.root / "owned/remove.inert"
                if self.scenario == "uninstall"
                else self.candidate
            )
            image = sha(executable.read_bytes())
            # The fixture media and uninstaller are the actual Python script
            # passed to the interpreter; no executable or installer is used.
            child = run(executable, str(self.root), self.scenario)
            code = child.returncode
        stage = {
            "cancel": "onboarding_cancelled",
            "tampered": "preflight_refused",
            "reboot_required": "reboot_requested",
        }.get(self.scenario, "completed")
        return dict(
            case_id=self.case_id,
            run_id=self.run_id,
            before_sha256=sha(self.before.read_bytes()),
            stage=stage,
            image_sha256=image,
            exit_code=code,
            elevation_witness="not_observed",
            reboot_requested=(self.root / "pending").is_file(),
            auto_reboot=False,
            network_disabled=None,
            network_attempts=None,
            trace_sha256=None,
            launch={
                "exe_sha256": sha((self.root / "owned/app.inert").read_bytes()),
                "window_observed": True,
            }
            if self.scenario == "fresh"
            else None,
        )

    def finish(
        self, event: dict[str, Any], *, reboot: bool = False, with_before: bool = True
    ) -> subprocess.CompletedProcess[bytes]:
        path = self.root / "event.json"
        pin = write(path, event)
        args = self.collector("finish", reboot=reboot) + [
            "--event",
            str(path),
            "--event-sha256",
            pin,
        ]
        if with_before:
            args += [
                "--before",
                str(self.before),
                "--before-sha256",
                sha(self.before.read_bytes()),
            ]
        return run(D / "collect.py", *args)

    def verify(self, evidence: bytes) -> subprocess.CompletedProcess[bytes]:
        path = self.root / "evidence.json"
        path.write_bytes(evidence)
        return run(
            VERIFIER,
            *self.common(),
            "--evidence",
            str(path),
            "--evidence-sha256",
            sha(evidence),
        )


def build(root: Path, scenario: str) -> Case:
    root.mkdir()
    candidate = root / "fixture_setup.py"
    driver = DRIVER.encode()
    candidate.write_bytes(driver)
    image = sha(driver)
    altered = driver + b"\n# altered"
    (root / "altered.inert").write_bytes(altered)
    sentinel_a, sentinel_b = (
        b"shared runtime " + MARKER.encode(),
        b"user data " + MARKER.encode(),
    )
    (root / "shared.inert").write_bytes(sentinel_a)
    (root / "user.inert").write_bytes(sentinel_b)
    app_hash = sha(b"fixture app")
    layout = root / "layout.json"
    layout_pin = write(
        layout,
        dict(
            owned={"app": "owned/app.inert", "uninstaller": "owned/remove.inert"},
            protected={"shared_runtime": "shared.inert", "user_data": "user.inert"},
            watch=["owned"],
        ),
    )
    clean = sha(pack([[[[".", "absent", None]]], False, None]))
    healthy = sha(
        pack(
            [
                [
                    [
                        [".", "dir", None],
                        ["app.inert", "file", app_hash],
                        ["remove.inert", "file", image],
                    ]
                ],
                True,
                REGISTRATION,
            ]
        )
    )
    plan = root / "plan.json"
    case_id, run_id = (sha((tag + root.name).encode())[:32] for tag in ("case", "run"))
    plan_pin = write(
        plan,
        dict(
            schema_version=1,
            mode="synthetic",
            scenario=scenario,
            run_id=run_id,
            candidate_sha256=image,
            media_sha256=sha(altered) if scenario == "tampered" else image,
            owned={"app": app_hash, "uninstaller": image},
            protected={"shared_runtime": sha(sentinel_a), "user_data": sha(sentinel_b)},
            clean_scope_sha256=clean,
            installed_scope_sha256=healthy,
            repair_target="app" if scenario == "repair" else None,
            exit_code=EXPECTED[scenario],
        ),
    )
    if scenario in ("repair", "uninstall"):
        seeded = run(candidate, str(root), "fresh")
        if seeded.returncode:
            raise RuntimeError("fixture seed failed")
        if scenario == "repair":
            (root / "owned/app.inert").write_bytes(b"damaged")
    return Case(
        root,
        scenario,
        candidate,
        image,
        plan,
        plan_pin,
        layout,
        layout_pin,
        case_id,
        run_id,
    )


def main() -> int:
    results = []
    with tempfile.TemporaryDirectory(prefix=MARKER) as tmp:
        for scenario in SCENARIOS:
            case = build(Path(tmp) / scenario, scenario)
            before = case.begin()
            if before.returncode:
                return 2
            event = case.action()
            after = case.finish(event)
            if after.returncode:
                return 2
            verdict = case.verify(after.stdout)
            if verdict.returncode:
                return 2
            results.append(
                dict(
                    scenario=scenario,
                    begin=before.returncode,
                    finish=after.returncode,
                    child_exit=event["exit_code"],
                    verifier=verdict.returncode,
                    verdict=json.loads(verdict.stdout)["verdict"],
                )
            )
    sys.stdout.buffer.write(
        pack(dict(mode="synthetic", private_cases_evaluated=0, cases=results))
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
