# NEON-B23-FINISH-THROUGH-RELEASE Stage 1 — Native Parity & Accessibility

Keyboard-only native Win32 parity and MSAA accessibility runner covering all 9 Build 23 screens and all 6 read-only roadmap previews across compact (760x560) and normal (1140x760) dimensions.

## Replay Commands

Self-test equal-count swap negative controls (no binary required):
```
python -B rust/native_acceptance/neon_finish/stage1_parity/run_stage1_parity.py --self-test
```

Live native Win32 parity run against the release executable in disposable profiles:
```
python -B rust/native_acceptance/neon_finish/stage1_parity/run_stage1_parity.py --exe rust/app/target/release/crew-native.exe
```

## Notes
- Keeps all 6 roadmap previews read-only; no WebView cutover.
- Reports 96-DPI cells as blocked on single-monitor 144-DPI hosts without altering operator display settings.
