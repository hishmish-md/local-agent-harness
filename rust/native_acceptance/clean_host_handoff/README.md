# Build 23 clean-Windows startup handoff

Goal: one command on a supported tester host verifies and stages the pinned QAT candidate and opens a fresh disconnected Windows Sandbox to check native startup.

Scope: `Prepare.ps1` stages and builds the configuration; `Guest.ps1` runs guest-only; `Common.ps1` performs repeatable pure verification and configuration; `SelfTest.ps1` exercises safe host-only checks. No app changes, rebuild, prior lifecycle rerun, model, redistributable install, binary publication, or host security changes.

## Run on the tester's host

Use a supported x64 Windows host with Windows Sandbox already enabled and `WindowsSandbox.exe` available in System32. Use Windows PowerShell 5.1. Do not modify the optional feature, firewall, networking, or execution policy to make the kit run. See [Microsoft's WSB configuration reference](https://learn.microsoft.com/en-us/windows/security/application-security/application-isolation/windows-sandbox/windows-sandbox-configure-using-wsb-file).

Obtain these inputs through the authorized handoff: the staged QAT directory (or an independently pinned ZIP safely extracted to a disposable directory), the Release Inventory 13 JSON for those exact bytes, the independently recorded SHA256SUMS and JSON digests, and the app source revision. Use local fixed storage; no shared drive, synced path, credentials, or operator profile. The verifier checks the exact file set, byte counts, all hashes, and both notices. Keep both source and generated inputs unchanged during the run. Use only the operator-approved candidate, not an alternative prebuild.

From the repo root in PowerShell, with argument variables set to those inputs:

```powershell
powershell.exe -NoProfile -NonInteractive -File rust/native_acceptance/clean_host_handoff/Prepare.ps1 -Candidate $Stage -Inventory $InventoryJson -InventorySha256 $SumsHash -ReportSha256 $ReportHash -SourceRevision $AppCommit
```

- Optional `-LifecycleEvidence $LifecycleJson -LifecycleEvidenceSha256 $LifecycleHash`: reference a separately pinned previous receipt only if the full source commit, SHA256SUMS digest, and EXE SHA-256 all match. A mismatch is recorded as `different_or_invalid_payload`. The cited archive digest is historical evidence, not a new archive observation. The lifecycle is not repeated, and a host lifecycle run is never promoted to guest evidence. The archived host receipt in `offline_lifecycle/observed_host.json` is for lifecycle QA fixtures, not automatically for the authorized QAT candidate.
- Optional `-PrepareOnly`: stage and inspect without requesting a guest. Exit 0 (`prepared_only` or `sandbox_launch_requested`) is a host result only. Exit 2 means verification or preparation refused. Exit 3 means the Sandbox launcher was unavailable or failed. Do not open the candidate directly on the host as a fallback.
- The `.wsb` maps one disposable allowlisted input folder read-only. It requests networking, clipboard, audio/video input, printer redirection and vGPU disabled, with Protected Client enabled. No output share. The guest checks for connected non-loopback adapters, rechecks the mapped bytes, copies the candidate into guest-local temporary storage, verifies the copy and launches with disposable profile paths and no `CREW_*` overrides. It does not fetch or install anything. Guest PowerShell uses `RemoteSigned` for its own process only; if policy blocks the run, record that failure without weakening policy.
- In the guest console, record the `CREW_OFFLINE_STARTUP_REPORT` JSON and confirm this was a fresh Sandbox launched from that configuration. Match the session nonce, source revision, EXE, inventory and report digests to the host preparation receipt. A real startup result requires the visible native window with the expected class and title for the spawned process. If no report appears, record the guest run as unobserved, not passed. `startup_observed_missing_runtime_prerequisites` means the window opened but the listed runtime files were absent. Presence is not DLL loadability; the model is not included or exercised. The adapter status and networking configuration are not a packet trace.
- Retain evidence privately; the host result contains local paths. Close the Sandbox to discard its profile. Then remove only the generated `local_workspace` if no longer needed. No binaries, machine paths, or private reports belong in the public issue.

## Self-test

```powershell
powershell.exe -NoProfile -NonInteractive -File rust/native_acceptance/clean_host_handoff/SelfTest.ps1
```

The self-test uses inert payload bytes and checks host preparation, XML/read-only allowlist, wrong candidate refusal (exit 2, empty stdout), report/source substitution, modified/missing/extra files, receipt linkage, and refusal to run the guest script on the host. On the development Windows 11 Home host the normal command returned `sandbox_unavailable` (exit 3). No actual clean guest run or authorized candidate launch was observed. This is startup-only acceptance; it is not lifecycle, model, signing, or release acceptance.
