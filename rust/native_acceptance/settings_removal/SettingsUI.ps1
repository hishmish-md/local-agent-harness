# Read-only UI Automation. Only the operator acts on the identified row.
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes

function Open-InstalledApps { Start-Process 'ms-settings:appsfeatures' }

function Get-DesktopWindows {
    $condition = [System.Windows.Automation.PropertyCondition]::new(
        [System.Windows.Automation.AutomationElement]::ControlTypeProperty,
        [System.Windows.Automation.ControlType]::Window)
    [System.Windows.Automation.AutomationElement]::RootElement.FindAll(
        [System.Windows.Automation.TreeScope]::Children, $condition)
}

function Test-FramedOwner($Window, $Ids) {
    foreach ($id in $Ids) {
        $condition = [System.Windows.Automation.PropertyCondition]::new(
            [System.Windows.Automation.AutomationElement]::ProcessIdProperty, $id)
        if ($null -ne $Window.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $condition)) { return $true }
    }
    return $false
}

function Get-SettingsWindows {
    $ids = @(Get-Process -Name SystemSettings -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
    if ($ids.Count -eq 0) { return }
    $frames = @(Get-Process -Name ApplicationFrameHost -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
    foreach ($window in (Get-DesktopWindows)) {
        $current = $window.Current
        if ($ids -contains $current.ProcessId -or
            ($frames -contains $current.ProcessId -and (Test-FramedOwner $window $ids))) { $window }
    }
}

function Confirm-SettingsClosed {
    if (@(Get-SettingsWindows).Count -ne 0) { throw 'stale_or_wrong_list' }
}

function Find-SettingsElements($Root, $Type) {
    $condition = [System.Windows.Automation.PropertyCondition]::new(
        [System.Windows.Automation.AutomationElement]::ControlTypeProperty, $Type)
    $Root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $condition) |
        Where-Object { -not $_.Current.IsOffscreen }
}

function Test-InstalledAppsHeading($Window) {
    foreach ($node in (Find-SettingsElements $Window ([System.Windows.Automation.ControlType]::Text))) {
        if ($node.Current.Name -ceq 'Installed apps') { return $true }
    }
    return $false
}

function Get-SearchValues($Window) {
    foreach ($edit in (Find-SettingsElements $Window ([System.Windows.Automation.ControlType]::Edit))) {
        $pattern = $null
        if ($edit.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern, [ref]$pattern)) {
            $pattern.Current.Value
        }
    }
}

function Get-VisibleRows($Window) {
    Find-SettingsElements $Window ([System.Windows.Automation.ControlType]::ListItem)
    Find-SettingsElements $Window ([System.Windows.Automation.ControlType]::DataItem)
}

function Test-RowName($Row, [string]$Name) {
    if ($Row.Current.Name -ceq $Name) { return $true }
    foreach ($label in (Find-SettingsElements $Row ([System.Windows.Automation.ControlType]::Text))) {
        if ($label.Current.Name -ceq $Name) { return $true }
    }
    return $false
}

function Get-ExactSettingsCount([string]$Name, [switch]$RequireUnique) {
    try {
        $roots = @(Get-SettingsWindows | Where-Object { -not $_.Current.IsOffscreen })
        if ($roots.Count -ne 1 -or -not (Test-InstalledAppsHeading $roots[0])) { throw 'settings_ui_unavailable' }
        $search = @(Get-SearchValues $roots[0] | Where-Object { $_ -ceq $Name })
        if ($search.Count -ne 1) { throw 'settings_ui_unavailable' }
        $count = @(Get-VisibleRows $roots[0] | Where-Object { Test-RowName $_ $Name }).Count
    } catch {
        throw 'settings_ui_unavailable'
    }
    if (($RequireUnique -and $count -ne 1) -or $count -gt 1) { throw 'wrong_or_ambiguous_entry' }
    return $count
}
