# NEON-B23-FINISH-THROUGH-RELEASE Stage 3 — Record/Replay

Keyboard-only native Win32 Record/Replay acceptance driver, restart-reopen check, contract negative controls (wrong run, reorder, same-count substitution, stale consent reuse, omitted vs zero, private-path redaction), and pinned Sol fixture interface.

## Replay Commands

Self-test negative controls and Sol fixture interface (no binary required):
```
python -B rust/native_acceptance/neon_finish/stage3_replay/run_stage3_replay.py --self-test
```

Live native Win32 run (including restart reopen in the same disposable profile):
```
python -B rust/native_acceptance/neon_finish/stage3_replay/run_stage3_replay.py --exe rust/app/target/release/crew-native.exe
```

## Notes
- Consumes Stage 2 contract SHA eb97f1a1d92ba28bb0ee27bb05006963af66d77c read-only.
- Exports a pinned fixture interface for Sol's independent runner without authoring Sol's verdicts.
- Reports 96-DPI cells as blocked on single-monitor 144-DPI hosts without altering operator display settings.
