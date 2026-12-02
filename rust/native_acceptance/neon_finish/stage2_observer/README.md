# NEON-B23-FINISH-THROUGH-RELEASE Stage 2 — Observer & Consent

Keyboard-only native Win32 observer/consent acceptance driver and contract negative controls (reordered plan, wrong seat/run, revoked consent, stale ACK, private-path redaction).

## Replay Commands

Self-test negative controls (no binary required):
```
python -B rust/native_acceptance/neon_finish/stage2_observer/run_stage2_observer.py --self-test
```

Live native Win32 run against the release executable in disposable profiles:
```
python -B rust/native_acceptance/neon_finish/stage2_observer/run_stage2_observer.py --exe rust/app/target/release/crew-native.exe
```

## Notes
- Uses inert two-step synthetic fixtures only; never dispatches real employee actions or automatic retries.
- Reports 96-DPI cells as blocked on single-monitor 144-DPI hosts without altering operator display settings.
