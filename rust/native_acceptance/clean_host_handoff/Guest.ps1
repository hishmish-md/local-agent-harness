$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. (Join-Path $PSScriptRoot 'Common.ps1')

# Fail closed outside the default disposable Windows Sandbox account and mapped input.
if ($env:USERNAME -cne 'WDAGUtilityAccount' -or $PSScriptRoot -ine $script:GuestInput -or
        $env:USERPROFILE -ine (Join-Path $env:SystemDrive 'Users\WDAGUtilityAccount')) {
    [Console]::Error.WriteLine('Guest runner refused: expected Windows Sandbox user and input mount.')
    exit 2
}

$report = [ordered]@{schema_version=1; mode='windows_sandbox_guest_runner';
    status='guest_runner_failed'; startup='not_attempted'; package=$null; os=$null; session_nonce=$null;
    isolation=[ordered]@{expected_wsb_networking='Disable'; active_non_loopback_adapters=$null;
        fresh_session='independent_tester_confirmation_required'; network_trace_performed=$false};
    prerequisites=$null; model_run=$false; runtime_inference_probed=$false}
$child = $null
try {
    $os = Get-CimInstance Win32_OperatingSystem
    $report.os = [ordered]@{caption=$os.Caption; version=$os.Version; build=$os.BuildNumber;
        ubr=(Get-ItemPropertyValue 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion' 'UBR');
        os_architecture=$os.OSArchitecture; process_architecture=$env:PROCESSOR_ARCHITECTURE}
    $active = @(Get-CimInstance Win32_NetworkAdapter | Where-Object {
        $_.NetConnectionStatus -eq 2 -and $_.InterfaceIndex -gt 1
    })
    $report.isolation.active_non_loopback_adapters = $active.Count
    if ($active.Count -ne 0) { throw 'connected_adapter_observed' }
    $run = ConvertFrom-Json -InputObject (Read-ShortText (Join-Path $script:GuestInput 'run.json'))
    if ($run.schema_version -isnot [int] -or $run.schema_version -ne 1 -or
            $run.session_nonce -cnotmatch '\A[0-9a-f]{32}\z') { throw 'malformed_run_input' }
    $report.session_nonce = $run.session_nonce
    $stage = Join-Path $script:GuestInput 'candidate'
    $inventory = Join-Path $script:GuestInput 'inventory.json'
    $pin = $run.package
    $report.package = Confirm-Package $stage $inventory $pin.inventory_sha256 $pin.report_sha256 $pin.source_revision
    $report.lifecycle = $run.lifecycle
    $sys32 = Join-Path $env:windir 'System32'
    $required = @('msvcp140.dll','vcruntime140.dll','vcomp140.dll')
    $missing = @($required | Where-Object { -not [IO.File]::Exists((Join-Path $sys32 $_)) })
    $x64 = $env:PROCESSOR_ARCHITECTURE -ceq 'AMD64'
    $report.prerequisites = [ordered]@{guest_native_x64=$x64; host_runtime_location='guest_system32';
        probes=$required; missing=$missing; x64_runtime_loadability='not_probed'; external_model='not_supplied'}
    if (-not $x64) { throw 'unsupported_guest_architecture' }
    $scratch = Join-Path $env:TEMP ('crew-startup-' + $run.session_nonce)
    if (Test-Path -LiteralPath $scratch) { throw 'disposable_profile_collision' }
    foreach ($folder in @('home','appdata','localappdata','temp')) {
        [IO.Directory]::CreateDirectory((Join-Path $scratch $folder)) | Out-Null
    }
    $localStage = Join-Path $scratch 'candidate'
    [IO.Directory]::CreateDirectory((Join-Path $localStage 'runtime')) | Out-Null
    foreach ($name in ($script:Files + 'SHA256SUMS')) {
        [IO.File]::Copy((Join-Path $stage $name), (Join-Path $localStage $name), $false)
    }
    Confirm-Package $localStage $inventory $pin.inventory_sha256 $pin.report_sha256 $pin.source_revision | Out-Null
    $env:USERPROFILE = Join-Path $scratch 'home'
    $env:HOME = $env:USERPROFILE
    $env:HOMEDRIVE = $env:SystemDrive
    $env:HOMEPATH = $env:USERPROFILE.Substring(2)
    $env:APPDATA = Join-Path $scratch 'appdata'
    $env:LOCALAPPDATA = Join-Path $scratch 'localappdata'
    $env:TEMP = Join-Path $scratch 'temp'
    $env:TMP = $env:TEMP
    foreach ($item in Get-ChildItem Env:) {
        if ($item.Name -like 'CREW_*') { Remove-Item -LiteralPath ('Env:' + $item.Name) }
    }
    Add-Type -TypeDefinition @'
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class CrewGuestWindow {
    [DllImport("user32.dll", CharSet=CharSet.Unicode)]
    public static extern int GetClassName(IntPtr window, StringBuilder name, int max);
    [DllImport("user32.dll")]
    public static extern bool IsWindowVisible(IntPtr window);
}
'@
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $report.startup = 'launch_attempted'
    $child = Start-Process -FilePath (Join-Path $localStage 'crew-native.exe') -WorkingDirectory $scratch -PassThru
    do {
        $child.Refresh()
        if ($child.HasExited) {
            $report.startup = 'process_exited_before_window'
            $report.exit_code_hex = ('0x{0:X8}' -f $child.ExitCode)
            throw 'native_process_exited'
        }
        $handle = $child.MainWindowHandle
        if ($handle -ne [IntPtr]::Zero -and [CrewGuestWindow]::IsWindowVisible($handle)) {
            $name = New-Object Text.StringBuilder(128)
            [void][CrewGuestWindow]::GetClassName($handle, $name, $name.Capacity)
            if ($name.ToString() -ceq 'CrewNativeWorkbenchV1' -and
                    $child.MainWindowTitle -ceq 'Crew Workbench | Native Rust preview') {
                $report.startup = 'expected_native_window_observed'
                $report.window_class = $name.ToString()
                $report.window_title = $child.MainWindowTitle
                $report.elapsed_ms = $clock.ElapsedMilliseconds
                $report.status = if ($missing.Count -eq 0) { 'startup_observed' } else {
                    'startup_observed_missing_runtime_prerequisites'
                }
                break
            }
        }
        Start-Sleep -Milliseconds 150
    } while ($clock.Elapsed.TotalSeconds -lt 20)
    if ($report.startup -ne 'expected_native_window_observed') { throw 'native_window_timeout' }
} catch {
    $known = @('connected_adapter_observed','malformed_run_input','unsupported_guest_architecture',
        'disposable_profile_collision','native_process_exited','native_window_timeout',
        'bad_pin','unsafe_path','bad_metadata_size','missing_payload','inventory_digest','report_digest',
        'report_format','report_identity','inventory_format','unexpected_payload','report_payload','payload_digest')
    $report.status = if ($known -ccontains $_.Exception.Message) { $_.Exception.Message } else { 'guest_runner_failed' }
} finally {
    if ($null -ne $child) {
        try { if (-not $child.HasExited) { $child.Kill(); $null = $child.WaitForExit(5000) } } catch { }
        $child.Dispose()
    }
}
# No writable host mount or clipboard. The tester can record the result shown in this console.
$json = ConvertTo-Json -InputObject $report -Depth 10 -Compress
[Console]::WriteLine('CREW_OFFLINE_STARTUP_REPORT')
[Console]::WriteLine($json)
