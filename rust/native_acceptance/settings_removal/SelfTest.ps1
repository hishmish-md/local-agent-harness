$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. (Join-Path $PSScriptRoot 'Contract.ps1')
function Assert-Equal($actual, $expected) { if ($actual -cne $expected) { throw "Unexpected fixture verdict: $actual" } }
function Sample {
    @{ route='fixture'; action='remove'; registry_before=1; exact_before=1; identity_confirmed=$true;
       ui_witness=$true; refreshed=$true; exact_after=0; registry_after=0; payload_present=$false;
       child_exit=0; marker=$true; user_before=('a'*64); user_after=('a'*64);
       shared_before=('b'*64); shared_after=('b'*64) }
}
$passes = 0
function Case([string]$Label, [string]$Expected, [hashtable]$Change = @{}) {
    $evidence = Sample
    foreach ($key in $Change.Keys) { $evidence[$key] = $Change[$key] }
    $actual = Measure-Removal $evidence
    if ($actual -cne $Expected) { throw "[$Label] expected $Expected, observed $actual" }
    $script:passes++
}
Case 'synthetic removal' 'fixture_consistent'
Case 'synthetic cancellation' 'fixture_cancel_consistent' @{action='cancel'; exact_after=1; registry_after=1;
    payload_present=$true; marker=$false; child_exit=$null}
# These check the verdict logic with invented events; they are not guest runs.
Case 'synthetic Settings-route observation' 'settings_removal_observed' @{route='settings'; child_exit=$null}
Case 'synthetic Settings-route cancellation' 'settings_cancelled_observed' @{route='settings'; action='cancel';
    exact_after=1; registry_after=1; payload_present=$true; marker=$false; child_exit=$null}
Case 'different registry identity' 'wrong_or_ambiguous_entry' @{identity_confirmed=$false}
Case 'wrong visible entry' 'wrong_or_ambiguous_entry' @{exact_before=0}
Case 'duplicate visible entry' 'wrong_or_ambiguous_entry' @{exact_before=2}
Case 'duplicate registration' 'wrong_or_ambiguous_entry' @{registry_before=2}
Case 'missing UI witness' 'missing_ui_witness' @{route='settings'; ui_witness=$false; child_exit=$null}
Case 'stale page' 'stale_or_wrong_list' @{refreshed=$false}
Case 'same entry reappeared' 'stale_or_wrong_list' @{exact_after=1}
Case 'exit zero with residual payload' 'residual_owned_state' @{payload_present=$true}
Case 'exit zero with residual registration' 'residual_owned_state' @{registry_after=1}
Case 'missing fixture completion' 'missing_fixture_completion' @{marker=$false}
Case 'cancellation changed payload' 'cancel_changed_state' @{action='cancel'; exact_after=1; registry_after=1;
    payload_present=$false; marker=$false; child_exit=$null}
Case 'cancellation had execution' 'cancel_changed_state' @{action='cancel'; exact_after=1; registry_after=1;
    payload_present=$true; marker=$true; child_exit=$null}
Case 'not a Boolean' 'invalid_evidence' @{ui_witness='false'}
Case 'not an integer' 'invalid_evidence' @{exact_before='1'}
Case 'bad route' 'invalid_evidence' @{route=@('fixture')}
Case 'extra evidence key' 'invalid_evidence' @{another=$true}
Case 'no before pin' 'sentinel_before_invalid' @{user_before=$null}
Case 'same sentinel pin' 'sentinel_before_invalid' @{shared_before=('a'*64); shared_after=('a'*64)}
Case 'lost user sentinel' 'sentinel_changed' @{user_after=$null}
Case 'lost shared sentinel' 'sentinel_changed' @{shared_after=$null}
Case 'changed user sentinel' 'sentinel_changed' @{user_after=('c'*64)}
Case 'changed shared sentinel' 'sentinel_changed' @{shared_after=('c'*64)}
Case 'direct never counts as Settings' 'direct_control_only' @{route='direct'; exact_before=$null; exact_after=$null;
    ui_witness=$false; refreshed=$false}
Case 'direct nonzero' 'direct_exit_failed' @{route='direct'; exact_before=$null; exact_after=$null;
    ui_witness=$false; refreshed=$false; child_exit=5}
Case 'direct with fabricated UI witness' 'invalid_evidence' @{route='direct'; exact_before=$null; exact_after=$null;
    refreshed=$false}
Case 'Settings cannot claim an unwitnessed exit' 'invalid_evidence' @{route='settings'}

# Parse every delivered script without starting the UI or creating files/keys.
foreach ($file in @('Guest.ps1','Contract.ps1','SettingsUI.ps1','SelfTest.ps1')) {
    $tokens = $null; $parseErrors = $null
    [void][System.Management.Automation.Language.Parser]::ParseFile((Join-Path $PSScriptRoot $file), [ref]$tokens, [ref]$parseErrors)
    Assert-Equal $parseErrors.Count 0
}

# Real entry points must reject incomplete opt-in in any environment. On a
# normal host, also try complete opt-in with a spoofed child environment name.
$guests = 0
$engine = Join-Path $PSHOME 'powershell.exe'
$guest = Join-Path $PSScriptRoot 'Guest.ps1'
foreach ($mode in @('settings','cancel','direct','hook')) {
    $output = & $engine -NoProfile -NonInteractive -File $guest -Mode $mode
    $code = $LASTEXITCODE
    Assert-Equal $code 3
    $result = $output | ConvertFrom-Json
    Assert-Equal $result.route $mode
    Assert-Equal $result.verdict 'blocked_guest_required'
    $guests++
}
if ([Environment]::UserName -ine 'WDAGUtilityAccount') {
    $pin = 'a'*64; $nonce = 'a'*32
    $info = New-Object Diagnostics.ProcessStartInfo
    $info.FileName = $engine
    $info.Arguments = "-NoProfile -NonInteractive -File `"$guest`" -Mode settings -FreshSnapshot -Nonce $nonce -GuestSha256 $pin -ContractSha256 $pin -UiSha256 $pin"
    $info.UseShellExecute = $false
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $info.EnvironmentVariables['USERNAME'] = 'WDAGUtilityAccount'
    $process = [Diagnostics.Process]::Start($info)
    try {
        $output = $process.StandardOutput.ReadToEnd()
        $err = $process.StandardError.ReadToEnd()
        $process.WaitForExit()
        Assert-Equal $process.ExitCode 3
        Assert-Equal $err ''
        $result = $output | ConvertFrom-Json
        Assert-Equal $result.route 'settings'
        Assert-Equal $result.verdict 'blocked_guest_required'
        $guests++
    } finally { $process.Dispose() }
}

[Console]::WriteLine((ConvertTo-Json -Compress -InputObject ([ordered]@{schema_version=1;route='fixture';
    verdict='selftest_passed';verdict_cases=$passes;guest_guard_cases=$guests;parsed_scripts=4;
    settings_actions_observed=0;direct_uninstalls_observed=0})))
