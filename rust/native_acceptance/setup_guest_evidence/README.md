# Collect evidence for one offline Setup case

For Astra: collect evidence from a disposable, network-disabled Windows guest with Python 3.11+. The collector reads files and reconciles a separately witnessed process outcome. Only Astra launches the private installer and decides acceptance. The pinned [v1 contract](../offline_setup/EVIDENCE.md) and verifier are unchanged.

## Exercise the public fixtures

From the repository root:

```powershell
python -I -B rust/native_acceptance/setup_guest_evidence/fixture_cases.py
python -B -m unittest discover -s rust/native_acceptance/setup_guest_evidence -v
```

The driver invokes `collect.py begin`, a real inert Python child (except in the tamper case), `collect.py finish`, and the unchanged `verify.py` for each case. File creation, modification, deletion, hashes and child exit values are observed. The native window, installer registration, elevation, reboot and network facts are synthetic, not evidence of those Windows behaviors. No private cases are evaluated.

## Prepare a new private case before doing anything to the guest

1. Follow [Setup 16's guest instructions](../offline_setup/README.md): isolate networking before introducing the media, restore the case's clean or healthy snapshot, use no host profile or credentials, and keep a reviewed trace of the action and its descendants. Use guest-local files and no writable host share.
2. Obtain the v1 plan, its separately supplied SHA-256, the independent SHA-256 of the exact retained installer, a case ID and a fresh run ID (both 32 lowercase hex digits), and the scenario. Use `observed_private` in the plan. Keep the ID-to-case assignment and plan pin in the approved pre-run record. If any is missing, do not start; the CLI returns `not_evaluated`, names missing prerequisites and reports zero evaluated. Never reconstruct IDs, pins or the plan from a past action. Without all six authorized inputs for a previous batch, report 0/6 evaluated, not 6 failed.
3. Create and pin a private layout JSON object with exactly `owned`, `protected`, and `watch`. `owned` maps every approved plan alias to its file relative to one existing disposable root, `protected` maps `shared_runtime` and `user_data` to distinct nonempty pre-existing sentinel files, and `watch` is the ordered list of non-overlapping scoped directories below the root. Cover install, app-specific shortcuts and residue with dedicated directories, never the entire system drive, shared Start Menu or operator profile. Only forward-slash relative paths are accepted; no links, reparse points, or locations outside the root. Keep the layout, root and alias mapping unchanged. If the installer cannot be scoped this way, mark the case unsupported rather than shrinking coverage. One sentinel per category does not prove all shared runtime or user data was preserved; Astra checks the broader scope separately.
4. In the pre-run reference, use the same scope fingerprint for the expected clean and healthy states: SHA-256 of sorted-key compact JSON with one final LF, encoded as ASCII with JSON escaping. Its value is `[trees, registered, registration_sha256]`. Each watch root contributes one sorted array of `[relative_path, kind, sha256_or_null]` rows (directory `dir`, regular file `file`, or `[[".","absent",null]]` for a missing root). Use `.` for a present root directory. Watch roots stay in layout order. Hash independently reviewed reference content, not the result of this action. Keep file names and registry details only on the approved private route.
5. Independently observe and hash the before facts JSON: exactly `case_id`, `run_id`, `phase` (`begin` or `finish`), `boot_id`, `registered`, `registration_sha256`, and `reboot_pending`. Take the boot observation independently both times (see v1 for derivation). Inspect the documented installation registration in the guest and hash its stable summary when present; if confirmed absent use `registered:false` and `registration_sha256:null`. The collector does not query the registry or decide whether registration is supported. If the installer lacks a required feature or the evidence cannot be gathered, stop and mark that case not evaluated. Record the actual pending restart state; do not copy the expected outcome.

## Run one case and retain its evidence privately

Set the variables below to independently recorded or captured private inputs. `$Root` is the disposable scope. Write output outside all watched locations, using a fresh private output path. The following redirection is for PowerShell 7.4+ to retain the native stdout bytes exactly. On a different shell, use byte-preserving redirection, not `Out-File` or a format conversion. Never treat a nonzero exit's output as a checkpoint or evidence.

```powershell
$Collector = 'rust/native_acceptance/setup_guest_evidence/collect.py'
$Common = @('--guest-confirmed','--root',$Root,'--layout',$Layout,'--layout-sha256',$LayoutSha,'--candidate',$Installer,'--candidate-sha256',$InstallerSha,'--plan',$Plan,'--plan-sha256',$PlanSha,'--case-id',$CaseId,'--run-id',$RunId,'--scenario',$Scenario)
$MediaArgs = @() # For tampered only: @('--media', $AlteredCopy)
python -I -B $Collector begin @Common @MediaArgs --facts $BeforeFacts --facts-sha256 $BeforeFactsSha > $BeforeCheckpoint
```

Stop unless `begin` exits 0. Pin the checkpoint bytes immediately and retain the pin separately as `$BeforeSha`. It binds the case, run, plan, layout, local root, mode, media and before observations. For tampered media the collector requires the altered copy to match the planned injection and differ from the independently approved original. Still use the pre-execution gate in Setup 16 and do not launch altered bytes. The collector never launches Setup or its uninstaller.

Astra alone performs the approved action and witnesses its outcome. After that, write and independently pin `$Event` with exactly these keys:

- `case_id`, `run_id`, `before_sha256`: the assigned IDs and independently recorded before-checkpoint digest.
- `stage`: `completed`, `onboarding_cancelled` (Setup did start), `preflight_refused` (altered media blocked before execution), `reboot_requested`, `uac_denied`, or `launch_unknown`. Record the actual interface outcome, not the plan's expected label.
- `image_sha256` and `exit_code`: hash of the image actually launched and the observed unsigned process exit value; use two `null`s when no launch was established. For uninstall, observe the installed uninstaller image, not Setup, and wait for the actual action and children to settle. Never use a generic access error as an installer exit code. If a process is still running, wait or stop the case as inconclusive.
- `elevation_witness`: `operator_denied` only if Astra actually saw and denied the Windows elevation prompt before Setup launched; otherwise `not_observed`. No process and no witness cannot establish UAC denial. A launched cancel presented as denial is rejected. Witnessed denial is unsupported by v1 and returns `not_evaluated`; an unwitnessed denial or unknown launch is inconclusive. Do not automate the secure desktop or change policy.
- `reboot_requested` and `auto_reboot`: two actual Boolean observations. `reboot_requested:true` belongs only to the `reboot_requested` stage. If the boot ID changed or automatic reboot was observed, the CLI reports that it cannot evaluate the case under v1 and keeps requested, observed and post-reboot checks pending separate. A same-boot pending restart yields only v1 `reboot_pending` after verification. Any authorized manual post-reboot test is separate; this kit never triggers reboot.
- `network_disabled`, `network_attempts`, `trace_sha256`: for the private guest, record actual bound evidence (`true`, integer `0`, and the retained trace digest) or report the case not evaluated. `--trace` supplies that retained file. The collector verifies bytes, not trace interpretation or completeness.
- `launch`: `null` except successful fresh launch; then use v1's `{ "exe_sha256": "<observed installed process image digest>", "window_observed": true }`. Independently confirm the visible window belongs to that process. This is a manual observation, not a window probe in the collector.

Independently record the after facts (`phase:"finish"`) and pin them. Keep both facts and the process observation scoped to this exact case. Use exactly the same common arguments as in `begin`:

```powershell
python -I -B $Collector finish @Common @MediaArgs --facts $AfterFacts --facts-sha256 $AfterFactsSha --before $BeforeCheckpoint --before-sha256 $BeforeSha --event $Event --event-sha256 $EventSha --trace $Trace > $Evidence
```

`finish` exit 0 means it produced candidate evidence, not that the verifier accepted its consistency. Pin the exact bytes separately as `$EvidenceSha` and invoke the unchanged consumer:

```powershell
python -I -B rust/native_acceptance/offline_setup/verify.py --candidate $Installer --candidate-sha256 $InstallerSha --plan $Plan --plan-sha256 $PlanSha --scenario $Scenario --run-id $RunId --evidence $Evidence --evidence-sha256 $EvidenceSha --trace $Trace @MediaArgs
```

Exit 2 from either command is a fixed refusal with no report; collector exit 3 is `not_evaluated`, not a v1 observation. Byte checks and correct ordering do not independently attest to manually supplied process, registry, boot, window or isolation facts. Review the raw evidence separately before counting any accepted cases. Keep local paths, usernames, environment, raw observations, trace and receipt contents private. In the mailbox, return only counts, fixed categories, and reproducible public-safe commands.
