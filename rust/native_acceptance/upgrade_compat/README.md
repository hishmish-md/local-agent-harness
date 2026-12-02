# Installed update/repair compatibility (SOL-B23-UPGRADE-COMPAT-19)

Read-only reconciliation for an **installed** product across two approved versions. This module does not start either installer, migrate a profile, repair or delete a file, or capture live machine state. It composes the existing Setup verifier's pinned input reader and the existing lifecycle inventory parser/path checks. It does not redo archive extraction, rollback, or Settings removal.

## Reproduce on inert fixtures

From a clean repo checkout, Python 3.11+:

```sh
python -B -m rust.native_acceptance.upgrade_compat.fixtures
python -B -m unittest discover -s rust/native_acceptance/upgrade_compat -v
python -B -m rust.native_acceptance.upgrade_compat.verify
```

Expected exits: `0`, `0`, `3`. The last command reports `not_evaluated/missing_prerequisites`. Fixture cases use fresh temp subdirectories (under `TMPDIR` when supplied), change actual inert files, and recompute file/sentinel hashes for each snapshot. Registration identity, boot evidence, and process events including exit zero are invented; no installer is executed. Each fixture row is `[upgrade_preflight_exit, repair_preflight_exit, verify_exit, final_reason]`, with `null` for skipped stages. The driver exits nonzero if the matrix differs from its asserted outcomes. `observations_consistent` is not an installer acceptance verdict.

## Astra-only private replay

Use a fresh disconnected Windows guest and stable guest-local inputs with no host profile, writable host share, or network dependency. Obtain both approved installer packages, separately reviewed installed-byte inventories and product/version identity evidence before any action. Pin all inputs as they are collected. No synthetic input, generated replacement receipt, or inferred installer command is an acceptable substitute. Only Astra prepares private observations and starts either action; no command below launches an installer. Keep every raw artifact, hash, local path and ID private.

1. Agree on the 32-lowercase-hex stable product lineage ID using verified installer identity and registration evidence, not the name shown in a UI. If per-version product codes change, independently review the mapping to the same lineage. Agree on supported three-component numeric versions, the exact prior/target media SHA-256 values, completed exit values, inventories and scope. Record separate fresh case, upgrade-run, repair-run and scope IDs **before** measurements; do not recreate them afterward. Capture separate protected shared-runtime and user-data sentinels outside package ownership. Freeze the plan and its SHA-256.
2. Set up the approved prior version using Astra's reviewed procedure. Capture the complete watched file map, installed identity, versions, sentinels, boot ID and reboot status before upgrade. Freeze `before.json` and its digest before running `preflight`; if it refuses or is missing inputs, do not upgrade.
3. Only after `preflight` succeeds, Astra runs the approved upgrade and records the actual result and after-upgrade state. Check that the observed install is healthy before damaging one approved current file **in this disposable guest only**. Capture the damaged state. Freeze `repair-checkpoint.json` and its digest before running `preflight-repair`; do not invoke repair if it refuses. Only Astra runs the documented target-media repair procedure. Capture the actual result, final state and isolation trace. Retain trace bytes and pin the complete receipt. Run `verify` with the original pins; don't re-pin a changed checkpoint to force a pass.

Exact verifier commands, from the repo root in Windows PowerShell (replace placeholders with approved guest-local inputs):

```powershell
$base = @('--guest-opt-in', '--case-id', '<case-id-pinned-before-action>',
  '--plan', '<plan.json>', '--plan-sha256', '<plan-sha256>',
  '--prior-media', '<prior-installer>', '--target-media', '<target-installer>',
  '--prior-inventory', '<prior-SHA256SUMS>', '--target-inventory', '<target-SHA256SUMS>',
  '--before', '<before.json>', '--before-sha256', '<before-sha256-pinned-before-upgrade>')
python -B -m rust.native_acceptance.upgrade_compat.verify preflight @base
# Stop unless exit is 0. After Astra captures the actual upgrade/damage checkpoint:
$checkpoint = @('--repair-checkpoint', '<repair-checkpoint.json>',
  '--repair-checkpoint-sha256', '<sha256-pinned-before-repair>')
python -B -m rust.native_acceptance.upgrade_compat.verify preflight-repair @base @checkpoint
# Stop unless exit is 0. After Astra captures the actual repair and isolation trace:
python -B -m rust.native_acceptance.upgrade_compat.verify verify @base @checkpoint `
  --receipt '<receipt.json>' --receipt-sha256 '<receipt-sha256>' --trace '<retained-trace>'
$LASTEXITCODE
```

Exit `0`: stage observations reconcile. Exit `2`: invalid or inconsistent evidence; no inference from the installer exit alone. Exit `3`: missing approved inputs, missing trace or missing private guest opt-in; not evaluated. The opt-in is the operator's statement about the evidence source, not verification that the current machine is an isolated guest. Hashing the trace proves byte binding, not actual isolation, authenticity, collection order, or that the IDs were fresh. Do not collect on a live production profile. Ordered observations must all refer to one guest boot; reboot transitions and non-target-media repair are outside this contract.

## Input contract v1

UTF-8 JSON with exact keys, no duplicate keys, at most 256 KiB per object file. Path inputs must be local regular files without symlinks or reparse points; Setup-reader bounds are 8 GiB per installer, 1 GiB for trace. All IDs are 32 lowercase hex digits, all digests 64 lowercase hex digits. Use the same privately recorded scope/path mapping throughout the case. SHA256SUMS is ASCII `lowercase-sha256`, two spaces, slash-delimited relative path, LF. Use reviewed inventories of *installed owned file bytes* per version, including `crew-native.exe` and all applicable owned files; do not reuse the archive manifest unless it proves the same installed ownership and bytes. The verifier rejects case aliases, unsafe names and path/file conflicts. Inventories and evidence differ: inventory defines expected membership; snapshot reports bytes observed on disk independently.

- Plan keys: `schema_version` (`1`), `mode` (`observed_private` or `synthetic`), `case_id`, `upgrade_run_id`, `repair_run_id`, `scope_id`, `prior`, `target`, `repair_file`, `protected`, `upgrade_exit`, `repair_exit`. Each role is exactly `product_id`, `version`, `media_sha256`, `inventory_sha256`. Versions are three decimal components, no leading zeros, up to five digits each; target must be strictly newer. Stable lineage IDs must match. `repair_file` is a target-owned path. `protected` has `shared_runtime` and `user_data` with distinct known hashes. Exit fields are approved unsigned 32-bit integers, never inferred from a generic success convention.
- Before keys: `schema_version`, `mode`, `plan_sha256`, `state` (snapshot order `1`, prior role, upgrade run).
- Repair-checkpoint keys: `schema_version`, `mode`, `plan_sha256`, `before_sha256`, `upgrade` (event order `2`, upgrade run), `after_upgrade` (snapshot order `3`, target role, upgrade run), `before_repair` (snapshot order `4`, target role, repair run).
- Receipt keys: `schema_version`, `mode`, `plan_sha256`, `before_sha256`, `repair_checkpoint_sha256`, `repair` (event order `5`, repair run), `after_repair` (snapshot order `6`, target role, repair run), `isolation`. Private `isolation` is exactly `kind: "disposable_windows_guest"`, `network_disabled: true`, `trace_sha256: "<retained-trace-sha256>"`. Synthetic isolation uses `kind: "fixture"` with both other fields `null`, no trace input.
- Snapshot keys: `case_id`, `run_id`, `order`, `scope_id`, `boot_id`, `product_id`, `version`, `files`, `protected`, `reboot_pending`. `files` is the **complete** watched relative regular-file path to observed byte digest map, including at least one unrelated file. Use an unchanged watched boundary and include leftovers or unexpected additions, rather than filtering by expected inventory. File-only checks do not attest to empty directories, ACLs, file timestamps, registry values beyond the supplied identity/version, or unwatched paths. `protected` records observed hashes or `null` for a missing sentinel, never assumed values from the plan. `reboot_pending` must be the observed Boolean, false for this nonreboot contract. Use a separately collected stable boot ID, not the previous state copied forward.
- Event keys: `case_id`, `run_id`, `order`, `image_sha256`, `exit_code`, `completed`, `reboot_pending`. Bind both actions to the actual running target installer image (not its launcher or an unrelated command), the approved exit, observed completion and no pending reboot. If this relationship or product identity cannot be witnessed, hold rather than backfill.

The healthy target must include all target files with the expected hashes and none of the prior-only paths. All files outside prior/target ownership in the watched map must be byte-identical and there may be no extras. Before repair, at most the approved target file can differ (missing or damaged), and it must actually differ. After repair it must match again, without reintroducing obsolete files or changing either sentinel. Report safe counts and fixed verdicts only. No release decision is implied.
