# Verify offline Setup observations

For Astra: use this read-only command to reconcile a retained single Windows installer and observations collected in an isolated disposable guest. You need Python 3.11+, the separately supplied installer digest, a pinned test plan and a pinned observation record for each case. Do not point it at the operator's live installation.

## Run the synthetic check

From the repository root:

```powershell
python -B -m unittest discover -s rust/native_acceptance/offline_setup -v
```

The suite generates inert bytes and observations in a temporary directory. It exercises the real CLI for all six cases, including contradictory observations and a simulated private-input schema. It does not execute an installer or observe a Windows guest.

## Collect private observations (Astra only)

1. Obtain the retained one-file installer and its independently verified SHA-256. Confirm the installer technology and documented GUI, exit-code, repair, uninstall and restart contracts for those exact bytes. The public draft has a portable stager, not a Setup interface. No installer flags or real exit-code meanings are known here. If an operation, outcome, or no-auto-restart control is undocumented or unavailable, mark the case blocked; do not invent a switch, assume an exit-code convention, or run an installer that might auto-restart.
2. Use a disposable Windows guest with networking disabled before introducing the candidate. Do not pass through host credentials, data, profile directories, or writable host mounts. Use guest-local working copies and a fresh profile. Capture process, network and DNS evidence for the action and its descendants, including attempted loopback; a disconnected NIC alone is not trace evidence. If tracing is unavailable or incomplete, block the case. Record the guest configuration, scope and source separately in private evidence.
3. Start from a known clean application state. Define the exact app scope: owned files and directories, registration/registry entries, shortcuts, and app-specific staging/residue locations. Capture the clean scope fingerprint and seed or identify two pre-existing protected sentinels outside app ownership: the shared runtime and synthetic user data. Use hashes of their deterministic records, including actual bytes and, for shared runtime, the checked registration entries. Do not remove or alter a shared runtime to force the test. Snapshot this state, and also snapshot a separately verified healthy install of the same candidate for repair and uninstall. Restore the appropriate snapshot before every case. Use a new independently supplied run ID for each case and retry, and pin the run plan before the tested action.
4. Observe before, process, and after in that order. Include child completion and check for leftover files, directories, shortcuts and registry entries even if the process exits zero. Compare the before/after sentinel bytes and presence. Record no process for tampered media; do not execute it. Retain the tested media, observations and trace as read-only private artifacts. Record the evidence hash separately at capture/review time; do not derive a new trust pin from a suspect copy.

| Scenario | Reset and test | Evidence required |
| --- | --- | --- |
| `fresh` | Start from the clean app snapshot. Use the documented supported install flow with the guest disconnected, then open the installed app. | Full installed owned-file hashes, registration, and a visible native app window from the exact installed executable. No restart. |
| `repair` | Restore the healthy snapshot. Damage one designated owned file without touching the sentinels; run the documented repair flow. | Before shows only the designated owned file differs. After restores the full expected file hashes and registration. |
| `cancel` | Restore the clean snapshot. Cancel at a documented point in the Setup flow and wait for completion/cleanup. | Cancellation observed; both snapshots have the clean scoped fingerprint, no owned payload and no registration. |
| `tampered` | Restore the clean snapshot. Modify one byte of a disposable installer copy and pin that injection for this run, keeping the retained original unchanged. | The operator's pre-execution integrity gate refuses the altered copy, no process starts, and no scoped changes remain. This is preflight evidence, not an assertion that the installer self-verifies. |
| `reboot_required` | Restore the clean snapshot. Use a documented scenario that requests restart but does not auto-restart. | Same boot before and after; explicit restart required and pending; no launch or completion claim. If Astra elects a manual reboot, record and test post-reboot startup separately before accepting the package. Do not combine that boot change into this case. |
| `uninstall` | Restore the healthy snapshot. Invoke only the documented app uninstaller matching that installed candidate. | Before matches the expected install. After has no owned files or registration and matches the clean scope. Both protected hashes are unchanged; exit zero with either missing fails. |

In the guest, check the proposed media against the original approved installer digest before any Setup process can start. Set `$MediaToCheck` to the guest copy under test (the altered copy for `tampered`). This gate never launches the media:

```powershell
$Actual = (Get-FileHash -LiteralPath $MediaToCheck -Algorithm SHA256 -ErrorAction Stop).Hash.ToLowerInvariant()
if ($InstallerSha -cnotmatch '^[0-9a-f]{64}$' -or $Actual -cne $InstallerSha) { throw 'Setup media not approved. Do not execute.' }
```

## Verify the retained inputs

Supply these PowerShell variables from the approved private run. Use [the version 1 input reference](EVIDENCE.md) to prepare the plan and observation JSON. `$InstallerSha` is the separately supplied SHA-256 of the original single installer, not a hash calculated from the suspect candidate. `$PlanSha`, `$EvidenceSha`, and `$RunId` likewise come from the approved handoff, not from untrusted input files. Do not send these files or local paths to the public mailbox.

```powershell
$Verifier = 'rust/native_acceptance/offline_setup/verify.py'
python -I -B $Verifier --candidate $Installer --candidate-sha256 $InstallerSha --scenario $Scenario --run-id $RunId --plan $Plan --plan-sha256 $PlanSha --evidence $Evidence --evidence-sha256 $EvidenceSha --trace $Trace
```

For `tampered`, keep `$Installer` pointed at the retained original and supply the altered candidate separately:

```powershell
python -I -B $Verifier --candidate $Installer --candidate-sha256 $InstallerSha --scenario tampered --run-id $RunId --plan $Plan --plan-sha256 $PlanSha --evidence $Evidence --evidence-sha256 $EvidenceSha --trace $Trace --media $AlteredCopy
```

Exit 0 reports `observations_consistent` or, for the restart case, `reboot_pending`. Neither accepts the package; `package_accepted` remains false. Exit 2 emits a fixed refusal and no report. Do not mark an unavailable or rejected run passed. The verifier hashes the retained inputs and checks scoped observations; it neither captures nor independently attests to the guest, trace completeness, process identity, file collection or installer behavior. Only Astra can review the raw evidence and accept the actual installer.
