# NEON-B23-FINISH-THROUGH-RELEASE Stage 6 — RC & Post-Download Regression

Reusable native Win32 regression journey pinning Stages 1-5 plus public-safe accessibility, known-limitations, setup, and offline recovery notes.

## Pinned Preceding UI SHAs
- Stage 1 (Native parity & accessibility): 4c9f823141a2ceee311bba5eac47bc96ae9ba07b
- Stage 2 (Observer & consent): eb97f1a1d92ba28bb0ee27bb05006963af66d77c
- Stage 3 (Record/replay): db42a2bc760bc241b7d2fbb9744301e606381e61
- Stage 4 (Four-seat settings): 5fec6153351948d1d980095389de8a284ed6ca59
- Stage 5 (Qualification, rollback & Vision-HOLD): cef6381d53394702a0ded951d470fdce134df744

## Replay Commands

Self-test across all 5 stage negative-control suites (no binary required):
```
python -B rust/native_acceptance/neon_finish/stage6_rc/run_stage6_rc_regression.py --self-test
```

Live native regression against an exact executable (local build, Astra RC, or approved download):
```
python -B rust/native_acceptance/neon_finish/stage6_rc/run_stage6_rc_regression.py --exe rust/app/target/release/crew-native.exe
```

## Accessibility Notes
- Verified via Win32 MSAA IAccessible (`oleacc.dll`) across all 9 Build 23 screens and 6 read-only previews.
- Full keyboard-only traversal (Tab/Space/Enter/Escape) with deterministic focus return and no color-only status indicators.

## Known Limitations
- 96-DPI cells (`compact@96dpi`, `normal@96dpi`) are reported blocked on single-monitor 144-DPI hosts without altering display settings.
- `crew_qat_adapter.dll` currently exports generation dispatch only, not a non-dispatch readiness probe; Models readiness therefore reports `Unverified` rather than `Ready`.
- Optional vision remains on HOLD with capture disabled unless owner explicitly approves scope and inputs.
- `astra_integrated_rc` and `approved_downloaded_release` remain `not_evaluated` until Astra supplies those exact artifacts.

## Offline Setup & Recovery
- All acceptance runs use isolated disposable `LOCALAPPDATA` profiles; no network calls, downloads, telemetry, or background dispatch.
- Rollback and qualification views are offline operator flows only; stale, tampered, unsigned, or wrong-product evidence is refused.
