# Pinned Plan-Controller Boundary Acceptance (`plan_controller_boundary_acceptance_v1`)

Standalone, offline, stdlib-only portable boundary acceptance suite and compatibility manifest for `F-NEON-01 / PLAN-CONTROLLER-PINNED-ACCEPTANCE` (assignment `7245953175`), pinned to candidate revision `f113fd9bd858f0996c458a129181a2bae90aea85` (notice `7245869085`).

## Scope & Limitations
- Exercises actual predecessor public interfaces strictly read-only (`plan_preview_card/preview_card.py`, `plan_dryrun_checks/validator.py`, `plan_dryrun_checks/consent_check.py`, `plan_controller_contract/contract.py`).
- Verifies unchanged plan + matching synthetic consent yields identical ordered step aliases (`["step-inspect", "step-validate", "step-preview"]`) and that reordered, stale, and refused inputs produce zero admitted steps (`exit 2`, empty stderr, zero raw input echo).
- Runs after relocation without `PYTHONPATH` and emits a sanitized `plan_controller_compatibility_manifest_v1` keyed to `f113fd9bd858f0996c458a129181a2bae90aea85` declaring local checks ran vs checks requiring Astra's combined candidate.
- Offline synthetic inputs only: zero model calls, no live actions, no filesystem target resolution, no network, no runtime writes, and no public push authorization. Independent verification and acceptance remain with Astra; no push, merge, or release.

## Exact Offline Commands (Repo Root or Relocated Checkout, No `PYTHONPATH`)
```bash
python -B workstreams/skills/plan_controller_acceptance/cli.py --run
python -B workstreams/skills/plan_controller_acceptance/cli.py --fixture
python -B workstreams/skills/plan_controller_acceptance/cli.py --manifest
python -B -m unittest discover -s workstreams/skills/plan_controller_acceptance -v
```
