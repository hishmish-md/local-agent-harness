# NEON-B23-ROADMAP-RESPONSIVE-13 Acceptance

## Reproducible Commands (Repo Root)
```sh
cargo build --release --locked --offline --manifest-path rust/app/Cargo.toml
python3 -B rust/native_acceptance/roadmap_responsive13/verify_roadmap_responsive.py rust/app/target/release/crew-native.exe
python3 -B rust/native_acceptance/dpi12/verify_dpi12.py rust/app/target/release/crew-native.exe
```

## Assertions
- Runs the shipping `crew-native.exe` with embedded `PerMonitorV2` manifest (sidecar `.manifest` rejected) in a disposable temp profile.
- Normal (`1120x740` scaled) and compact (`820x580` scaled) sizes: verifies 12/12 roadmap button center hit-tests (`ChildWindowFromPointEx`), 12/12 full caption extents (`GetTextExtentPoint32W`), 2/2 collapsed hide+disable isolation, and 2/2 Expand restore.
- All 6 roadmap modals (invoked via `BM_CLICK`): verifies owner disabled while open, distinct title+body content identity, keyboard close (`Escape`/`Enter`), owner re-enabled, and 6/6 exact `GetGUIThreadInfo.hwndFocus` return.
- Reports `matrix.dpi_96` and `matrix.dpi_gt_96` separately, marking the unavailable DPI cell `BLOCKED` without changing operator display settings.
