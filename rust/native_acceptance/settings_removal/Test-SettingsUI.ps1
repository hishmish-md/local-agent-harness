$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. (Join-Path $PSScriptRoot 'SettingsUI.ps1')
$fixture = 'Crew Settings Fixture ' + ('a' * 32)
function Get-Process {
    param($Name, $ErrorAction)
    if ($Name -ceq 'SystemSettings') { [pscustomobject]@{Id=42; MainWindowHandle=[IntPtr]::Zero} }
    if ($Name -ceq 'ApplicationFrameHost') { [pscustomobject]@{Id=7; MainWindowHandle=[IntPtr]::Zero} }
}
function Node($ProcessId, $Name='', $Offscreen=$false, $Rows=@(), $Heading=$false, $Search='', $Inner=@(), $Handle=0) {
    [pscustomobject]@{Current=[pscustomobject]@{ProcessId=$ProcessId; Name=$Name; IsOffscreen=$Offscreen; NativeWindowHandle=$Handle};
        Rows=$Rows; Heading=$Heading; Search=$Search; Inner=$Inner}
}
function Get-DesktopWindows { $script:windows }
function Test-UiaFramedOwner($Window, $Ids) { @($Window.Inner | Where-Object { $Ids -contains $_ }).Count -gt 0 }
function Test-InstalledAppsHeading($Window) { $Window.Heading }
function Get-SearchValues($Window) { $Window.Search }
function Get-VisibleRows($Window) { $Window.Rows | Where-Object { -not $_.Current.IsOffscreen } }
function Test-RowName($Row, [string]$Name) { $Row.Current.Name -ceq $Name }
function Expect($Expected, [scriptblock]$Operation) {
    try { $actual = & $Operation } catch { $actual = $_.Exception.Message }
    if ($actual -cne $Expected) { throw "Expected $Expected; observed $actual" }
}
$row = Node 42 $fixture
$window = Node 42 'Settings' $false @($row) $true $fixture
$script:windows = @($window)
Expect 1 { Get-ExactSettingsCount $fixture -RequireUnique }
$frame = Node 7 'Settings' $false @($row) $true $fixture @(42)
$script:windows = @($frame)
Expect 1 { Get-ExactSettingsCount $fixture -RequireUnique }
$window.Rows = @($row, (Node 42 $fixture))
$script:windows = @($window)
Expect 'wrong_or_ambiguous_entry' { Get-ExactSettingsCount $fixture -RequireUnique }
$window.Rows = @((Node 42 ($fixture + ' suffix')), (Node 42 $fixture $true))
Expect 'wrong_or_ambiguous_entry' { Get-ExactSettingsCount $fixture -RequireUnique }
Expect 0 { Get-ExactSettingsCount $fixture }
$window.Rows = @($row)
$script:windows = @($window, $frame)
Expect 'settings_ui_unavailable' { Get-ExactSettingsCount $fixture -RequireUnique }
$script:windows = @((Node 7 'Settings' $false @($row) $true $fixture))
Expect 'settings_ui_unavailable' { Get-ExactSettingsCount $fixture -RequireUnique }
$script:windows = @((Node 42 'Settings' $true @($row) $true $fixture))
Expect 'stale_or_wrong_list' { Confirm-SettingsClosed; 'closed' }
$window.Search = 'wrong search'
$script:windows = @($window)
Expect 'settings_ui_unavailable' { Get-ExactSettingsCount $fixture -RequireUnique }
$script:windows = @()
Expect 'closed' { Confirm-SettingsClosed; 'closed' }
# Exercise actual interop on undisplayed synthetic HWNDs, without querying or
# opening Settings. The child PID belongs to the current test process.
Add-Type -AssemblyName System.Windows.Forms
$form = New-Object Windows.Forms.Form
try {
    $child = New-Object Windows.Forms.Button
    $form.Controls.Add($child)
    $frameHandle = $form.Handle
    $childHandle = $child.Handle
    $native = Read-NativeFrame $frameHandle
    Expect $PID { $native.Pid }
    Expect 1 { @($native.Children | Where-Object { $_.Root -eq $frameHandle -and $_.Pid -eq $PID }).Count }
    Expect $false { $native.Visible }
} finally { $form.Dispose() }

$script:records = @{}
function Read-NativeFrame([IntPtr]$Handle) { $script:records[$Handle.ToInt64()] }
function FrameRecord($Root, $Owner, $Children, $Visible=$true) {
    [pscustomobject]@{Root=[IntPtr]$Root; Pid=$Owner; Visible=$Visible; Children=@($Children)}
}
$script:windows = @((Node 7 'Settings' $false @($row) $true $fixture @() 100))
$script:records[[long]100] = FrameRecord 100 7 @([pscustomobject]@{Root=[IntPtr]100; Pid=42})
Expect 1 { Get-ExactSettingsCount $fixture -RequireUnique }
Expect 'stale_or_wrong_list' { Confirm-SettingsClosed; 'closed' }
$script:records[[long]100] = FrameRecord 100 7 @([pscustomobject]@{Root=[IntPtr]101; Pid=42})
Expect 'settings_ui_unavailable' { Get-ExactSettingsCount $fixture -RequireUnique }
$script:records[[long]100] = FrameRecord 100 7 @([pscustomobject]@{Root=[IntPtr]100; Pid=99})
Expect 'settings_ui_unavailable' { Get-ExactSettingsCount $fixture -RequireUnique }
$script:records[[long]100] = FrameRecord 100 8 @([pscustomobject]@{Root=[IntPtr]100; Pid=42})
Expect 'settings_ui_unavailable' { Get-ExactSettingsCount $fixture -RequireUnique }
$script:records[[long]100] = FrameRecord 100 7 @([pscustomobject]@{Root=[IntPtr]100; Pid=42}) $false
Expect 'settings_ui_unavailable' { Get-ExactSettingsCount $fixture -RequireUnique }
[Console]::WriteLine('Settings discovery: 16 synthetic controls and 3 hidden-HWND checks passed; no Settings window opened.')
