# NEON-B23-RUNTIME-GUIDANCE-15 Native Acceptance

Keyboard-only native Win32 acceptance driver for the Models view readiness check, MSAA status exposure, safe offline recovery guidance, and stale-readiness invalidation.

## Replay Commands

Self-test negative controls (no binary required):
```
python -B rust/native_acceptance/runtime_guidance15/run_runtime_guidance15.py --self-test
```

Live native Win32 run against the release executable in disposable profiles (compact 760x560 and normal 1140x760):
```
python -B rust/native_acceptance/runtime_guidance15/run_runtime_guidance15.py --exe rust/app/target/release/crew-native.exe
```

## Notes
- Uses Win32 MSAA (`oleacc.dll` `IAccessible`) via `rust/native_acceptance/keyboard14/uia_probe.py`.
- Never starts live inference, downloads models, or alters global operator display settings.
