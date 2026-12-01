# NEON-B23-DPI-12: Shipping-Executable High-DPI Acceptance

## Reproducible Command
From the repository root on a Windows host/session configured above 96 DPI (e.g. 125%/120 DPI or 150%/144 DPI):

```sh
cargo build --release --locked --offline --manifest-path rust/app/Cargo.toml
python3 -B rust/native_acceptance/dpi12/verify_dpi12.py rust/app/target/release/crew-native.exe
```

## What It Verifies
- Target is the actual shipping `crew-native.exe` with embedded `PerMonitorV2` manifest (`rust/app/crew-native.manifest`); any sidecar `.manifest` file is rejected (exit 2).
- Runs in an isolated disposable temp profile (`USERPROFILE`/`APPDATA`/`LOCALAPPDATA`) and never modifies host display settings.
- Measures `GetDpiForSystem()` and `GetDpiForWindow()` on both the main window and Roadmap modal dialog.
- Exercises Home, Settings, and Roadmap (`Observer`) at compact (`820x580` scaled) and normal (`1120x740` scaled) sizes, checking child hit targets (`>= 16x16`) and Escape close.
- Strictly refuses to mark `<= 96` DPI as passing: returns `status: "blocked_low_dpi"` with exit code `3`.

## Limits
- On a 96-DPI host without Windows Sandbox, this driver publishes real embedded-manifest and geometry diagnostics and exits `3` (`blocked_low_dpi`). An external `> 96` DPI disposable Windows session is required for exit `0` (`pass`).
