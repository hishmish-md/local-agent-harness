# Native Settings tint parity checks

The reference is `apps/crew_workspace/workbench.js`: six presets (including low-chroma Slate), custom hue 0–360, and Violet reset. `oracle.cjs` runs its existing fixed-lightness and gamut-mapping functions offline. The Rust adapter uses the existing `pw_settings` model and translates CSS RGB to Win32 COLORREF.

With Node, Python and the pinned Rust toolchain available, run from the repository root:

```sh
python -B rust/app/src/views/settings/verify_colors.py
```

The command compiles the real Rust adapter and `pw_settings` in scratch, executes the three unit tests, then compares all six presets and 361 custom hues byte for byte against the reference. It does not exercise an app window.

On Windows, with Python, pywin32 and Pillow, `python -B rust/app/src/views/settings/qa.py <scratch-exe>` exercises the actual Settings controls in a disposable profile on an isolated desktop. Use the existing Crew Runs QA manifest sidecar if the GNU build requires it. The test verifies rendered rail pixels independently of the selected label; checks the same settings after closing and restarting twice; and compares every non-tint preference against its seeded value. Input is Win32 messages, not physical keyboard/pointer or assistive technology. The check does not change the host's high-contrast setting.

## Reproduce the integration candidate

From the repository root, with cached dependencies:

```sh
cargo build --release --locked --offline --manifest-path rust/app/Cargo.toml
qa=$(mktemp -d)
cp "${CARGO_TARGET_DIR:-rust/app/target}/release/crew-native.exe" "$qa/crew-native.exe"
cp rust/app/src/views/crew_run_panel/crew_qa.manifest "$qa/crew-native.exe.manifest"
python -B rust/app/src/views/settings/qa.py "$qa/crew-native.exe"
```

Use a Windows-accessible scratch directory for `qa`. Custom selections store `tintPreset: "custom"` with an integer `tintHue` in 0–360. Legacy presets remain readable; selecting a preset or resetting Tint removes the optional hue. The same effective color feeds the existing native rail and Home painters; Windows high contrast still overrides those colors. The QA runner rejects a wrong paint color even when the saved hue and selected control are correct.

The Receipt View baseline passes the six preset pixel checks and lacks the custom-hue trackbar, so the full test fails there by design. Local candidate validation does not establish independent or packaged acceptance.
