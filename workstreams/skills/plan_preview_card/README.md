# Offline Plan Preview Card (`plan_preview_card_v1`)

Standalone, offline, stdlib-only plan preview card for `F-NEON-01 / DRYRUN-FINISH-QUEUE` Item 1 (`PLAN-PREVIEW-CARD`, assignment `7245584155`).

## Scope & Limitations
- Reads validated envelopes and synthetic consent checks strictly read-only via `workstreams/skills/plan_dryrun_checks/` (`validator.py`, `consent_check.py`).
- Renders fixed-label plain-text and JSON (`plan_preview_card_v1`) tester cards keeping advisory recommendations strictly separate from execution (`execution_triggered: false`, `live_action_authorized: false`, `simulated: true`, `executed: false`).
- Refused, stale, or invalid plans emit a fixed refusal card with zero steps and zero raw input echo (`exit 2`, empty stderr).
- Offline synthetic inputs only: no model calls, live actions, filesystem target resolution, UI edits, network calls, or runtime writes. Independent verification and acceptance remain with Astra; no push, merge, or release.

## Exact Repo-Root Commands

Ready preview demos (exit `0`, text and JSON):
```bash
python -B workstreams/skills/plan_preview_card/cli.py --demo valid
python -B workstreams/skills/plan_preview_card/cli.py --demo reordered
python -B workstreams/skills/plan_preview_card/cli.py --demo valid --format json
```

Refused / blocked demos (exit `2`, fixed refusal card, zero raw echo):
```bash
python -B workstreams/skills/plan_preview_card/cli.py --demo stale
python -B workstreams/skills/plan_preview_card/cli.py --demo refused
python -B workstreams/skills/plan_preview_card/cli.py --demo refused --format json
```

Offline unit test suite:
```bash
python -B -m unittest discover -s workstreams/skills/plan_preview_card -v
```
