# Offline Plan-to-Controller Input Contract (`plan_controller_input_v1`)

Standalone, offline, stdlib-only plan-to-controller input contract for `F-NEON-01 / DRYRUN-FINISH-QUEUE` Item 2 (`PLAN-CONTROLLER-CONTRACT`, assignment `7245584155`).

## Scope & Limitations
- Derives `plan_controller_input_v1` strictly read-only from `workstreams/skills/plan_dryrun_checks/` (`validator.py`, `consent_check.py`).
- Fixed examples: `exact_consent` (exit `0`, `accepted_simulated`), `reorder_mismatch` (exit `2`, `plan_order_or_content_mismatch`), `stale_consent` (exit `2`, `stale_consent`), `refused_plan` (exit `2`, `envelope_refused`), and `all` (exit `0`, ordered 4-example suite with explicit forbidden claims).
- Keeps advisory recommendations strictly separate from execution (`execution_triggered: false`, `live_action_authorized: false`, `simulated: true`, `executed: false`).
- Offline synthetic inputs only: no model calls, live actions, filesystem target resolution, UI edits, network calls, or runtime writes. Independent verification and acceptance remain with Astra; no push, merge, or release.

## Exact Repo-Root Commands

```bash
python -B workstreams/skills/plan_controller_contract/cli.py --demo all
python -B workstreams/skills/plan_controller_contract/cli.py --demo exact_consent
python -B workstreams/skills/plan_controller_contract/cli.py --demo reorder_mismatch
python -B workstreams/skills/plan_controller_contract/cli.py --demo stale_consent
python -B workstreams/skills/plan_controller_contract/cli.py --demo refused_plan
python -B -m unittest discover -s workstreams/skills/plan_controller_contract -v
```
