[CmdletBinding()]
param(
    [ValidateSet('selftest','settings','cancel','direct','hook')][string]$Mode = 'selftest',
    [string]$Nonce = '',
    [string]$GuestSha256 = '',
    [string]$ContractSha256 = '',
    [string]$UiSha256 = '',
    [switch]$DirectControl,
    [switch]$FreshSnapshot
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$Source = 'C:\CrewSettingsSource'
$RegistryParent = 'Software\Microsoft\Windows\CurrentVersion\Uninstall'
$Utf8 = New-Object Text.UTF8Encoding($false)

function Emit([string]$Route, [string]$Verdict, [hashtable]$Evidence) {
    $report = [ordered]@{schema_version=1;route=$Route;verdict=$Verdict}
    if ($null -ne $Evidence) {
        foreach ($field in @('action','exact_before','exact_after','registry_before','registry_after',
            'ui_witness','refreshed','payload_present','child_exit','marker')) { $report[$field] = $Evidence[$field] }
        foreach ($kind in @('user','shared')) {
            $report["${kind}_unchanged"] = $null -ne $Evidence["${kind}_before"] -and
                $Evidence["${kind}_before"] -ceq $Evidence["${kind}_after"]
        }
    }
    [Console]::WriteLine((ConvertTo-Json -Compress -InputObject $report))
}

if ($Mode -ceq 'selftest') {
    & (Join-Path $PSScriptRoot 'SelfTest.ps1')
    exit 0
}

# This is intentionally restricted to the standard Windows Sandbox account and
# dedicated source mount. It does not claim to attest virtualization or freshness.
if ($env:OS -cne 'Windows_NT' -or $env:USERNAME -ine 'WDAGUtilityAccount' -or
    [Environment]::UserName -ine 'WDAGUtilityAccount' -or -not [Environment]::Is64BitProcess -or -not $FreshSnapshot -or
    $Nonce -cnotmatch '\A[0-9a-f]{32}\z' -or $GuestSha256 -cnotmatch '\A[0-9a-f]{64}\z' -or
    $ContractSha256 -cnotmatch '\A[0-9a-f]{64}\z' -or $UiSha256 -cnotmatch '\A[0-9a-f]{64}\z' -or
    ($DirectControl -and $Mode -cne 'hook')) {
    Emit $Mode 'blocked_guest_required'
    exit 3
}

function Digest([string]$Path) {
    if (-not [IO.File]::Exists($Path)) { return $null }
    $item = Get-Item -LiteralPath $Path -Force
    if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'unsafe_fixture_path' }
    (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

try {
    $os = Get-CimInstance Win32_OperatingSystem
    if ([int]$os.BuildNumber -lt 22000) { throw 'guest_environment_unavailable' }
    $active = @(Get-CimInstance Win32_NetworkAdapter | Where-Object { $_.NetConnectionStatus -eq 2 -and $_.InterfaceIndex -gt 1 })
    if ($active.Count -ne 0) { throw 'guest_network_present' }
    $base = [Environment]::GetFolderPath('LocalApplicationData')
    $expectedBase = Join-Path (Join-Path $env:SystemDrive 'Users\WDAGUtilityAccount') 'AppData\Local'
    if ($base -ine $expectedBase -or -not [IO.Directory]::Exists($Source)) { throw 'guest_environment_unavailable' }
    for ($p = Get-Item -LiteralPath $base; $null -ne $p; $p = $p.Parent) {
        if ($p.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'unsafe_fixture_path' }
    }
    $root = Join-Path $base "CrewSettings18-$Nonce"
    $guestSource = Join-Path $Source 'Guest.ps1'
    $contractSource = Join-Path $Source 'Contract.ps1'
    $uiSource = Join-Path $Source 'SettingsUI.ps1'
    if ((Digest $guestSource) -cne $GuestSha256 -or (Digest $contractSource) -cne $ContractSha256 -or
        (Digest $uiSource) -cne $UiSha256 -or $PSCommandPath -ine $guestSource) { throw 'fixture_source_mismatch' }
    . $contractSource
    $name = "Crew Settings Fixture $Nonce"
    $publisher = 'Crew Workbench synthetic QA'
    $keyName = "CrewSettings18-$Nonce"
    $owned = Join-Path $root 'owned'
    $payload = Join-Path $owned 'inert.txt'
    $userDir = Join-Path $root 'user-data'
    $sharedDir = Join-Path $root 'shared-runtime'
    $user = Join-Path $userDir 'sentinel.txt'
    $shared = Join-Path $sharedDir 'sentinel.txt'
    $armed = Join-Path $root 'armed.txt'
    $done = Join-Path $root 'completed.txt'
    $unexpected = Join-Path $root 'unexpected-launch.txt'
    $engine = Join-Path $env:windir 'System32\WindowsPowerShell\v1.0\powershell.exe'
    $hookArgs = "-NoProfile -NonInteractive -ExecutionPolicy RemoteSigned -File `"$guestSource`" -Mode hook -Nonce $Nonce -GuestSha256 $GuestSha256 -ContractSha256 $ContractSha256 -UiSha256 $UiSha256 -FreshSnapshot"
    $command = "`"$engine`" $hookArgs"

    function Write-Fixed([string]$Path, [string]$Content) {
        $s = [IO.File]::Open($Path, 'CreateNew', 'Write', 'None')
        try { $bytes = $Utf8.GetBytes($Content); $s.Write($bytes, 0, $bytes.Length) } finally { $s.Dispose() }
    }

    function Read-RegistryIdentity {
        $parent = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($RegistryParent)
        if ($null -eq $parent) { return @{count=0;exact=$false;exists=$false} }
        try {
            $exact = $false; $exists = $false; $matches = 0
            foreach ($child in $parent.GetSubKeyNames()) {
                $entry = $parent.OpenSubKey($child)
                if ($null -eq $entry) { throw 'registry_inconclusive' }
                try {
                    $display = $entry.GetValue('DisplayName', $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
                    if ($display -is [string] -and $display -ceq $name) { $matches++ }
                    if ($child -ieq $keyName) {
                        $exists = $true
                        $exact = Test-RegistryFields $entry $child
                    }
                } finally { $entry.Dispose() }
            }
            return @{count=$matches;exact=$exact;exists=$exists}
        } finally { $parent.Dispose() }
    }

    function Assert-FixtureDirectories([string[]]$Directories) {
        foreach ($dir in $Directories) {
            $item = Get-Item -LiteralPath $dir -Force
            if (-not $item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'unsafe_fixture_path' }
        }
    }

    $registration = @{'DisplayName'=$name; 'Publisher'=$publisher; 'DisplayVersion'='1.0'; 'UninstallString'=$command}
    function Test-RegistryFields($Entry, [string]$Child) {
        if ($Child -cne $keyName -or $Entry.SubKeyCount -ne 0 -or $Entry.ValueCount -ne $registration.Count) { return $false }
        foreach ($field in $registration.Keys) {
            if ($Entry.GetValueNames() -cnotcontains $field -or
                $Entry.GetValueKind($field) -ne [Microsoft.Win32.RegistryValueKind]::String -or
                $Entry.GetValue($field) -cne $registration[$field]) { return $false }
        }
        return $true
    }

    function Assert-ExactFixture {
        $row = Read-RegistryIdentity
        Assert-FixtureDirectories @($root,$owned)
        if ($row.count -ne 1 -or -not $row.exact -or (Digest $payload) -cne $payloadPin) { throw 'wrong_or_ambiguous_entry' }
    }

    $payloadText = "inert synthetic payload $Nonce"
    $hasher = [Security.Cryptography.SHA256]::Create()
    try { $payloadPin = [BitConverter]::ToString($hasher.ComputeHash($Utf8.GetBytes($payloadText))).Replace('-','').ToLowerInvariant() }
    finally { $hasher.Dispose() }

    if ($Mode -ceq 'hook') {
        Assert-ExactFixture
        $armItem = Get-Item -LiteralPath $armed -Force
        if ($armItem.PSIsContainer -or $armItem.Length -gt 16 -or
            ($armItem.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
            [IO.File]::Exists($done)) { throw 'fixture_not_armed' }
        $route = [IO.File]::ReadAllText($armed)
        if ($route -ceq 'cancel' -and -not $DirectControl) {
            Write-Fixed $unexpected 'unexpected uninstall launch'
            throw 'cancel_changed_state'
        }
        $expectedRoute = if ($DirectControl) { 'direct' } else { 'settings' }
        if ($route -cne $expectedRoute) { throw 'fixture_not_armed' }
        $children = @(Get-ChildItem -LiteralPath $owned -Force)
        if ($children.Count -ne 1 -or $children[0].Name -cne 'inert.txt') { throw 'residual_owned_state' }
        [IO.File]::Delete($payload)
        [IO.Directory]::Delete($owned, $false)
        $parent = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($RegistryParent, $true)
        try { $parent.DeleteSubKey($keyName, $true) } finally { $parent.Dispose() }
        Write-Fixed $done $route
        exit 0
    }

    $collision = Read-RegistryIdentity
    if ($collision.exists -or $collision.count -ne 0 -or (Test-Path -LiteralPath $root)) { throw 'fixture_not_fresh' }
    New-Item -ItemType Directory -Path $root | Out-Null
    New-Item -ItemType Directory -Path $owned | Out-Null
    New-Item -ItemType Directory -Path $userDir | Out-Null
    New-Item -ItemType Directory -Path $sharedDir | Out-Null
    Assert-FixtureDirectories @($root,$owned,$userDir,$sharedDir)
    Write-Fixed $payload $payloadText
    Write-Fixed $user "synthetic user data $Nonce"
    Write-Fixed $shared "synthetic shared runtime sentinel $Nonce"
    $userBefore = Digest $user
    $sharedBefore = Digest $shared
    $entry = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("$RegistryParent\$keyName")
    try {
        foreach ($field in $registration.Keys) {
            $entry.SetValue($field, $registration[$field], [Microsoft.Win32.RegistryValueKind]::String)
        }
    } finally { $entry.Dispose() }
    Assert-ExactFixture
    $data = @{route='settings';action='remove';registry_before=1;exact_before=$null;identity_confirmed=$true;
        ui_witness=$false;refreshed=$false;exact_after=$null;registry_after=0;payload_present=$true;
        child_exit=$null;marker=$false;user_before=$userBefore;user_after=$null;shared_before=$sharedBefore;shared_after=$null}

    if ($Mode -ceq 'direct') {
        $data.route = 'direct'
        Write-Fixed $armed 'direct'
        $data.child_exit = (Start-Process -FilePath $engine -ArgumentList "$hookArgs -DirectControl" -Wait -PassThru).ExitCode
    } else {
        if ($Mode -ceq 'cancel') { $data.action = 'cancel' }
        . $uiSource
        Open-InstalledApps
        Write-Host "In Installed apps, search for this exact synthetic name: $name"
        Write-Host 'Do not open a row menu yet. Switch back here when the search settles.'
        if ((Read-Host 'Type CHECK to verify the filtered Settings view') -cne 'CHECK') { throw 'missing_ui_witness' }
        $data.exact_before = Get-ExactSettingsCount $name
        if ($data.exact_before -ne 1) { throw 'wrong_or_ambiguous_entry' }
        Assert-ExactFixture
        Write-Host "UI Automation found one exact Settings entry. Verify the single row visually: $name"
        if ($Mode -ceq 'cancel') {
            Write-Fixed $armed 'cancel'
            Write-Host 'On that row only, open the uninstall confirmation and dismiss it. Do NOT confirm Uninstall.'
        } else {
            Write-Fixed $armed 'settings'
            Write-Host 'On that row only, choose Uninstall and confirm in Settings. Do not use any command line to uninstall.'
        }
        $expected = if ($Mode -ceq 'cancel') { 'CANCELLED IN SETTINGS' } else { 'CONFIRMED IN SETTINGS' }
        if ((Read-Host "After the action, type $expected") -cne $expected) { throw 'missing_ui_witness' }
        $data.ui_witness = $true
        if ($Mode -cne 'cancel') {
            $timer = [Diagnostics.Stopwatch]::StartNew()
            while (-not [IO.File]::Exists($done) -and $timer.Elapsed.TotalSeconds -lt 20) { Start-Sleep -Milliseconds 200 }
        }
        if ((Read-Host 'Close Settings completely, then type CLOSED') -cne 'CLOSED') { throw 'stale_or_wrong_list' }
        Confirm-SettingsClosed
        Open-InstalledApps
        Write-Host "In the reopened Installed apps window, search again for: $name"
        $afterWitness = if ($Mode -ceq 'cancel') { 'EXACT ROW STILL PRESENT' } else { 'NO EXACT ROW' }
        if ((Read-Host "Type $afterWitness only if you see that result in the settled list") -cne $afterWitness) {
            throw 'stale_or_wrong_list'
        }
        $data.exact_after = Get-ExactSettingsCount $name
        $data.refreshed = $true
    }
    Assert-FixtureDirectories @($root)
    $after = Read-RegistryIdentity
    $data.registry_after = if ($after.exists -and (-not $after.exact -or $after.count -eq 0)) { 2 } else { $after.count }
    $data.payload_present = [bool](Test-Path -LiteralPath $owned)
    if ($Mode -ceq 'cancel' -and $data.payload_present) {
        Assert-FixtureDirectories @($root,$owned)
        $data.payload_present = $data.payload_present -and (Digest $payload) -ceq $payloadPin -and
            @(Get-ChildItem -LiteralPath $owned -Force).Count -eq 1
    }
    $data.marker = [IO.File]::Exists($unexpected)
    if ($data.marker -and $Mode -cne 'cancel') { throw 'missing_fixture_completion' }
    if ([IO.File]::Exists($done)) {
        $data.marker = $true
        $doneItem = Get-Item -LiteralPath $done -Force
        if ($doneItem.PSIsContainer -or $doneItem.Length -gt 16 -or
            ($doneItem.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
            [IO.File]::ReadAllText($done) -cne $data.route) { throw 'missing_fixture_completion' }
    }
    if ([IO.Directory]::Exists($userDir)) { Assert-FixtureDirectories @($userDir); $data.user_after = Digest $user }
    if ([IO.Directory]::Exists($sharedDir)) { Assert-FixtureDirectories @($sharedDir); $data.shared_after = Digest $shared }
    $result = Measure-Removal $data
    Emit $data.route $result $data
    if (@('settings_removal_observed','settings_cancelled_observed','direct_control_only') -ccontains $result) { exit 0 }
    exit 2
} catch {
    $known = @('guest_environment_unavailable','guest_network_present','unsafe_fixture_path','fixture_source_mismatch',
        'wrong_or_ambiguous_entry','registry_inconclusive','fixture_not_armed','residual_owned_state','fixture_not_fresh',
        'missing_ui_witness','stale_or_wrong_list','missing_fixture_completion','settings_ui_unavailable','cancel_changed_state')
    $reason = if ($known -ccontains $_.Exception.Message) { $_.Exception.Message } else { 'guest_probe_inconclusive' }
    Emit $Mode $reason
    if (@('guest_environment_unavailable','guest_network_present','settings_ui_unavailable','guest_probe_inconclusive') -ccontains $reason) { exit 3 }
    exit 2
}
