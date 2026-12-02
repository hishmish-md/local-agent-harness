# NEON-B23-FINISH-THROUGH-RELEASE Stage 4 — Four-Seat Settings & Readiness

Keyboard-only native Win32 acceptance driver exercising Settings and Models across four isolated synthetic seat profiles (Owner, Astra, Neon, Sol) with restart persistence and negative controls (wrong-role mutation, unknown permission, background dispatch, cross-seat consent reuse, private-path redaction).

## Replay Commands

Self-test negative controls (no binary required):
```
python -B rust/native_acceptance/neon_finish/stage4_seats/run_stage4_seats.py --self-test
```

Live native Win32 run across 4 isolated disposable profiles (compact & normal):
```
python -B rust/native_acceptance/neon_finish/stage4_seats/run_stage4_seats.py --exe rust/app/target/release/crew-native.exe
```

## Notes
- Consumes Stage 3 commit db42a2bc760bc241b7d2fbb9744301e606381e61 read-only.
- Unknown permissions default to no action; no network calls or background dispatch.
- Reports 96-DPI cells as blocked on single-monitor 144-DPI hosts without altering operator display settings.
