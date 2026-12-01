"""Compare the Rust Settings color adapter to the pinned Build 23 JS oracle."""

import json
from pathlib import Path
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
RUST = HERE.parents[3]


def main():
    expected = json.loads(
        subprocess.check_output(["node", str(HERE / "oracle.cjs")], timeout=5)
    )
    with tempfile.TemporaryDirectory(prefix="settings_tint_parity_") as temp:
        out = Path(temp)
        lib = out / "libpw_settings.rlib"
        subprocess.run(
            [
                "rustc",
                "--edition=2021",
                "--crate-type=rlib",
                "--crate-name=pw_settings",
                str(RUST / "parallel_wave/settings/src/lib.rs"),
                "-o",
                str(lib),
            ],
            check=True,
        )
        entry = out / "check.rs"
        source = (HERE / "tint.rs").as_posix()
        entry.write_text(
            f"#[path = {json.dumps(source)}] mod tint;\n"
            + """
use tint::Tint;
fn main() {
    for (i, label) in Tint::PRESETS.into_iter().enumerate() {
        let tint = Tint::from_index(i).unwrap();
        assert_eq!(tint.index(), Some(i));
        assert!(label.eq_ignore_ascii_case(tint.parts().0));
        println!("{} {}", tint.parts().0, tint.color_label());
    }
    for hue in 0..=360 {
        let tint = Tint::from_saved("custom", Some(hue));
        println!("custom {}", tint.color_label());
    }
}
""",
            encoding="utf-8",
        )
        base = ["rustc", "--edition=2021", str(entry), "--extern", f"pw_settings={lib}"]
        parity, tests = out / "color-parity.exe", out / "color-tests.exe"
        subprocess.run([*base, "-o", str(parity)], check=True)
        subprocess.run([*base, "--test", "-o", str(tests)], check=True)
        result = subprocess.run(
            [str(tests), "--quiet"], capture_output=True, check=True, timeout=10
        )
        assert b"3 passed; 0 failed" in result.stdout
        print(result.stdout.decode("utf-8").strip())
        actual = subprocess.check_output(
            [str(parity)], encoding="utf-8", timeout=10
        ).splitlines()
    oracle = [
        f"{name} {p['hue']}°  {p['hex']}" for name, p in expected["presets"].items()
    ]
    oracle += [f"custom {h}°  {color}" for h, color in enumerate(expected["hues"])]
    assert len(actual) == len(oracle)
    for i, (rust, js) in enumerate(zip(actual, oracle, strict=True)):
        assert rust == js, f"Color row {i}: native {rust!r}; canonical {js!r}"
    print("Canonical parity: all six presets and 361 custom hue values matched.")


if __name__ == "__main__":
    main()
