# Live check of what breve reads from Explorer's selection (`breve --check-selection`), on real
# Explorer windows it opens on scratch folders:
#   one PNG -> its path and the image ring -> one zip -> Extract -> three files -> all three and
#   Zip -> nothing selected -> a second tab, read from whichever tab is showing, both ways ->
#   a second window in front wins over the first -> a file selected on the desktop.
# Selections are made through Shell automation and read back by breve through its own calls. A
# window is brought to the front by minimising and restoring it, which the foreground lock allows.
# Tabs are opened and switched with real Ctrl+T, Alt+D and Ctrl+Tab keystrokes (Windows 11 only).
# Puts windows on screen for ~30s; keep your hands off the keyboard and mouse. Closes only the
# Explorer windows it opened. The desktop case puts a scratch file on your real Desktop and
# removes it in a finally.
# usage: check-explorer.ps1 [-Exe target\release\breve.exe] [-Only basic,tabs,window,desktop]
param(
    [string]$Exe = "$PSScriptRoot\..\target\release\breve.exe",
    [string[]]$Only = @('basic', 'tabs', 'window', 'desktop')
)
$ErrorActionPreference = 'Stop'
Import-Module "$PSScriptRoot\lib\Breve.psm1" -DisableNameChecking
$Exe = (Resolve-Path $Exe).Path
# powershell -File passes "basic,tabs" as one string.
$Only = @($Only | ForEach-Object { $_ -split ',' } | Where-Object { $_ } | ForEach-Object { $_.Trim() })
Add-Type @"
using System; using System.Runtime.InteropServices; using System.Text;
public static class Ex {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr h, int cmd);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint msg, UIntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern IntPtr GetParent(IntPtr h);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string cls, string name);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string name);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
}
"@
$WM_CLOSE = 0x10
$failures = 0
function Pass($what) { Write-Host "  ok    $what" }
function Fail($what) { Write-Host "  FAIL  $what" -ForegroundColor Red; $script:failures++ }

function Shell-Windows { @((New-Object -ComObject Shell.Application).Windows()) }
function Entries-On($folder) {
    @(Shell-Windows | Where-Object { try { $_.Document.Folder.Self.Path -ieq $folder } catch { $false } })
}
function All-Hwnds { @(Shell-Windows | ForEach-Object { try { [int64]$_.HWND } catch {} }) }
function Close-Window($hwnd) { [void][Ex]::PostMessage([IntPtr]$hwnd, $WM_CLOSE, [UIntPtr]::Zero, [IntPtr]::Zero) }
function Front { [Ex]::GetForegroundWindow().ToInt64() }

function Open-Window($folder, [int64[]]$except = @()) {
    explorer.exe $folder
    if (-not (Wait-Until { $script:found = @(Entries-On $folder | Where-Object { $except -notcontains [int64]$_.HWND }); $script:found.Count -gt 0 } 8000)) {
        throw "no Explorer window opened on $folder"
    }
    $script:found[0]
}
function Bring-Front($hwnd) {
    [void][Ex]::ShowWindowAsync([IntPtr]$hwnd, 6)   # SW_MINIMIZE
    Start-Sleep -Milliseconds 400
    [void][Ex]::ShowWindowAsync([IntPtr]$hwnd, 9)   # SW_RESTORE
    if (-not (Wait-Until { (Front) -eq $hwnd } 3000)) { throw "could not bring window $hwnd to the front" }
}
function Selected-Names($entry) {
    $items = $entry.Document.SelectedItems()
    @(for ($i = 0; $i -lt $items.Count; $i++) { $items.Item($i).Name })
}
function Select-Exact($entry, [string[]]$names) {
    $view = $entry.Document
    foreach ($name in (Selected-Names $entry)) { $view.SelectItem($view.Folder.ParseName($name), 0) }
    foreach ($name in $names) { $view.SelectItem($view.Folder.ParseName($name), 1) }
    $want = ($names | Sort-Object) -join '|'
    # A view whose folder went away ignores SelectItem: never check against a selection that didn't take.
    if (-not (Wait-Until { ((Selected-Names $entry) | Sort-Object) -join '|' -ceq $want } 3000)) {
        throw "the selection [$want] did not take"
    }
}
function Read-Selection($hwnd, $case) {
    if ((Front) -ne $hwnd) { throw "$case`: the front window moved; rerun with the desktop idle" }
    $out = Join-Path $env:TEMP "breve-check-selection-$PID.txt"
    $run = Start-Process -FilePath $Exe -ArgumentList '--check-selection' -NoNewWindow -Wait -PassThru -RedirectStandardOutput $out
    $text = Get-Content -Raw $out
    Remove-Item $out
    if ($run.ExitCode -ne 0) { throw "$case`: breve --check-selection exited $($run.ExitCode):`n$text" }
    $text
}
function Files-In($text) {
    $line = [regex]::Match($text, '(?m)^files: \[(.*)\]$')
    if (-not $line.Success) { return @() }
    # Debug output doubles each backslash.
    @([regex]::Matches($line.Groups[1].Value, '"([^"]*)"') | ForEach-Object { $_.Groups[1].Value -replace '\\\\', '\' })
}
function Expect-Files($text, [string[]]$want, $case) {
    $got = (Files-In $text | Sort-Object) -join '|'
    if ($got -ceq (($want | Sort-Object) -join '|')) { Pass "$case files" } else { Fail "$case files: got [$got]`n$text" }
}
function Expect-Line($text, $line, $case) {
    if ($text.Contains($line)) { Pass "$case $line" } else { Fail "$case wants <$line>:`n$text" }
}

$dir1 = Join-Path $env:TEMP "breve-explorer-$PID-a"
$dir2 = Join-Path $env:TEMP "breve-explorer-$PID-b"
New-Item -ItemType Directory -Force -Path $dir1, $dir2 | Out-Null
foreach ($file in 'photo.png', 'notes.txt', 'archive.zip') { Set-Content -NoNewline -Path (Join-Path $dir1 $file) -Value $file }
foreach ($file in 'tab.txt', 'other.png') { Set-Content -NoNewline -Path (Join-Path $dir2 $file) -Value $file }
$before = All-Hwnds
try {
    $window1 = Open-Window $dir1
    $hwnd1 = [int64]$window1.HWND

    if ($Only -contains 'basic') {
        Write-Host 'one window'
        Select-Exact $window1 @('photo.png'); Bring-Front $hwnd1
        $text = Read-Selection $hwnd1 'one PNG'
        Expect-Files $text @("$dir1\photo.png") 'one PNG'
        Expect-Line $text 'first choices: [Convert(Image), Pick(Zip), Pick(More)]' 'one PNG'

        Select-Exact $window1 @('archive.zip'); Bring-Front $hwnd1
        $text = Read-Selection $hwnd1 'one zip'
        Expect-Files $text @("$dir1\archive.zip") 'one zip'
        Expect-Line $text 'first choices: [Pick(Extract), Pick(More)]' 'one zip'

        Select-Exact $window1 @('photo.png', 'notes.txt', 'archive.zip'); Bring-Front $hwnd1
        $text = Read-Selection $hwnd1 'three files'
        Expect-Files $text @("$dir1\photo.png", "$dir1\notes.txt", "$dir1\archive.zip") 'three files'
        Expect-Line $text 'first choices: [Pick(Zip), Pick(More)]' 'three files'

        Select-Exact $window1 @(); Bring-Front $hwnd1
        Expect-Line (Read-Selection $hwnd1 'nothing') 'nothing selected' 'nothing'
    }

    if ($Only -contains 'tabs') {
        Write-Host 'two tabs'
        $keys = New-Object -ComObject WScript.Shell
        # Keystrokes go to whatever is in front: never type into a window the user has moved to.
        function Send-Keys($text) {
            if ((Front) -ne $hwnd1) { throw 'the Explorer window lost the front; stopped before typing into another app' }
            $keys.SendKeys($text)
        }
        Bring-Front $hwnd1
        Send-Keys '^t'; Start-Sleep -Milliseconds 1500
        Send-Keys '%d'; Start-Sleep -Milliseconds 600
        Send-Keys "$dir2~"
        if (-not (Wait-Until { @(Entries-On $dir2 | Where-Object { [int64]$_.HWND -eq $hwnd1 }).Count -gt 0 } 10000)) {
            Fail 'the second tab did not open (Windows 10 has no tabs)'
        } else {
            $tab2 = @(Entries-On $dir2 | Where-Object { [int64]$_.HWND -eq $hwnd1 })[0]
            Select-Exact @(Entries-On $dir1)[0] @('photo.png')
            Select-Exact $tab2 @('tab.txt')
            Bring-Front $hwnd1
            Expect-Files (Read-Selection $hwnd1 'second tab') @("$dir2\tab.txt") 'second tab showing'
            Send-Keys '^{TAB}'; Start-Sleep -Milliseconds 1000
            Expect-Files (Read-Selection $hwnd1 'first tab') @("$dir1\photo.png") 'first tab showing'
        }
    }

    if ($Only -contains 'window') {
        Write-Host 'a second window'
        $window2 = Open-Window $dir2 @($hwnd1)
        $hwnd2 = [int64]$window2.HWND
        Select-Exact $window2 @('other.png'); Bring-Front $hwnd2
        $text = Read-Selection $hwnd2 'second window'
        Expect-Files $text @("$dir2\other.png") 'second window'
        Expect-Line $text 'first choices: [Convert(Image), Pick(Zip), Pick(More)]' 'second window'
    }

    if ($Only -contains 'desktop') {
        Write-Host 'the desktop'
        $desktop = [Environment]::GetFolderPath('DesktopDirectory')
        $name = "breve-check-explorer-$PID.txt"
        $path = Join-Path $desktop $name
        Set-Content -NoNewline -Path $path -Value 'scratch'
        try {
            # PowerShell passes $null to a string parameter as "", which matches no Progman.
            $progman = [Ex]::FindWindow('Progman', [NullString]::Value)
            [void][Ex]::SetForegroundWindow($progman)
            if (-not (Wait-Until { (Front) -eq $progman.ToInt64() } 1500)) {
                # The foreground lock refuses a background process; Show desktop is allowed.
                (New-Object -ComObject Shell.Application).ToggleDesktop(); $script:toggled = $true
                if (-not (Wait-Until { (Front) -eq $progman.ToInt64() } 3000)) { throw 'could not bring the desktop to the front' }
            }
            # The desktop's folder object has no SelectItem; its icon view's UIA list items do.
            Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
            $view = [Ex]::FindWindowEx($progman, [IntPtr]::Zero, 'SHELLDLL_DefView', [NullString]::Value)
            if ($view -eq [IntPtr]::Zero) {
                $script:view = [IntPtr]::Zero
                [void][Ex]::EnumWindows({ param($h, $l)
                    $class = New-Object Text.StringBuilder 64
                    [void][Ex]::GetClassName($h, $class, 64)
                    $child = if ($class.ToString() -eq 'WorkerW') { [Ex]::FindWindowEx($h, [IntPtr]::Zero, 'SHELLDLL_DefView', [NullString]::Value) } else { [IntPtr]::Zero }
                    if ($child -ne [IntPtr]::Zero) { $script:view = $child; return $false }
                    $true
                }, [IntPtr]::Zero)
                $view = $script:view
            }
            $root = [Windows.Automation.AutomationElement]::FromHandle($view)
            $isItem = New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::ListItem)
            if (-not (Wait-Until { $script:item = @($root.FindAll('Descendants', $isItem) | Where-Object { $_.Current.Name -ieq $name })[0]; $script:item } 5000)) {
                throw "the desktop doesn't show $name"
            }
            $script:item.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select()
            Start-Sleep -Milliseconds 500
            Expect-Files (Read-Selection (Front) 'desktop') @($path) 'desktop'
        } finally {
            Remove-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue
            if ($script:toggled) { (New-Object -ComObject Shell.Application).ToggleDesktop() }
        }
    }
} finally {
    foreach ($hwnd in All-Hwnds) { if ($before -notcontains $hwnd) { Close-Window $hwnd } }
    Remove-Item -Recurse -Force $dir1, $dir2 -ErrorAction SilentlyContinue
}
if ($failures) { Write-Host "$failures failed" -ForegroundColor Red; exit 1 }
Write-Host 'all passed'
