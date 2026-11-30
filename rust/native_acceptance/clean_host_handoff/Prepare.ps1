[CmdletBinding()]
param(
    [Parameter(Mandatory=$true)][string]$Candidate,
    [Parameter(Mandatory=$true)][string]$Inventory,
    [Parameter(Mandatory=$true)][string]$InventorySha256,
    [Parameter(Mandatory=$true)][string]$ReportSha256,
    [Parameter(Mandatory=$true)][string]$SourceRevision,
    [string]$LifecycleEvidence = '',
    [string]$LifecycleEvidenceSha256 = '',
    [switch]$PrepareOnly
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. (Join-Path $PSScriptRoot 'Common.ps1')
$destination = $null
$owned = $false
$finished = $false
function Full-LocalPath([string]$Path) {
    $providerPath = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Path)
    [IO.Path]::GetFullPath($providerPath)
}
try {
    $stage = Full-LocalPath $Candidate
    $reportPath = Full-LocalPath $Inventory
    Assert-FixedDrive $stage
    Assert-FixedDrive $reportPath
    $identity = Confirm-Package $stage $reportPath $InventorySha256 $ReportSha256 $SourceRevision
    $evidence = $null
    if ($LifecycleEvidence -ne '' -or $LifecycleEvidenceSha256 -ne '') {
        if ($LifecycleEvidence -eq '' -or $LifecycleEvidenceSha256 -cnotmatch '\A[0-9a-f]{64}\z') { throw 'lifecycle_pin_required' }
        $record = Full-LocalPath $LifecycleEvidence
        Assert-FixedDrive $record
        $recordText = Read-ShortText $record
        if ((Get-Digest $record) -cne $LifecycleEvidenceSha256) { throw 'lifecycle_digest' }
        $evidence = ConvertFrom-Json -InputObject $recordText
        if ($null -eq $evidence) { throw 'lifecycle_format' }
    }
    $link = Get-LifecycleLink $evidence $SourceRevision $identity
    $hostTemp = [IO.Path]::GetTempPath().TrimEnd('\')
    Assert-FixedDrive $hostTemp
    Assert-LocalPath $hostTemp -Directory
    $destination = Join-Path $hostTemp ('crew-offline-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $destination -ErrorAction Stop | Out-Null
    $owned = $true
    $inputPath = Join-Path $destination 'input'
    $candidatePath = Join-Path $inputPath 'candidate'
    [IO.Directory]::CreateDirectory((Join-Path $candidatePath 'runtime')) | Out-Null
    foreach ($name in ($script:Files + 'SHA256SUMS')) {
        [IO.File]::Copy((Join-Path $stage $name), (Join-Path $candidatePath $name), $false)
    }
    $stagedReport = Join-Path $inputPath 'inventory.json'
    [IO.File]::Copy($reportPath, $stagedReport, $false)
    Confirm-Package $candidatePath $stagedReport $InventorySha256 $ReportSha256 $SourceRevision | Out-Null
    foreach ($scriptName in @('Common.ps1','Guest.ps1')) {
        [IO.File]::Copy((Join-Path $PSScriptRoot $scriptName), (Join-Path $inputPath $scriptName), $false)
    }
    $runInput = [ordered]@{schema_version=1; session_nonce=[guid]::NewGuid().ToString('N'); package=$identity; lifecycle=$link}
    [IO.File]::WriteAllText((Join-Path $inputPath 'run.json'), (ConvertTo-Json -InputObject $runInput -Depth 8), $script:Utf8)
    $config = Join-Path $destination 'CrewOffline.wsb'
    [IO.File]::WriteAllText($config, (New-SandboxConfig $inputPath), $script:Utf8)
    $exe = Join-Path $env:windir 'System32\WindowsSandbox.exe'
    $result = [ordered]@{mode='host_only'; guest_result='not_observed'; package=$identity;
        session_nonce=$runInput.session_nonce; lifecycle=$link; config_sha256=(Get-Digest $config);
        local_workspace=$destination; local_configuration=$config}
    $returnCode = 0
    if ($PrepareOnly) {
        $result.status = 'prepared_only'
    } elseif (-not [IO.File]::Exists($exe)) {
        $result.status = 'sandbox_unavailable'
        $returnCode = 3
    } else {
        # Opening the client does not prove a guest started, much less acceptance.
        try {
            Start-Process -FilePath $exe -ArgumentList ('"' + $config + '"') -ErrorAction Stop
            $result.status = 'sandbox_launch_requested'
        } catch {
            $result.status = 'sandbox_client_launch_failed'
            $returnCode = 3
        }
    }
    $finished = $true
    ConvertTo-Json -InputObject $result -Depth 9
    exit $returnCode
} catch {
    $known = @('bad_pin','unsafe_path','bad_metadata_size','missing_payload','inventory_digest','report_digest',
        'report_format','report_identity','inventory_format','unexpected_payload','report_payload','payload_digest',
        'lifecycle_pin_required','lifecycle_digest','lifecycle_format')
    $reason = if ($known -ccontains $_.Exception.Message) { $_.Exception.Message } else { 'host_preparation_failed' }
    [Console]::Error.WriteLine("Clean host preparation refused: $reason.")
    exit 2
} finally {
    if (-not $finished -and $owned -and [IO.Directory]::Exists($destination)) {
        [IO.Directory]::Delete($destination, $true)
    }
}
