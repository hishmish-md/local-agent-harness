# Windows Settings removal fixture (SOL-B23-SETTINGS-REMOVAL-18)

This is source-only QA for a synthetic per-user app. It does not install or remove the product. No mode operates against an existing app, operator profile, or private installer. The previous Setup verifier and collector are not involved.

## Non-mutating checks

From the repo root in Windows PowerShell 5.1:

```powershell
powershell.exe -NoProfile -NonInteractive -File rust/native_acceptance/settings_removal/Guest.ps1
powershell.exe -NoProfile -NonInteractive -File rust/native_acceptance/settings_removal/SelfTest.ps1
powershell.exe -NoProfile -NonInteractive -File rust/native_acceptance/settings_removal/Test-SettingsUI.ps1
powershell.exe -NoProfile -NonInteractive -File rust/native_acceptance/settings_removal/Guest.ps1 -Mode settings
```

The first two commands exit `0` with `selftest_passed`. They parse the four core scripts and test invented observations and actual no-opt-in guard refusals. The third exercises desktop/window/row selection with synthetic UI Automation nodes, including a visible Settings window when the process reports a zero main-window handle. None opens Settings or creates fixture files or registry keys. The last must exit `3`, `blocked_guest_required`, even in a guest without the required explicit inputs. On a normal host the self-test also confirms that spoofing the child process's `USERNAME` does not authorize it.

## Replay in a fresh disposable guest

Use a supported host that already has Windows Sandbox and an English Windows 11 guest. Do not enable hypervisor features or change host policy for this test. Do not use a regular Windows desktop. From the **clean checkout of the target commit**, calculate independent expected source digests before launch:

```powershell
$d = (Resolve-Path 'rust/native_acceptance/settings_removal').Path
'Guest.ps1','Contract.ps1','SettingsUI.ps1' | ForEach-Object {
    $hash = Get-FileHash -LiteralPath (Join-Path $d $_) -Algorithm SHA256
    '{0} {1}' -f $_,$hash.Hash.ToLowerInvariant()
}
```

Save the following as a `.wsb` file **outside the checkout**, with `ABSOLUTE_SOURCE_DIR` replaced by the XML-escaped value of `$d`. Map only this source folder. Do not add other shares, paste private data, or reuse a guest profile. Open the `.wsb` file on the supported host. Close the whole Sandbox and reopen this configuration for **each** of the three journeys; a reboot alone is not a fresh guest.

```xml
<Configuration>
  <Networking>Disable</Networking>
  <ClipboardRedirection>Disable</ClipboardRedirection>
  <PrinterRedirection>Disable</PrinterRedirection>
  <AudioInput>Disable</AudioInput>
  <VideoInput>Disable</VideoInput>
  <MappedFolders>
    <MappedFolder>
      <HostFolder>ABSOLUTE_SOURCE_DIR</HostFolder>
      <SandboxFolder>C:\CrewSettingsSource</SandboxFolder>
      <ReadOnly>true</ReadOnly>
    </MappedFolder>
  </MappedFolders>
</Configuration>
```

Inside **each new Sandbox**, open the 64-bit Windows PowerShell console as the standard Sandbox session user. Transcribe the three lowercase digests from the clean checkout (do not self-pin substituted guest bytes). Use `settings` on the first run, `cancel` on the second, and `direct` on the third:

```powershell
$guestPin = '<Guest.ps1 SHA-256>'
$contractPin = '<Contract.ps1 SHA-256>'
$uiPin = '<SettingsUI.ps1 SHA-256>'
$nonce = [guid]::NewGuid().ToString('N')
$mode = 'settings'
powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File C:\CrewSettingsSource\Guest.ps1 -Mode $mode -FreshSnapshot -Nonce $nonce -GuestSha256 $guestPin -ContractSha256 $contractPin -UiSha256 $uiPin
$LASTEXITCODE
```

`-FreshSnapshot` attests that the operator has started a new disposable guest with the config above. The runner checks account, build, local guest profile, absence of a reported connected non-loopback network adapter, exact mount and source hashes. Those checks do **not** certify the hypervisor, freshness, or network isolation independently. Recompute all three source pins from the corrected revision before replay. Discovery checks desktop UI Automation children, Settings process ownership (including a hosted frame), the Installed apps heading, the exact search value, and ListItem/DataItem rows. A provider that exposes no supported row type is not a positive match. `RemoteSigned` applies only to the PowerShell process in the guest. If a probe or script execution is blocked, record the blocker and stop; do not loosen host policies.

## Frame ownership fallback

When UI Automation does not identify a `SystemSettings` descendant, the helper checks Win32 children of that exact visible `ApplicationFrameHost` frame. It rechecks the frame PID and root and requires a `SystemSettings` PID on a real descendant rooted at that same HWND. It does not search other frames for a matching process or send any input. The heading, exact search, unique nonce row and named confirmation guards are unchanged. `Test-SettingsUI.ps1` exercises simulated same-frame and wrong-frame/process cases, plus real Win32 enumeration of hidden test windows. No real Settings uninstall is performed by the tests.

## Expected observations

- `settings`: the script registers the nonce-specific entry in the guest's current-user uninstall registry, then opens Installed apps. Search for the printed full synthetic name. Do not touch a row until the script reports **one** exact match and you visually verify it. In that row only, open its menu, select Uninstall, and confirm in Settings. Type the witness phrase only if you performed those clicks. Close Settings completely when prompted; reopen and repeat the search. Exit `0`, `settings_removal_observed`: exact visible row count `1 → 0`, registration `1 → 0`, owned directory absent, completion marker present, both separate sentinel digests unchanged. Child exit remains unknown (`null`); the Settings route does not receive a child process handle.
- `cancel`: open the same row's confirmation and dismiss it **without confirming**. If you cannot find or dismiss the confirmation safely, stop. Close, reopen, and repeat the search. Exit `0`, `settings_cancelled_observed`: row and registration remain, owned payload bytes match, no fixture-completion or unexpected-launch marker, both sentinel digests unchanged. Cancellation not witnessed is not cancellation evidence.
- `direct`: optional guest-only control on a fresh fixture. It invokes the synthetic hook using a separate route marker and flag and never opens Settings. Exit `0`, `direct_control_only`, with child exit `0`, registration and payload gone, and unchanged sentinels. No UI states or UI acceptance are claimed. Do not execute the registered command manually or as a fallback for a failed Settings run.

Exit `2` means a refused or inconsistent journey. Exit `3` means prerequisites or observation are unavailable; report it as blocked, not successful. On any failure, close the disposable guest rather than attempting cleanup on the host. Partial fixture state may remain until the guest is discarded. The script never recursively deletes directories or enumerates applications outside the current-user uninstall registry and the one Settings window. It only compares exact names and does not log unrelated entries. The verdict combines an operator's Settings-action witness, read-only UI Automation of the visible list and search, guest registry state, a source-pinned hook marker, and hashes of invented sentinel files. It is not tamper-proof process provenance, a guarantee across Windows builds/locales, or evidence about production Setup. Publish only fixed verdicts, counts, and exit codes; no local paths, nonce, raw traces, or screenshots.

Microsoft references: [Windows Sandbox configuration](https://learn.microsoft.com/en-us/windows/security/application-security/application-isolation/windows-sandbox/windows-sandbox-configure-using-wsb-file), [Windows Sandbox overview](https://learn.microsoft.com/en-us/windows/security/application-security/application-isolation/windows-sandbox/), and [Launch Windows Settings](https://learn.microsoft.com/en-us/windows/apps/develop/launch/launch-settings) (`ms-settings:appsfeatures`).
