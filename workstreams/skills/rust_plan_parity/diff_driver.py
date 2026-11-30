"""Offline Python-vs-Rust differential parity driver for NEON-RUST-PLAN-PARITY-04."""

from __future__ import annotations

import copy
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
from typing import Any

_DIR = Path(__file__).resolve().parent
if str(_DIR) not in sys.path:
    sys.path.insert(0, str(_DIR))

import generate_golden_fixtures as golden  # noqa: E402

_MANIFEST = _DIR / "Cargo.toml"
_GOLDEN_PATH = _DIR / "fixtures" / "golden_fixtures_v1.json"


def compare_case_outputs(
    case_id: str,
    py_out: dict[str, Any],
    rs_out: dict[str, Any],
    forbidden: list[str],
) -> list[str]:
    """Compare full ordered Python vs Rust outputs, exit codes, and no-echo rules."""
    errs: list[str] = []
    for field in ("preview_exit", "contract_exit", "preview_text"):
        if py_out[field] != rs_out[field]:
            errs.append(f"{case_id}: {field} mismatch")
    for field in ("preview_card", "controller_input"):
        py_s = json.dumps(py_out[field], indent=2, sort_keys=False)
        rs_s = json.dumps(rs_out[field], indent=2, sort_keys=False)
        if py_s != rs_s:
            errs.append(f"{case_id}: {field} ordered output mismatch")
    blob = (
        json.dumps(rs_out["preview_card"])
        + rs_out["preview_text"]
        + json.dumps(rs_out["controller_input"])
    )
    for marker in forbidden:
        if marker in blob:
            errs.append(f"{case_id}: leaked forbidden marker")
    k_doc = rs_out["controller_input"]
    if (
        k_doc.get("simulated") is not True
        or k_doc.get("executed") is not False
        or k_doc.get("execution_triggered") is not False
        or k_doc.get("live_action_authorized") is not False
    ):
        errs.append(f"{case_id}: non-execution invariant violated")
    if rs_out["contract_exit"] != 0 and (
        k_doc.get("controller_eligible") is not False or k_doc.get("steps") != []
    ):
        errs.append(f"{case_id}: refused output admitted steps or eligibility")
    return errs


def run_negative_control(valid_py_out: dict[str, Any]) -> bool:
    """Verify comparator fails on an intentionally wrong same-count step alias."""
    mutated = copy.deepcopy(valid_py_out)
    steps = mutated["controller_input"]["steps"]
    assert len(steps) == 3
    steps[2]["step_id"] = "step-wrong-same-count-control"
    errs = compare_case_outputs("negative_control", valid_py_out, mutated, [])
    return len(errs) > 0


def _run_rust_cli(binary: Path, mode: str, stdin_bytes: bytes) -> tuple[int, str]:
    proc = subprocess.run(
        [str(binary), "--mode", mode],
        input=stdin_bytes,
        capture_output=True,
        check=False,
    )
    if proc.stderr != b"":
        raise RuntimeError(f"non-empty stderr in mode={mode}")
    if b"\r\n" in proc.stdout:
        raise RuntimeError(f"CRLF found in stdout for mode={mode}")
    return proc.returncode, proc.stdout.decode("utf-8").rstrip("\n")


def _run_candidate_checks(exe: Path, cases: list[dict[str, Any]]) -> dict[str, Any]:
    mismatches: list[str] = []
    for case in cases:
        stdin_bytes = json.dumps(case["input"], separators=(",", ":")).encode("utf-8")
        p_rc, p_json = _run_rust_cli(exe, "preview-json", stdin_bytes)
        t_rc, p_text = _run_rust_cli(exe, "preview-text", stdin_bytes)
        k_rc, k_json = _run_rust_cli(exe, "contract", stdin_bytes)
        if p_rc != t_rc:
            mismatches.append(f"{case['case_id']}: preview json/text exit mismatch")
        rs_out = {
            "preview_exit": p_rc,
            "preview_card": json.loads(p_json),
            "preview_text": p_text,
            "contract_exit": k_rc,
            "controller_input": json.loads(k_json),
        }
        mismatches.extend(compare_case_outputs(case["case_id"], case["expected"], rs_out, case["forbidden_echo_markers"]))

    dup_raw = b'{"envelope":{"schema":"a","schema":"b"},"consent":{},"current_revision":1}'
    d_rc, d_out = _run_rust_cli(exe, "contract", dup_raw)
    d_doc = json.loads(d_out)
    if d_rc != 2 or d_doc.get("steps") != [] or d_doc.get("controller_eligible") is not False:
        mismatches.append("cli_duplicate_json_key: expected exit 2 and zero steps")

    bad = subprocess.run([str(exe), "--SECRET_CLI_PROBE_999"], capture_output=True, check=False)
    if bad.returncode != 2 or bad.stderr != b"" or b"SECRET_CLI_PROBE_999" in bad.stdout:
        mismatches.append("cli_invalid_arg: expected exit 2, empty stderr, zero echo")
    return {"cases_checked": len(cases), "cli_strict_checks": 2, "mismatches": mismatches}


def _run_rust_checks(cases: list[dict[str, Any]]) -> dict[str, Any]:
    cargo = shutil.which("cargo")
    if not cargo:
        raise RuntimeError("cargo toolchain not found on PATH")
    with tempfile.TemporaryDirectory() as tmp:
        env = {k: v for k, v in os.environ.items() if k != "PYTHONPATH"}
        env["CARGO_TARGET_DIR"] = tmp
        build = subprocess.run(
            [cargo, "build", "--locked", "--offline", "--manifest-path", str(_MANIFEST)],
            capture_output=True,
            text=True,
            env=env,
            check=False,
        )
        if build.returncode != 0:
            raise RuntimeError(f"cargo build failed: {build.stderr.strip()}")
        exe = Path(tmp) / "debug" / ("rust_plan_parity_cli.exe" if os.name == "nt" else "rust_plan_parity_cli")
        return _run_candidate_checks(exe, cases)


def main() -> int:
    args = sys.argv[1:]
    python_only = args == ["--check-python-only"]
    candidate: Path | None = None
    if len(args) == 2 and args[0] == "--candidate":
        candidate = Path(args[1])
    elif args not in ([], ["--check-python-only"]):
        print("invalid_argument")
        return 2
    on_disk = json.loads(_GOLDEN_PATH.read_text(encoding="utf-8"))
    live_cases = golden.build_cases()
    if on_disk.get("cases") != live_cases:
        print("FAIL: golden_fixtures_v1.json drifted from Python reference")
        return 2
    neg_ok = run_negative_control(live_cases[0]["expected"])
    if not neg_ok:
        print("FAIL: same-count wrong-output negative control did not fail comparator")
        return 2
    if python_only:
        print(f"PYTHON_PARITY_READY cases={len(live_cases)} negative_control_rejected=true")
        return 0
    res = _run_candidate_checks(candidate, live_cases) if candidate else _run_rust_checks(live_cases)
    if res["mismatches"]:
        print(json.dumps(res, indent=2))
        return 2
    print(f"PARITY_PASS cases={res['cases_checked']} cli_strict={res['cli_strict_checks']} negative_control_rejected=true")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
