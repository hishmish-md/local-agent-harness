# Offline Skill Dry-Run Planner (`offline_dryrun_plan_v1`)

Standalone, offline, stdlib-only deterministic dry-run planner for `F-NEON-01 / SKILL-DRYRUN-PLAN` (assignment `7242401950`).

## Scope & Limitations
- Plans a fixed synthetic fixture skill (`offline_dryrun_plan_v1`) into deterministically ordered read-only steps (`order`, `step_id`, `kind`, `target`).
- Allows only enumerated read-only step kinds (`inspect_manifest`, `validate_schema`, `preview_output`) and stable logical targets (`fixture://skill/manifest`, `fixture://skill/schema`, `fixture://skill/preview`).
- Never executes skills, never resolves host filesystem paths, never reads external files, never writes runtime state, and makes zero network calls or peer imports.
- Rejects unknown targets (including host-like paths), unknown step kinds, invalid types (including `bool` as `int`), duplicate step IDs / `(kind, target)` actions / orders, and extra or missing fields with exit code `2`, a fixed reason code, and zero raw input echo.
- Independent verification and acceptance remain with Astra; no push, merge, or release.

## Exact Repo-Root Commands

Valid dry-run plan demo (exit `0`):
```bash
python -B workstreams/skills/offline_dryrun_plan/cli.py --demo-valid
```

Refusal demos (exit `2`, fixed reason code, no raw input echo):
```bash
python -B workstreams/skills/offline_dryrun_plan/cli.py --demo-refusal
python -B workstreams/skills/offline_dryrun_plan/cli.py --demo-refusal invalid_type
python -B workstreams/skills/offline_dryrun_plan/cli.py --demo-refusal duplicate
python -B workstreams/skills/offline_dryrun_plan/cli.py --demo-refusal extra_field
```

Offline unit test suite:
```bash
python -B -m unittest discover -s workstreams/skills/offline_dryrun_plan -v
```

Golden manifest verification (`offline_dryrun_golden_manifest_v1`; exit `0` match, `1` drift, `2` malformed):
```bash
python -B workstreams/skills/offline_dryrun_plan/verify_manifest.py --verify
python -B workstreams/skills/offline_dryrun_plan/verify_manifest.py --demo-drift
python -B workstreams/skills/offline_dryrun_plan/verify_manifest.py --demo-malformed
```
