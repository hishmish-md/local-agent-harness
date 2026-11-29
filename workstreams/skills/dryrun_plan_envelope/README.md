# Offline Dry-Run Plan Envelope (`dryrun_plan_envelope_v1`)

Standalone, offline, stdlib-only versioned JSON plan-preview envelope for `F-NEON-01 / DRYRUN-PLAN-ENVELOPE` (assignment `7244569867`).

## Scope & Limitations
- Wraps `workstreams/skills/offline_dryrun_plan/planner.py` (`plan_dryrun`) read-only without modifying or reimplementing the planner.
- Emits `dryrun_plan_envelope_v1` (`schema_version: 1`) with ordered read-only fixture steps, stable fixture aliases, and explicit simulated/not-executed flags (`simulated: true`, `executed: false`, `execution_mode: "simulated_not_executed"`).
- Fixed aliases: `valid`, `reordered` (positive reordered-input control preserving distinct planner step order), `refused_unknown_target`, `refused_invalid_type`, `refused_duplicate`, `refused_extra_field`.
- Valid demos exit `0`; refused plans and malformed/unknown CLI arguments exit `2` with `steps: []`, `skill_id: null`, a fixed reason code, zero stderr, and zero raw input echo.
- Offline synthetic fixtures only: no model calls, skill execution, filesystem target resolution, UI edits, network calls, or runtime writes. Independent verification and acceptance remain with Astra; no push, merge, or release.

## Exact Repo-Root Commands

Valid demo and positive reordered-input control (exit `0`):
```bash
python -B workstreams/skills/dryrun_plan_envelope/cli.py --demo valid
python -B workstreams/skills/dryrun_plan_envelope/cli.py --demo reordered
```

Refused demos (exit `2`, no steps, no raw input echo):
```bash
python -B workstreams/skills/dryrun_plan_envelope/cli.py --demo refused_unknown_target
python -B workstreams/skills/dryrun_plan_envelope/cli.py --demo refused_invalid_type
python -B workstreams/skills/dryrun_plan_envelope/cli.py --demo refused_duplicate
python -B workstreams/skills/dryrun_plan_envelope/cli.py --demo refused_extra_field
```

Offline unit test suite:
```bash
python -B -m unittest discover -s workstreams/skills/dryrun_plan_envelope -v
```
