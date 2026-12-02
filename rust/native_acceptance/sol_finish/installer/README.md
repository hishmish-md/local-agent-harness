# Finish-through-release, Stage 3: installer lifecycle evidence

Base `5126b12ed68b4f618236558f807b8076d64c9229`. Consumed interfaces: Setup 16 at `41fd231e76fa7f9bb1a6dd0ed81c30efd72f5615`, collector 17 at `c93a7ccc0d35a72229168c583327ba9592b95603`, Upgrade 19 at `594a45f96c84e3c0d7207ba55d40275796712f8d` (also pins the inherited Setup and lifecycle file bytes in `interfaces.json`), and corrected Settings 18 at `f4bca774748e9d93a564729c017a12e89b6a34b1` on its separate branch. The corrected Settings files are deliberately not cherry-picked into this branch.

This is an evidence verifier, not an installer or collector. Nothing here launches Setup, performs a rollback, clicks Settings, changes registration or reboots. It proves consistency of supplied, independently pinned observations, not provenance by itself. `actual_guest` remains `not_attested` and `package_accepted` remains false even on a consistent supplied bundle. Only Astra collects private evidence and conducts any authorized guest action. No supported hardware, release, signature or redistribution decision is implied.

## Public replay

Fresh checkout with LF bytes (e.g. clone with `-c core.autocrlf=false`), Python 3.11+, from the repository root:

```sh
mod=rust.native_acceptance.sol_finish.installer.verify
python -B -m "$mod" --self-test
python -B -m unittest discover -s rust/native_acceptance/sol_finish/installer -v
python -B -m "$mod"
```

Expected exits `0`, `0`, `3`. The first command is read-only and runs nine in-memory checks (three positive, six refusal) with the pinned source. The tests compose nine case types: fresh, repair, Setup UI cancel, UAC denial, tampered media, pending reboot, Settings fixture removal, upgrade plus repair, and authorized rollback. Tests use inert media and records; the upgrade case exercises disposable file changes, not Setup. Exact-input and adverse tests cover stale bytes despite exit zero, wrong lineage, unsafe downgrade, direct masquerade, missing approvals and protected state. No native actions or guest/network observations are substituted.

## Before any private action

Use a fresh/disconnected Windows guest, fixed-drive guest-local evidence, no host profile or writable host share, and the unchanged accepted Setup/Settings/Upgrade guides. Follow approved installer procedures only; do not infer switches or expand scope to obtain evidence. Keep the evidence directory outside the watched start/finish scope. Use stable files under the observer's exclusive control: the verifier cannot defend against a concurrent writer changing inputs between reads. Bind and freeze these items before the action, not from a receipt afterward:

- One case per evidence directory, with `plan.json` (UTF-8, exact fields `schema_version:1`, `mode:"observed_private"`, `scenario`, `case_id`, `run_id`, `inputs`). The IDs are distinct 32-character lowercase hex; SHA-256 pins are 64-character lowercase hex. `inputs` and additional names depend on the case below.
- Independently pin the plan (`$PlanSha`), exact approved material and all upstream plan/layout pins. Pin the observed before bytes (`$BeforeSha`) immediately before the action, separately from after evidence. The Settings fixture uses its own preplanned nonce instead of `before.json`. Discard the guest if required inputs or preflight gates are missing/conflicting.
- `observation.json` exact v1 fields: `schema_version`, `mode`, `scenario`, `case_id`, `run_id`, `plan_sha256`, `before_sha256` (null only for Settings), `result_sha256`, `isolation_sha256`, `network_disabled`, `network_attempts`. Pin it independently after the action. Supply exact `result.json` and the retained `isolation.trace`. Private cases require an independently witnessed network-disabled configuration and integer zero attempts in the reviewed case's action trace. A missing trace/fact is not evaluated; a hash is not an isolation measurement. Do not copy or repin mismatched observations to force a pass.

Repo-root commands (PowerShell), with independently retained values. `$Extras` contains only the flags specified for the chosen route below. `$Before` is empty for Settings, otherwise the shown before pin:

```powershell
$Common = @('--guest-opt-in','--root',$EvidenceRoot,'--plan-sha256',$PlanSha)
$Before = @('--before-sha256',$BeforeSha)
$Extras = @()
python -B -m rust.native_acceptance.sol_finish.installer.verify --preflight @Common @Before @Extras
# Stop unless exit 0. Only Astra may perform the exact approved action.
python -B -m rust.native_acceptance.sol_finish.installer.verify @Common @Before @Extras --observation-sha256 $ObservationSha
```

Exit `0` checks preflight or evidence consistency only; `2` is refusal; `3` is not evaluated. No case can be green by exit code alone. Never post paths, real evidence, IDs, package digests or private media.

## Setup, repair, cancel, tamper and pending reboot

Scenarios are `fresh`, `repair`, `cancel`, `tampered`, `reboot_required`. `inputs` has `upstream_plan_sha256`, `layout_sha256`, `candidate_sha256`. Put the original Setup 16 plan at `upstream-plan.json`, the approved Setup bytes at `current.setup` (evidence copy only, not the filename to execute), and for tamper only the altered bytes at `altered.setup`. A private layout must watch the full approved owned/residue scope, and preserve separate outside user-data and shared-runtime sentinels. Use the [collector preparation and exact begin/finish inputs](../../setup_guest_evidence/README.md); the [Setup v1 contract](../../offline_setup/EVIDENCE.md) defines plans and snapshot structure.

In the guest, with those collector variables set, use the collector's reviewed argument arrays (PowerShell 7.4+ byte-preserving redirection); `$MediaArgs` is empty except tamper, when it contains `--media` and the approved altered-copy path. Retain the pinned layout, before and after facts, and process event separately:

```powershell
$Collector = 'rust/native_acceptance/setup_guest_evidence/collect.py'
$Collect = @('--guest-confirmed','--root',$WatchedRoot,'--layout',$Layout,'--layout-sha256',$LayoutSha,
  '--candidate',$Installer,'--candidate-sha256',$InstallerSha,'--plan',$UpstreamPlan,'--plan-sha256',$UpstreamPlanSha,
  '--case-id',$CaseId,'--run-id',$RunId,'--scenario',$Scenario)
python -I -B $Collector begin @Collect @MediaArgs --facts $BeforeFacts --facts-sha256 $BeforeFactsSha > $BeforeCheckpoint
# Verify exit 0, retain exact output as before.json and pin it, then run Stage 3 preflight.
# Astra performs the planned action without any automatic reboot, or refuses altered media without executing it.
python -I -B $Collector finish @Collect @MediaArgs --facts $AfterFacts --facts-sha256 $AfterFactsSha `
  --before $BeforeCheckpoint --before-sha256 $BeforeSha --event $Event --event-sha256 $EventSha --trace $Trace > $SetupEvidence
```

Only exit `0` gives a Setup v1 evidence candidate; retain its exact bytes as `result.json` without reserialization. Stage 3 replays the pinned v1 verifier and compares its `before` to the collector checkpoint. Record `reboot_pending` on the same boot only; if reboot actually occurred, do not call it pending or reuse a before record from the old boot. Any authorized post-reboot work is separate. Tampered bytes are evidence only and must never run. Exit `0` with obsolete or unexpected owned bytes is refused by the byte checks.

### UAC denied (separate from Setup cancellation)

Stage 3 scenario `uac_denied`, but use the Setup `fresh` pre-execution plan and `begin` from above. A real witnessed denial before process launch must appear in the exact Setup 17 event schema with `stage:"uac_denied"`, `elevation_witness:"operator_denied"`, null image/exit/launch and no requested/automatic reboot. The pinned collector returns exit `3 uac_denial_not_in_v1`; it has not collected the after-state under v1. Do not treat its blocked report as an after snapshot. Astra separately inspects the **same complete watched boundary** after denial, including both sentinel bytes, exact registration state, boot and pending state, and records the Setup 16 order-3 snapshot as `after`. Format `result.json` as `{ "event": <exact witnessed Setup 17 event>, "after": <independently observed order-3 snapshot> }`; the event must bind `$BeforeSha` and the same private trace. Stage 3 labels the result `uac_denial_witness_consistent_outside_setup_v1`, never UAC success inferred from no exit or from cancel. If the prompt or after-state was not observed, do not fill it in.

## Settings removal (inert fixture only)

`inputs` is exactly `settings_revision` (the corrected full SHA above) and `nonce` (equal to this run ID). In the private verifier bundle place byte-exact `settings_removal/{Guest.ps1,Contract.ps1,SettingsUI.ps1}` from that corrected checkout. Use `$Before=@()` and no extras. Run that checkout's `rust/native_acceptance/settings_removal/README.md` guest recipe: dedicated Windows Sandbox with a read-only source mapping and networking disabled, exact nonce, pins and uniquely named UI row. In its fresh guest:

```powershell
powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File C:\CrewSettingsSource\Guest.ps1 -Mode settings -FreshSnapshot `
  -Nonce $RunId -GuestSha256 $GuestSha -ContractSha256 $ContractSha -UiSha256 $UiSha
```

Use only the approved UI interaction and collect the JSON verdict and independent trace privately. Retain its JSON in `result.json`, not terminal prompts. The observer binds it to this fresh nonce/run. `settings_removal_observed` with the required exact row and registration transitions, both sentinel flags, no owned payload, and null child exit can yield `settings_fixture_observations_consistent`. No direct fallback: direct and cancel reports are not this route, and the fixture cannot prove a production uninstall. A missing or ambiguous Settings observation does not pass.

## Installed upgrade plus repair

`inputs` is exactly `upstream_plan_sha256`, pinned Upgrade 19 plan at `upstream-plan.json`. Align top case/run to upstream case/upgrade run. Keep `prior.setup`, `current.setup`, `prior.sums`, `current.sums`, `before.json`, `repair.json` (healthy-after-upgrade / damaged-before-repair checkpoint) and `result.json` (Upgrade 19 receipt). The media copies here are never executed. Use the unchanged [Upgrade 19 private preflight and exact commands](../../upgrade_compat/README.md) before upgrade and before damage/repair transitions:

```powershell
python -B -m rust.native_acceptance.upgrade_compat.verify preflight @UpgradeInputs
# Only after successful preflight, perform the authorized upgrade and capture both checkpoint states.
$RepairInputs = @('--repair-checkpoint',$RepairCheckpoint,'--repair-checkpoint-sha256',$RepairSha)
python -B -m rust.native_acceptance.upgrade_compat.verify preflight-repair @UpgradeInputs @RepairInputs
# Only after repair preflight exits 0, perform approved repair and capture the resulting receipt.
$Extras = @('--repair-sha256',$RepairSha) # Final Stage 3 command only, not --preflight
```

`$UpgradeInputs` is the README's `$base` array with the same approved inputs. Keep the before and repair pins, exact observed product/version, prior and current installed inventories, full unrelated watched membership and both protected sentinels. If the current target is lower or identity differs, stop; the upgrade gate must not accept it as rollback.

## Separately authorized installed rollback

Not an in-place downgrade test or a portable ZIP swap. Use only a documented owner-approved restore method that can be observed in this shape; there is no generic rollback command. Existing `offline_lifecycle/runner.py` portable-ZIP results can be retained separately for the same payloads but are not evidence of an installed rollback. This route reuses the inherited lifecycle inventory parser and the Upgrade 19 owned/unrelated-state checks; it does not run the portable swap or the earlier upgrade again.

- `inputs` keys: `scope_id`, `prior`, `current`, `protected`, `current_registration_sha256`, `prior_registration_sha256`, `exit_code`. Role descriptor exact fields: `product_id`, `version`, `media_sha256`, `inventory_sha256` (Upgrade 19 format and same reviewed lineage, prior strictly older). `protected` has exact `shared_runtime` / `user_data` pins. Registration hashes are from independently reviewed exact identity/version registration summaries, not the display name. `exit_code` is the expected observed exit of the approved restore path, not a default. The fresh `scope_id` differs from case/run.
- Before any restore, obtain separately pinned `rollback-approval.json` with keys `schema_version`, `mode`, `plan_sha256`, `case_id`, `run_id`, `scope_id`, `action:"restore_approved_prior"`, `approved:true`. The approval pin is supplied by the authority, not computed from an untrusted bundled approval. `$Extras=@('--approval-sha256',$ApprovalSha)` for both Stage 3 commands. Treat missing authority as blocked. Pin `prior.setup`, `current.setup`, `prior.sums`, `current.sums` by the plan; these are media copies for identity comparison only.
- `before.json` keys: `schema_version`, `mode`, `plan_sha256`, `case_id`, `run_id`, `state`. `state` is snapshot order 1 (current). Snapshot keys: `order`, `scope_id`, `boot_id`, `product_id`, `version`, `registration_sha256`, `files`, `protected`, `reboot_pending`. Observe complete watched regular-file membership, not filtered expected paths. Both states have no pending reboot and the same actual boot. Restore may not alter unrelated files or either sentinel, leave current-only files, or create extra files.
- `result.json` has `process` and `after`. `after` is snapshot order 3 (prior). `process` keys: `order:2`, `run_id`, `action:"restore_approved_prior"`, `image_sha256` (the actually launched approved prior restore image), `exit_code`, `completed:true`, `auto_reboot:false`. If the approved method, exact process image, registration or after-scope cannot be witnessed on the same boot, leave the installed rollback not evaluated instead of casting a portable restore or unattended downgrade as success.
