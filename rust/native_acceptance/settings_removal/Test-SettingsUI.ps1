$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. (Join-Path $PSScriptRoot 'SettingsUI.ps1')
$fixture = 'Crew Settings Fixture ' + ('a' * 32)
function Get-Process {
    param($Name, $ErrorAction)
    if ($Name -ceq 'SystemSettings') { [pscustomobject]@{Id=42; MainWindowHandle=[IntPtr]::Zero} }
    if ($Name -ceq 'ApplicationFrameHost') { [pscustomobject]@{Id=7; MainWindowHandle=[IntPtr]::Zero} }
}
function Node($ProcessId, $Name='', $Offscreen=$false, $Rows=@(), $Heading=$false, $Search='', $Inner=@()) {
    [pscustomobject]@{Current=[pscustomobject]@{ProcessId=$ProcessId; Name=$Name; IsOffscreen=$Offscreen};
        Rows=$Rows; Heading=$Heading; Search=$Search; Inner=$Inner}
}
function Get-DesktopWindows { $script:windows }
function Test-FramedOwner($Window, $Ids) { @($Window.Inner | Where-Object { $Ids -contains $_ }).Count -gt 0 }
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
[Console]::WriteLine('Settings discovery: 10 synthetic controls passed; no Settings window opened.')
