# Read-only UI Automation. Only the operator acts on Settings controls.
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes

function Open-InstalledApps {
    Start-Process 'ms-settings:appsfeatures'
}

function Get-SettingsWindow {
    $windows = @(Get-Process -Name SystemSettings -ErrorAction SilentlyContinue |
        Where-Object { $_.MainWindowHandle -ne [IntPtr]::Zero })
    if ($windows.Count -ne 1) { throw 'settings_ui_unavailable' }
    return $windows[0]
}

function Confirm-SettingsClosed {
    $windows = @(Get-Process -Name SystemSettings -ErrorAction SilentlyContinue |
        Where-Object { $_.MainWindowHandle -ne [IntPtr]::Zero })
    if ($windows.Count -ne 0) { throw 'stale_or_wrong_list' }
}

function Get-ExactSettingsCount([string]$Name) {
    try {
        $process = Get-SettingsWindow
        $root = [System.Windows.Automation.AutomationElement]::FromHandle($process.MainWindowHandle)
        if ($null -eq $root -or $root.Current.ProcessId -ne $process.Id -or $root.Current.IsOffscreen) {
            throw 'settings_ui_unavailable'
        }
        $textType = [System.Windows.Automation.PropertyCondition]::new(
            [System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Text)
        $editType = [System.Windows.Automation.PropertyCondition]::new(
            [System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Edit)
        $headings = 0
        $matches = 0
        foreach ($element in $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $textType)) {
            $current = $element.Current
            if ($current.IsOffscreen) { continue }
            if ($current.Name -ceq 'Installed apps') { $headings++ }
            if ($current.Name -ceq $Name) { $matches++ }
        }
        $searches = 0
        foreach ($element in $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $editType)) {
            if ($element.Current.IsOffscreen) { continue }
            $pattern = $null
            if ($element.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern, [ref]$pattern) -and
                $pattern.Current.Value -ceq $Name) { $searches++ }
        }
        if ($headings -lt 1 -or $searches -ne 1) { throw 'settings_ui_unavailable' }
        return $matches
    } catch {
        # Do not print the tree, unrelated application names, or local paths.
        throw 'settings_ui_unavailable'
    }
}
