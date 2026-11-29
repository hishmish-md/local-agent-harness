# Offline Plan Dry-Run Checks (`F-NEON-01 / THREE-JOB-QUEUE-A`)

Standalone, offline, stdlib-only checks for `F-NEON-01 / THREE-JOB-QUEUE-A` (assignment `7245172585`), reading predecessor APIs (`workstreams/skills/dryrun_plan_envelope/` and `offline_dryrun_plan/`) strictly read-only.

## Item 1: `ENVELOPE-VALIDATE` (`envelope_validation_v1`)
- Validates `dryrun_plan_envelope_v1` payloads read from `dryrun_plan_envelope.envelope.build_demo_envelope`.
- Rejects missing or non-true `simulated`, non-false `executed`, invalid `execution_mode`, invalid aliases, refused envelopes, and malformed or non-read-only steps.
- Exit codes: `0` valid, `2` rejected or malformed CLI arguments (fixed JSON on stdout, empty stderr, zero raw input echo).

Exact repo-root commands:
```bash
python -B workstreams/skills/plan_dryrun_checks/validate_cli.py --demo valid
python -B workstreams/skills/plan_dryrun_checks/validate_cli.py --demo reordered
python -B workstreams/skills/plan_dryrun_checks/validate_cli.py --demo refused
python -B workstreams/skills/plan_dryrun_checks/validate_cli.py --demo missing_simulated
python -B workstreams/skills/plan_dryrun_checks/validate_cli.py --demo invalid_alias
python -B workstreams/skills/plan_dryrun_checks/validate_cli.py --demo malformed_steps
python -B -m unittest discover -s workstreams/skills/plan_dryrun_checks -v
```

## Item 2: `ENVELOPE-CONSENT-CHECK` (`envelope_consent_check_v1`)
- Binds synthetic dry-run-only consent (`synthetic_plan_consent_v1`) via SHA-256 fingerprint to the exact ordered fixture plan and revision.
- Rejects reordered plans, stale revisions, refused plans, and any consent requesting live actions (`live_action_authorized` is always `false`).
- Exit codes: `0` matched, `2` rejected or malformed CLI arguments (fixed JSON on stdout, empty stderr, zero raw input echo).

Exact repo-root commands:
```bash
python -B workstreams/skills/plan_dryrun_checks/consent_cli.py --demo matched
python -B workstreams/skills/plan_dryrun_checks/consent_cli.py --demo reordered_mismatch
python -B workstreams/skills/plan_dryrun_checks/consent_cli.py --demo stale
python -B workstreams/skills/plan_dryrun_checks/consent_cli.py --demo refused_plan
python -B workstreams/skills/plan_dryrun_checks/consent_cli.py --demo live_forbidden
```

## Item 3: `ENVELOPE-HANDOFF` (`envelope_handoff_bundle_v1`)
- Relocation-safe offline tester bundle demonstrating `valid`, `stale`, and `refused` plans without hardcoded host paths or repo-root `cwd` assumptions (copies of `offline_dryrun_plan/`, `dryrun_plan_envelope/`, and `plan_dryrun_checks/` run identically from any relocated directory).
- Exit codes: `0` for `--demo` / `--demo all` / `--demo valid`; `2` for `--demo stale`, `--demo refused`, or malformed/unknown CLI arguments (empty stderr, zero raw input echo).

Exact repo-root commands:
```bash
python -B workstreams/skills/plan_dryrun_checks/handoff_cli.py --demo all
python -B workstreams/skills/plan_dryrun_checks/handoff_cli.py --demo valid
python -B workstreams/skills/plan_dryrun_checks/handoff_cli.py --demo stale
python -B workstreams/skills/plan_dryrun_checks/handoff_cli.py --demo refused
```

## Limitations
- Offline synthetic inputs only; no model calls, live actions, filesystem target resolution, UI edits, network calls, or runtime writes. Independent verification and acceptance remain with Astra; no push, merge, or release.
