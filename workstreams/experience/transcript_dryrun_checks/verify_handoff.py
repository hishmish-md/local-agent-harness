"""Developer-only check of the two CLIs in a relocated, minimal bundle."""

from dataclasses import asdict, dataclass
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory

_EXPERIENCE = Path("workstreams/experience")
_CHECKS = _EXPERIENCE / "transcript_dryrun_checks"
_MODULES = (
    _EXPERIENCE / "runtime_receipt_projection/projection.py",
    _EXPERIENCE / "receipt_replay_demo/cli.py",
    _EXPERIENCE / "run_receipt_transcript/transcript.py",
    _CHECKS / "__main__.py",
    _CHECKS / "validate.py",
    _CHECKS / "reconcile.py",
    _CHECKS / "reconcile_cli.py",
)
_VALIDATE = "workstreams.experience.transcript_dryrun_checks"
_RECONCILE = f"{_VALIDATE}.reconcile_cli"
_FIXED_CASES = (
    (_VALIDATE, "valid", 0, "Transcript schema valid.\n"),
    (_VALIDATE, "invalid", 2, "Transcript validation refused.\n"),
    (_RECONCILE, "valid", 0, "Transcript consistent.\n"),
    (_RECONCILE, "ambiguous", 0, "Transcript permitted; evidence incomplete.\n"),
    (_RECONCILE, "inconsistent", 2, "Transcript reconciliation refused.\n"),
)
_PROVENANCE = """
import importlib, json, os, sys
from pathlib import Path
assert 'PYTHONPATH' not in os.environ
print(json.dumps([str(Path(importlib.import_module(name).__file__).resolve()) for name in sys.argv[1:]]))
"""


@dataclass(frozen=True)
class Observation:
    command: tuple[str, ...]
    cwd: str
    exit: int
    stdout: str
    stderr: str


def _probe(cwd: Path, *args: str) -> Observation:
    environment = {
        key: value for key, value in os.environ.items() if key.upper() != "PYTHONPATH"
    }
    command = (sys.executable, "-B", *args)
    child = subprocess.run(
        command,
        cwd=cwd,
        env=environment,
        capture_output=True,
        text=True,
        encoding="utf-8",
        check=False,
        timeout=30,
    )
    return Observation(command, str(cwd), child.returncode, child.stdout, child.stderr)


def _copy_modules(source: Path, target: Path, *, omit_validator: bool = False) -> None:
    for relative in _MODULES:
        if omit_validator and relative.name == "validate.py":
            continue
        path = target / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source / relative, path)


def verify_handoff(source: Path, destination: Path) -> dict[str, object]:
    """Move a new staging copy out of the checkout, then exercise the real commands."""
    source = source.resolve(strict=True)
    destination = destination.resolve()
    if destination.is_relative_to(source):
        raise ValueError("destination is inside checkout")
    destination.mkdir(exist_ok=False)
    bundle = destination / "bundle"
    with TemporaryDirectory(prefix=".handoff-stage-", dir=source / _CHECKS) as staging:
        payload = Path(staging) / "payload"
        _copy_modules(source, payload)
        payload.rename(bundle)

    modules = tuple(".".join(relative.with_suffix("").parts) for relative in _MODULES)
    provenance = _probe(bundle, "-c", _PROVENANCE, *modules)
    origins = [str((bundle / relative).resolve()) for relative in _MODULES]
    if (
        provenance.exit != 0
        or provenance.stderr
        or json.loads(provenance.stdout) != origins
    ):
        raise RuntimeError("relocated import check failed")

    observations = []
    for module, case, exit_code, stdout in _FIXED_CASES:
        observed = _probe(bundle, "-m", module, "--demo", case)
        if (observed.exit, observed.stdout, observed.stderr) != (exit_code, stdout, ""):
            raise RuntimeError("relocated CLI check failed")
        observations.append(
            {
                "expected": {"exit": exit_code, "stdout": stdout, "stderr": ""},
                "actual": asdict(observed),
            }
        )

    missing = destination / "missing-dependency-control"
    _copy_modules(bundle, missing, omit_validator=True)
    observed = _probe(missing, "-m", _VALIDATE, "--demo", "invalid")
    expected_error = f"ModuleNotFoundError: No module named '{_VALIDATE}.validate'"
    if (
        observed.exit != 1
        or observed.stdout
        or not observed.stderr.rstrip().endswith(expected_error)
    ):
        raise RuntimeError("missing-dependency control failed")
    return {
        "bundle": str(bundle),
        "pythonpath_cleared": True,
        "imports": origins,
        "observations": observations,
        "missing_dependency": {
            "expected": {"exit": 1, "stdout": "", "stderr_suffix": expected_error},
            "actual": asdict(observed),
        },
    }


def main() -> int:
    if len(sys.argv) != 2:
        print("Transcript handoff verification refused.")
        return 2
    try:
        result = verify_handoff(Path(__file__).resolve().parents[3], Path(sys.argv[1]))
    except (OSError, ValueError, RuntimeError, subprocess.SubprocessError):
        print("Transcript handoff verification refused.")
        return 2
    print(json.dumps(result, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
