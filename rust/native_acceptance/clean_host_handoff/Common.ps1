$script:Files = @('MODEL-PIN.json','START-HERE.txt','crew-native.exe',
    'runtime/LICENSE-llama.cpp.txt','runtime/RELEASE.txt','runtime/THIRD_PARTY_LICENSES.txt',
    'runtime/crew_qat_adapter.dll','runtime/ggml-base.dll','runtime/ggml-cpu-x64.dll',
    'runtime/ggml.dll','runtime/llama.dll')
$script:Notices = @('runtime/LICENSE-llama.cpp.txt','runtime/THIRD_PARTY_LICENSES.txt')
$script:Utf8 = New-Object System.Text.UTF8Encoding($false, $true)
$script:GuestInput = 'C:\CrewInput'

function Assert-FixedDrive([string]$Path) {
    $root = [IO.Path]::GetPathRoot($Path)
    if ($null -eq $root -or $root -cnotmatch '^[A-Za-z]:\\$' -or
            (New-Object IO.DriveInfo($root)).DriveType -ne [IO.DriveType]::Fixed) { throw 'unsafe_path' }
}

function Get-Digest([string]$Path) {
    (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Assert-LocalPath([string]$Path, [switch]$Directory) {
    if ($Path -cnotmatch '^[A-Za-z]:\\' -or $Path.Substring(2).Contains(':')) { throw 'unsafe_path' }
    $info = Get-Item -LiteralPath $Path -Force -ErrorAction Stop
    if ([bool]$info.PSIsContainer -ne [bool]$Directory -or
            ($info.Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'unsafe_path' }
    $parent = if ($Directory) { $info.Parent } else { $info.Directory }
    while ($null -ne $parent) {
        if ($parent.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'unsafe_path' }
        $parent = $parent.Parent
    }
}

function Read-ShortText([string]$Path) {
    Assert-LocalPath $Path
    $stream = [IO.File]::Open($Path, 'Open', 'Read', 'Read')
    try {
        if ($stream.Length -le 0 -or $stream.Length -gt 1048576) { throw 'bad_metadata_size' }
        $reader = New-Object IO.StreamReader($stream, $script:Utf8, $false)
        try { $reader.ReadToEnd() } finally { $reader.Dispose() }
    } finally { $stream.Dispose() }
}

function Confirm-Package([string]$Stage, [string]$Inventory, [string]$SumsHash,
        [string]$ReportHash, [string]$SourceRevision) {
    if ($SumsHash -cnotmatch '\A[0-9a-f]{64}\z' -or $ReportHash -cnotmatch '\A[0-9a-f]{64}\z' -or
            $SourceRevision -cnotmatch '\A[0-9a-f]{40}\z') { throw 'bad_pin' }
    Assert-LocalPath $Stage -Directory
    $sums = Join-Path $Stage 'SHA256SUMS'
    if (-not [IO.File]::Exists($sums)) { throw 'missing_payload' }
    $listing = Read-ShortText $sums
    if ((Get-Digest $sums) -cne $SumsHash) { throw 'inventory_digest' }
    $reportText = Read-ShortText $Inventory
    if ((Get-Digest $Inventory) -cne $ReportHash) { throw 'report_digest' }
    try { $report = ConvertFrom-Json -InputObject $reportText } catch { throw 'report_format' }
    if ($null -eq $report -or $report -isnot [PSCustomObject] -or
        $null -eq $report.PSObject.Properties['external_model']) { throw 'report_format' }
    try {
        if ($report.schema_version -isnot [int] -or $report.schema_version -ne 1 -or
            $report.inventory_sha256 -cne $SumsHash -or $report.source_revision -cne $SourceRevision -or
            $report.external_model.shipped -isnot [bool] -or $report.external_model.shipped -or
            $report.redistribution_clearance -cne 'not_assessed') { throw 'report_identity' }
    } catch { throw 'report_identity' }
    $manifest = New-Object 'System.Collections.Generic.Dictionary[string,string]' ([StringComparer]::Ordinal)
    if (-not $listing.EndsWith("`n", [StringComparison]::Ordinal)) { throw 'inventory_format' }
    foreach ($line in $listing.Substring(0, $listing.Length - 1).Split("`n")) {
        if ($line -cnotmatch '\A([0-9a-f]{64})  ([A-Za-z0-9_.-]+(?:/[A-Za-z0-9_.-]+)?)\z') { throw 'inventory_format' }
        $name = $Matches[2]
        if ($script:Files -cnotcontains $name) { throw 'unexpected_payload' }
        if ($manifest.ContainsKey($name)) { throw 'inventory_format' }
        $manifest.Add($name, $Matches[1])
    }
    if ($manifest.Count -ne $script:Files.Count) { throw 'missing_payload' }
    foreach ($item in Get-ChildItem -LiteralPath $Stage -Force) {
        if ($item.Name -ceq 'runtime') {
            Assert-LocalPath $item.FullName -Directory
            foreach ($dll in Get-ChildItem -LiteralPath $item.FullName -Force) {
                if (-not $manifest.ContainsKey("runtime/$($dll.Name)")) { throw 'unexpected_payload' }
                Assert-LocalPath $dll.FullName
            }
        } elseif ($item.Name -cne 'SHA256SUMS') {
            if (-not $manifest.ContainsKey($item.Name)) { throw 'unexpected_payload' }
            Assert-LocalPath $item.FullName
        }
    }
    $seen = New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::Ordinal)
    try {
        foreach ($row in $report.payload) {
            if ($row.path -isnot [string] -or -not $manifest.ContainsKey($row.path) -or
                -not $seen.Add($row.path) -or $row.sha256 -cne $manifest[$row.path] -or
                ($row.bytes -isnot [int] -and $row.bytes -isnot [long]) -or
                $row.bytes -le 0 -or $row.bytes -gt 1GB) { throw 'report_payload' }
            $file = Join-Path $Stage $row.path
            if (-not [IO.File]::Exists($file)) { throw 'missing_payload' }
            Assert-LocalPath $file
            if ((Get-Item -LiteralPath $file).Length -ne $row.bytes -or (Get-Digest $file) -cne $row.sha256) {
                throw 'payload_digest'
            }
        }
    } catch [System.Management.Automation.PropertyNotFoundException] { throw 'report_payload' }
    if ($seen.Count -ne $manifest.Count) { throw 'report_payload' }
    [ordered]@{source_revision=$SourceRevision; inventory_sha256=$SumsHash; report_sha256=$ReportHash;
        exe_sha256=$manifest['crew-native.exe']; payload_count=$seen.Count; notice_count=$script:Notices.Count;
        notices=@($script:Notices | ForEach-Object { [ordered]@{path=$_;sha256=$manifest[$_]} })}
}

function New-SandboxConfig([string]$HostInput) {
    $escaped = [Security.SecurityElement]::Escape($HostInput)
    @"
<Configuration>
  <VGpu>Disable</VGpu>
  <Networking>Disable</Networking>
  <AudioInput>Disable</AudioInput>
  <VideoInput>Disable</VideoInput>
  <PrinterRedirection>Disable</PrinterRedirection>
  <ClipboardRedirection>Disable</ClipboardRedirection>
  <ProtectedClient>Enable</ProtectedClient>
  <MappedFolders>
    <MappedFolder>
      <HostFolder>$escaped</HostFolder>
      <SandboxFolder>$script:GuestInput</SandboxFolder>
      <ReadOnly>true</ReadOnly>
    </MappedFolder>
  </MappedFolders>
  <LogonCommand>
    <Command>powershell.exe -NoProfile -NonInteractive -NoExit -ExecutionPolicy RemoteSigned -File $script:GuestInput\Guest.ps1</Command>
  </LogonCommand>
</Configuration>
"@
}

function Get-LifecycleLink($Evidence, [string]$SourceRevision, $Identity) {
    if ($null -eq $Evidence) { return @{status='not_supplied'} }
    if ($Evidence.candidate_source -cne $SourceRevision -or
        $Evidence.candidate_inventory_sha256 -cne $Identity.inventory_sha256 -or
        $Evidence.candidate_exe_sha256 -cne $Identity.exe_sha256 -or
        $Evidence.candidate_archive_sha256 -cnotmatch '\A[0-9a-f]{64}\z') {
        return @{status='different_or_invalid_payload'}
    }
    @{status='same_payload_reference_only'; source_revision=$SourceRevision;
      inventory_sha256=$Identity.inventory_sha256; exe_sha256=$Identity.exe_sha256;
      recorded_archive_sha256=$Evidence.candidate_archive_sha256;
      archive_bytes_verified=$false; lifecycle_repeated=$false; lifecycle_clean_guest_claim=$false}
}
