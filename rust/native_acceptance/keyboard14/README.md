# NEON-B23-KEYBOARD-14 Native Keyboard & Accessibility Driver

Exercises the real native `crew-native.exe` window in disposable profiles without mouse shortcuts or programmatic `SetFocus` overrides.

## Commands (from repo root)
- Build release EXE:
  `cargo build --release --locked --offline --manifest-path rust/app/Cargo.toml`
- Unit tests:
  `cargo test --locked --offline --manifest-path rust/app/Cargo.toml`
- Negative-control self-test (verifies swapped accessible names with unchanged counts are rejected):
  `python -B rust/native_acceptance/keyboard14/run_keyboard14.py --self-test`
- Full native keyboard + pointer-Close + reentry acceptance run:
  `python -B rust/native_acceptance/keyboard14/run_keyboard14.py --exe rust/app/target/release/crew-native.exe`

## Accessibility Backend & Limits
- Backend: Win32 MSAA `IAccessible` via `oleacc.dll` (`AccessibleObjectFromWindow`, `get_accName`, `get_accRole`).
- Limits: Automated keyboard/MSAA verification is not a substitute for manual screen-reader testing; driver never alters OS display settings or simulates DPI.
