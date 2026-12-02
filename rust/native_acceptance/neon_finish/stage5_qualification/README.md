# NEON-B23-FINISH-THROUGH-RELEASE Stage 5 — Qualification, Rollback & Vision-HOLD

Keyboard-only native Win32 acceptance driver for Qualification, Rollback, and Vision-HOLD previews plus contract negative controls (wrong product, stale candidate, unsigned/unapproved, tampered evidence, untested cells remaining, Vision-HOLD violation, private-path redaction).

## Replay Commands

Self-test negative controls (no binary required):
```
python -B rust/native_acceptance/neon_finish/stage5_qualification/run_stage5_qualification.py --self-test
```

Live native Win32 run (compact & normal):
```
python -B rust/native_acceptance/neon_finish/stage5_qualification/run_stage5_qualification.py --exe rust/app/target/release/crew-native.exe
```

## Notes
- Consumes Stage 4 commit 5fec6153351948d1d980095389de8a284ed6ca59 read-only.
- Offline operator flows only; no updater, download, policy change, or signing actions; Vision remains on HOLD.
- Reports 96-DPI cells as blocked on single-monitor 144-DPI hosts without altering operator display settings.
