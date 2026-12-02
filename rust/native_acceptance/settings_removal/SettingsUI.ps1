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

function Test-UiaFramedOwner($Window, $Ids) {
    try {
        foreach ($id in $Ids) {
            $condition = [System.Windows.Automation.PropertyCondition]::new(
                [System.Windows.Automation.AutomationElement]::ProcessIdProperty, $id)
            if ($null -ne $Window.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $condition)) { return $true }
        }
    } catch { return $false }
    return $false
}

function Read-NativeFrame([IntPtr]$Handle) {
    if (-not ('CrewQa.SettingsFrame' -as [type])) {
        Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;

namespace CrewQa {
    public static class SettingsFrame {
        private delegate bool Visit(IntPtr child, IntPtr context);
        [DllImport("user32.dll")] private static extern bool EnumChildWindows(IntPtr parent, Visit visit, IntPtr context);
        [DllImport("user32.dll")] private static extern bool IsChild(IntPtr parent, IntPtr child);
        [DllImport("user32.dll")] private static extern bool IsWindowVisible(IntPtr window);
        [DllImport("user32.dll")] private static extern IntPtr GetAncestor(IntPtr child, uint flags);
        [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);

        public sealed class WindowRecord {
            public IntPtr Root;
            public uint Pid;
            public bool Visible;
        }

        private static WindowRecord Read(IntPtr hwnd) {
            uint pid;
            if (GetWindowThreadProcessId(hwnd, out pid) == 0 || pid == 0) return null;
            return new WindowRecord {Root = GetAncestor(hwnd, 2), Pid = pid, Visible = IsWindowVisible(hwnd)};
        }

        public static WindowRecord Frame(IntPtr hwnd) { return hwnd == IntPtr.Zero ? null : Read(hwnd); }

        public static WindowRecord[] Descendants(IntPtr frame) {
            var found = new List<WindowRecord>();
            if (frame == IntPtr.Zero || Frame(frame) == null) return found.ToArray();
            EnumChildWindows(frame, delegate(IntPtr child, IntPtr ignored) {
                if (IsChild(frame, child)) {
                    var info = Read(child);
                    if (info != null && info.Root == frame) found.Add(info);
                }
                return true;
            }, IntPtr.Zero);
            return found.ToArray();
        }
    }
}
'@ -ErrorAction Stop
    }
    $frame = [CrewQa.SettingsFrame]::Frame($Handle)
    if ($null -ne $frame) {
        [pscustomobject]@{Root=$frame.Root; Pid=$frame.Pid; Visible=$frame.Visible;
            Children=@([CrewQa.SettingsFrame]::Descendants($Handle))}
    }
}

function Test-NativeFramedOwner($Window, $Ids, [switch]$ClosingCheck) {
    $current = $Window.Current
    $handle = [IntPtr]$current.NativeWindowHandle
    if ($handle -eq [IntPtr]::Zero -or ($current.IsOffscreen -and -not $ClosingCheck)) { return $false }
    $frame = Read-NativeFrame $handle
    if ($null -eq $frame -or $frame.Root -ne $handle -or $frame.Pid -ne $current.ProcessId -or
        (-not $frame.Visible -and -not $ClosingCheck)) { return $false }
    foreach ($child in $frame.Children) {
        if ($child.Root -eq $handle -and $Ids -contains $child.Pid) { return $true }
    }
    return $false
}

function Get-SettingsWindows([switch]$ClosingCheck) {
    $ids = @(Get-Process -Name SystemSettings -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
    if ($ids.Count -eq 0) { return }
    $frames = @(Get-Process -Name ApplicationFrameHost -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
    foreach ($window in (Get-DesktopWindows)) {
        $current = $window.Current
        if ($ids -contains $current.ProcessId -or
            ($frames -contains $current.ProcessId -and
                ((Test-UiaFramedOwner $window $ids) -or (Test-NativeFramedOwner $window $ids -ClosingCheck:$ClosingCheck)))) { $window }
    }
}

function Confirm-SettingsClosed {
    if (@(Get-SettingsWindows -ClosingCheck).Count -ne 0) { throw 'stale_or_wrong_list' }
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
