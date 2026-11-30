$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. (Join-Path $PSScriptRoot 'Common.ps1')
function Assert-True($condition, [string]$label) { if (-not $condition) { throw "Self-test failed: $label" } }
function Refusal([scriptblock]$action, [string]$tag) {
    try { & $action | Out-Null } catch { Assert-True ($_.Exception.Message -ceq $tag) $tag; return }
    throw "Expected refusal: $tag"
}
$base = Join-Path ([IO.Path]::GetTempPath()) ('crew-handoff-test-' + [guid]::NewGuid().ToString('N'))
$stage = Join-Path $base 'stage'
$utf8 = New-Object System.Text.UTF8Encoding($false)
$preparedRoots = @()
$rev = 'a' * 40
$payload = @('MODEL-PIN.json','START-HERE.txt','crew-native.exe','runtime/LICENSE-llama.cpp.txt',
    'runtime/RELEASE.txt','runtime/THIRD_PARTY_LICENSES.txt','runtime/crew_qat_adapter.dll',
    'runtime/ggml-base.dll','runtime/ggml-cpu-x64.dll','runtime/ggml.dll','runtime/llama.dll')
try {
    [IO.Directory]::CreateDirectory((Join-Path $stage 'runtime')) | Out-Null
    $rows = foreach ($name in $payload) {
        $file = Join-Path $stage $name
        [IO.File]::WriteAllText($file, "fixture $name", $utf8)
        [ordered]@{path=$name; sha256=(Get-FileHash -LiteralPath $file).Hash.ToLowerInvariant(); bytes=(Get-Item -LiteralPath $file).Length}
    }
    $listing = ($rows | ForEach-Object { "$($_.sha256)  $($_.path)`n" }) -join ''
    $sums = Join-Path $stage 'SHA256SUMS'
    [IO.File]::WriteAllText($sums, $listing, $utf8)
    $pin = (Get-FileHash -LiteralPath $sums).Hash.ToLowerInvariant()
    $report = Join-Path $base 'inventory.json'
    [IO.File]::WriteAllText($report, (ConvertTo-Json -InputObject @{
        schema_version=1; source_revision=$rev; inventory_sha256=$pin; payload=@($rows);
        external_model=@{shipped=$false}; redistribution_clearance='not_assessed'
    } -Depth 8), $utf8)
    $reportPin = (Get-FileHash -LiteralPath $report).Hash.ToLowerInvariant()
    $observed = Confirm-Package $stage $report $pin $reportPin $rev
    Assert-True ($observed.inventory_sha256 -ceq $pin) 'verified identity'
    Assert-True ($observed.payload_count -eq 11 -and $observed.notice_count -eq 2) 'verified counts'
    Refusal { Confirm-Package $stage $report ('0' * 64) $reportPin $rev } 'inventory_digest'
    Refusal { Confirm-Package $stage $report $pin ('0' * 64) $rev } 'report_digest'
    Refusal { Confirm-Package $stage $report $pin $reportPin ('b' * 40) } 'report_identity'
    $notice = Join-Path $stage 'runtime/LICENSE-llama.cpp.txt'
    [IO.File]::WriteAllText($notice, 'wrong bytes', $utf8)
    Refusal { Confirm-Package $stage $report $pin $reportPin $rev } 'payload_digest'
    [IO.File]::Delete($notice)
    Refusal { Confirm-Package $stage $report $pin $reportPin $rev } 'missing_payload'
    [IO.File]::WriteAllText($notice, 'fixture runtime/LICENSE-llama.cpp.txt', $utf8)
    [IO.File]::WriteAllText((Join-Path $stage 'extra.gguf'), 'not authorized', $utf8)
    Refusal { Confirm-Package $stage $report $pin $reportPin $rev } 'unexpected_payload'
    [IO.File]::Delete((Join-Path $stage 'extra.gguf'))
    [xml]$config = New-SandboxConfig (Join-Path $base 'input & review')
    Assert-True ($config.Configuration.Networking -ceq 'Disable') 'network disabled'
    Assert-True ($config.Configuration.ClipboardRedirection -ceq 'Disable') 'clipboard disabled'
    Assert-True ($config.Configuration.ProtectedClient -ceq 'Enable') 'protected client'
    $map = @($config.Configuration.MappedFolders.MappedFolder)
    Assert-True ($map.Count -eq 1 -and $map[0].ReadOnly -ceq 'true') 'only one read-only share'
    Assert-True ($map[0].HostFolder.EndsWith('input & review')) 'XML round trip'
    Assert-True ($config.Configuration.LogonCommand.Command -match 'CrewInput\\Guest.ps1') 'guest entry'
    $identity = $observed
    Assert-True ((Get-LifecycleLink $null $rev $identity).status -ceq 'not_supplied') 'no assumed evidence'
    $evidence = @{scope='windows_host_test';candidate_source=$rev;candidate_inventory_sha256=$pin;
        candidate_exe_sha256=$identity.exe_sha256;candidate_archive_sha256=('f' * 64);events=@('test event')}
    Assert-True ((Get-LifecycleLink $evidence $rev $identity).status -ceq 'same_payload_reference_only') 'matching evidence'
    $evidence.candidate_inventory_sha256 = '9' * 64
    Assert-True ((Get-LifecycleLink $evidence $rev $identity).status -ceq 'different_or_invalid_payload') 'wrong evidence not reused'
    $cli = Join-Path $PSScriptRoot 'Prepare.ps1'
    $arglist = @('-NoProfile','-NonInteractive','-File',$cli,'-Candidate',$stage,'-Inventory',$report,
        '-InventorySha256',$pin,'-ReportSha256',$reportPin,'-SourceRevision',$rev)
    $r = powershell.exe @arglist -PrepareOnly | Out-String | ConvertFrom-Json
    Assert-True ($LASTEXITCODE -eq 0 -and $r.status -ceq 'prepared_only' -and $r.guest_result -ceq 'not_observed') 'host CLI prepared only'
    $preparedRoots += $r.local_workspace
    [xml]$preparedConfig = Get-Content -Raw -LiteralPath $r.local_configuration
    Assert-True ((Get-Digest $r.local_configuration) -ceq $r.config_sha256) 'generated config hash'
    $share = $preparedConfig.Configuration.MappedFolders.MappedFolder.HostFolder
    $shareNames = @(Get-ChildItem -LiteralPath $share -Force | ForEach-Object Name)
    Assert-True ((@($shareNames | Sort-Object) -join ',') -ceq 'candidate,Common.ps1,Guest.ps1,inventory.json,run.json') 'allowlisted share only'
    $receipt = Get-Content -LiteralPath (Join-Path $share 'run.json') -Raw | ConvertFrom-Json
    Assert-True ($receipt.session_nonce -ceq $r.session_nonce -and $receipt.package.inventory_sha256 -ceq $pin) 'receipt request binding'
    $wrong = @($arglist)
    $wrong[[Array]::IndexOf($wrong, '-InventorySha256') + 1] = '0' * 64
    $stdout = Join-Path $base 'false-stdout.txt'
    $stderr = Join-Path $base 'false-stderr.txt'
    $ErrorActionPreference = 'Continue' # Windows PowerShell wraps native stderr records internally.
    powershell.exe @wrong -PrepareOnly > $stdout 2> $stderr
    $ErrorActionPreference = 'Stop'
    Assert-True ($LASTEXITCODE -eq 2 -and ([IO.File]::ReadAllText($stdout)).Length -eq 0 -and
        ([IO.File]::ReadAllText($stderr)).Contains('inventory_digest.')) 'wrong package CLI refused'
    if (-not [IO.File]::Exists((Join-Path $env:windir 'System32\WindowsSandbox.exe'))) {
        $skip = powershell.exe @arglist | Out-String | ConvertFrom-Json
        Assert-True ($LASTEXITCODE -eq 3 -and $skip.status -ceq 'sandbox_unavailable' -and $skip.guest_result -ceq 'not_observed') 'absent Sandbox reported'
        $preparedRoots += $skip.local_workspace
        Write-Output 'Observed main CLI: Sandbox unavailable (exit 3); guest not observed.'
    }
    $ErrorActionPreference = 'Continue'
    powershell.exe -NoProfile -NonInteractive -File (Join-Path $PSScriptRoot 'Guest.ps1') > $stdout 2> $stderr
    $ErrorActionPreference = 'Stop'
    Assert-True ($LASTEXITCODE -eq 2 -and ([IO.File]::ReadAllText($stdout)).Length -eq 0 -and
        ([IO.File]::ReadAllText($stderr)).Contains('expected Windows Sandbox user and input mount')) 'guest guard refuses host'
    Write-Output 'PASS: host-only fixture verification, config and exact share, wrong package/report/source, missing/modified/extra files, lifecycle identity, and guest host guard. No guest or app launched.'
} finally {
    foreach ($path in $preparedRoots) {
        if ([IO.Directory]::Exists($path)) { [IO.Directory]::Delete($path, $true) }
    }
    if ([IO.Directory]::Exists($base)) { [IO.Directory]::Delete($base, $true) }
}
