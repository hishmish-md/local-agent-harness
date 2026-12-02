# NEON-B23-RUNTIME-RECOVERY-16 Native Acceptance

Keyboard-only in-process recovery/retry acceptance driver for the Models view: single-flight double activation, Cancel check MSAA control, stale-readiness invalidation on input change, and close/reopen retry in the same process.

## Replay Commands

Self-test negative controls (no binary required):
```
python -B rust/native_acceptance/runtime_recovery16/run_runtime_recovery16.py --self-test
```

Live native Win32 journey in disposable profiles (compact 760x560 and normal 1140x760):
```
python -B rust/native_acceptance/runtime_recovery16/run_runtime_recovery16.py --exe rust/app/target/release/crew-native.exe
```

## Notes
- Deterministic contract tests (`cargo test --locked --offline models::recovery`) are reported separately from the live local probe.
- Real Ready remains blocked when no approved local GGUF or non-dispatch backend probe is present.
