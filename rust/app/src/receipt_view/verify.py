"""Build and exercise the isolated Windows receipt journey from a clean checkout."""

import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
MANIFEST = HERE.parents[1] / "Cargo.toml"
SIDECAR = HERE.parent / "views/crew_run_panel/crew_qa.manifest"


def stage(src: Path, dst: Path) -> Path:
    shutil.copyfile(src, dst)
    shutil.copyfile(SIDECAR, dst.with_suffix(".exe.manifest"))
    return dst


def run() -> None:
    if os.name != "nt" or len(sys.argv) != 1:
        raise SystemExit("Expected Windows and no arguments.")
    with tempfile.TemporaryDirectory(prefix="receipt_view_verify_") as work:
        out = Path(work)
        env = os.environ.copy()
        env.setdefault("CARGO_TARGET_DIR", str(out / "target"))
        env.pop("PYTHONPATH", None)
        env["PYTHONUTF8"] = "1"
        flags = [
            "--locked",
            "--offline",
            "--manifest-path",
            str(MANIFEST),
            "--message-format=json",
        ]

        def build(command: str, option: str, is_test: bool) -> Path:
            result = subprocess.run(
                ["cargo", command, option, *flags],
                env=env,
                stdout=subprocess.PIPE,
                text=True,
                encoding="utf-8",
                check=True,
            )
            [executable] = [
                msg["executable"]
                for line in result.stdout.splitlines()
                if (msg := json.loads(line)).get("reason") == "compiler-artifact"
                and msg.get("executable")
                and msg["profile"]["test"] == is_test
            ]
            return Path(executable)

        tests = stage(build("test", "--no-run", True), out / "crew-native-tests.exe")
        result = subprocess.run(
            [str(tests), "--quiet"],
            env=env,
            stdout=subprocess.PIPE,
            text=True,
            check=True,
            timeout=30,
        )
        print(result.stdout, flush=True)
        assert re.search(
            r"test result: ok\. [1-9][0-9]* passed; 0 failed; 1 ignored", result.stdout
        )
        app = stage(build("build", "--release", False), out / "crew-native.exe")
        subprocess.run(
            [sys.executable, "-B", str(HERE / "qa.py"), str(app), str(tests)],
            env=env,
            check=True,
            timeout=75,
        )


if __name__ == "__main__":
    run()
