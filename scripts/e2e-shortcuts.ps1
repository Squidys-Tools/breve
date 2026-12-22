# End-to-end check of the launcher's aliases and shortcuts on a live desktop: builds a small app, puts it in the
# Start menu, gives it a shortcut and an alias in the launcher with real keystrokes, and presses the shortcut. It
# must open the app, then bring it forward from behind another window instead of opening it twice; the same for the
# Settings app, whose window another program hosts. Keys this script holds must be refused, and a removed shortcut
# must do nothing. Uses a data folder of its own, so your aliases and shortcuts are left alone; the Start menu entry
# is removed at the end. Types, and opens and closes windows, for ~60s: keep your hands off.
# usage: e2e-shortcuts.ps1 [-Exe target\release\breve.exe] [-Out shots\shortcuts]
param(
    [string]$Exe = "$PSScriptRoot\..\target\release\breve.exe",
    [string]$Out = "$PSScriptRoot\..\shots\shortcuts"
)
$ErrorActionPreference = 'Stop'
Import-Module "$PSScriptRoot\lib\Breve.psm1" -DisableNameChecking
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force -Path $Out | Out-Null
$Out = (Resolve-Path $Out).Path
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text;
public static class ShortcutsCheck {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr e);
  [DllImport("user32.dll")] public static extern uint MapVirtualKeyW(uint code, uint kind);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool RegisterHotKey(IntPtr h, int id, uint mods, uint vk);
  [DllImport("user32.dll")] public static extern bool UnregisterHotKey(IntPtr h, int id);
  [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc cb, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
  public static string TitleOf(IntPtr h) { var s = new StringBuilder(256); GetWindowTextW(h, s, 256); return s.ToString(); }
  public static string ClassOf(IntPtr h) { var s = new StringBuilder(256); GetClassNameW(h, s, 256); return s.ToString(); }
  public static IntPtr[] Titled(string title) {
    var found = new List<IntPtr>();
    EnumWindows((h, l) => { if (IsWindowVisible(h) && TitleOf(h) == title) found.Add(h); return true; }, IntPtr.Zero);
    return found.ToArray();
  }
}
"@
$CTRL = 0x11; $SHIFT = 0x10; $ALT = 0x12; $ENTER = 0x0D; $BACK = 0x08; $ESC = 0x1B; $UP = 0x2; $WM_CLOSE = 0x10

function Pump($ms) {
    $sw = [Diagnostics.Stopwatch]::StartNew()
    while ($sw.ElapsedMilliseconds -lt $ms) { [System.Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 5 }
}
function Key($vk, $flags = 0) {
    [ShortcutsCheck]::keybd_event($vk, [byte][ShortcutsCheck]::MapVirtualKeyW($vk, 0), $flags, [UIntPtr]::Zero)
    Pump 25
}
function Press([int[]]$keys) {
    foreach ($key in $keys) { Key $key }
    [array]::Reverse($keys)
    foreach ($key in $keys) { Key $key $UP }
    Pump 400
}
function Type-Letters([string]$text) { foreach ($char in $text.ToUpper().ToCharArray()) { Press ([int]$char) } }
function Shot($name) {
    $bitmap = New-Object System.Drawing.Bitmap $screen.Width, $screen.Height
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    $graphics.CopyFromScreen($screen.Location, [System.Drawing.Point]::Empty, $screen.Size)
    $bitmap.Save("$Out\$name.png", [System.Drawing.Imaging.ImageFormat]::Png)
    $graphics.Dispose(); $bitmap.Dispose()
}
$failures = @()
function Check($name, [scriptblock]$cond, $ms = 4000) {
    $sw = [Diagnostics.Stopwatch]::StartNew()
    while (-not ($ok = [bool](& $cond)) -and $sw.ElapsedMilliseconds -lt $ms) { Pump 50 }
    $line = "$name`: $(if ($ok) { "ok, $($sw.ElapsedMilliseconds) ms" } else { "failed; $(Front) '$(Title)' is in front, saved $(Saved)" })"
    Write-Host $line
    if ($env:GITHUB_ACTIONS) { Write-Host "::$(if ($ok) { 'notice' } else { 'error' }) title=shortcuts::$line" }
    if (-not $ok) { Shot ($name -replace '\W+', '-'); $script:failures += $name }
}
function Front { [ShortcutsCheck]::ClassOf([ShortcutsCheck]::GetForegroundWindow()) }
function Title { [ShortcutsCheck]::TitleOf([ShortcutsCheck]::GetForegroundWindow()) }
function Saved { if (Test-Path $bindings) { [IO.File]::ReadAllText($bindings) } }
# The launcher, open with the app found.
function Find-App([string]$search = 'qzxprobe') {
    Start-Process $Exe -ArgumentList '--do', 'launcher' -Wait
    Pump 1500
    Type-Letters $search
}
function Show-Form { $form.Activate(); Click ($form.Left + 200) ($form.Top + 100); Pump 300 }

$SETTINGS = 'windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel'
$PROBE = 'Qzxprobe'; $HOSTED = 'ApplicationFrameWindow'
$data = Join-Path ([IO.Path]::GetTempPath()) "breve-shortcuts-$PID"
$bindings = "$data\breve\launcher\bindings.json"
New-Item -ItemType Directory -Force (Split-Path $bindings) | Out-Null
[IO.File]::WriteAllText($bindings, "{`"$SETTINGS`":{`"name`":`"Settings`",`"shortcut`":`"Ctrl+Alt+F8`"}}")

# Windows PowerShell's compiler makes an exe; PowerShell 7's doesn't.
$target = "$Out\probe.exe"
$code = "using System.Windows.Forms; static class $PROBE { static void Main() { Application.Run(new Form { Text = typeof($PROBE).Name, Width = 500, Height = 240 }); } }"
powershell.exe -NoProfile -Command "Add-Type -OutputType WindowsApplication -OutputAssembly '$target' -ReferencedAssemblies System.Windows.Forms -TypeDefinition '$code'"
if (-not (Test-Path $target)) { throw 'the probe app did not build' }
$entry = Join-Path ([Environment]::GetFolderPath('Programs')) "$PROBE.lnk"
$link = (New-Object -ComObject WScript.Shell).CreateShortcut($entry)
$link.TargetPath = $target; $link.Save()
if (-not (Wait-Until { Get-StartApps $PROBE } 20000)) { Remove-Item $entry; throw 'the Start menu never listed the probe app' }

# TEMP: how the shell lists a link to the temp folder, with and without the other LOCALAPPDATA.
Copy-Item $target "$data\second.exe"
$second = Join-Path ([Environment]::GetFolderPath('Programs')) 'Qzxsecond.lnk'
$link = (New-Object -ComObject WScript.Shell).CreateShortcut($second)
$link.TargetPath = "$data\second.exe"; $link.Save()
[void](Wait-Until { Get-StartApps Qzxsecond } 20000)
$listing = "$data\listing.ps1"
[IO.File]::WriteAllText($listing, @'
$items = @((New-Object -ComObject Shell.Application).NameSpace('shell:AppsFolder').Items())
"DIAG LOCALAPPDATA=$env:LOCALAPPDATA count=$($items.Count)"
foreach ($item in $items) { "DIAG   $($item.Name) | $($item.Path) | $($item.ExtendedProperty('System.Link.TargetParsingPath'))" }
'@)
powershell.exe -NoProfile -ExecutionPolicy Bypass -File $listing | Write-Host
$before = $env:LOCALAPPDATA; $env:LOCALAPPDATA = $data
powershell.exe -NoProfile -ExecutionPolicy Bypass -File $listing | Write-Host
$env:LOCALAPPDATA = $before

$log = "$Out\breve.log"
$form = $null; $realData = $env:LOCALAPPDATA
$app = Start-Breve $Exe @{
    BREVE_LOG = '1'; BREVE_WELCOME = '0'; BREVE_NO_MEDIA = '1'; LOCALAPPDATA = $data
} $log
try {
    # Start-Breve's own cleanup would remove it from this shell for good.
    $app.BreveEnv = @($app.BreveEnv | Where-Object { $_ -ne 'LOCALAPPDATA' })
    $form = New-Object System.Windows.Forms.Form
    $form.Text = 'Shortcuts check'; $form.StartPosition = 'Manual'; $form.TopMost = $true
    $form.Location = New-Object System.Drawing.Point 60, 560
    $form.Size = New-Object System.Drawing.Size 400, 180
    $form.Show(); Pump 300
    if (-not [ShortcutsCheck]::RegisterHotKey($form.Handle, 1, 3, 0x76)) { throw 'Ctrl+Alt+F7 is taken' }
    Check 'the app list is read' { Test-Path "$data\breve\launcher\index.json" } 20000

    Show-Form; Find-App; Pump 400; Shot 'found'
    Press $CTRL, $SHIFT, 0x4B; Pump 600; Shot 'card'
    Press $CTRL, $ALT, 0x76
    Pump 600; Shot 'another-app-has-it'
    Check 'keys another program holds are refused' { (Saved) -notmatch $PROBE }
    Press $CTRL, $ALT, 0x75
    Check 'the shortcut is saved' { (Saved) -match '"name":"Qzxprobe","shortcut":"Ctrl\+Alt\+F6"' }
    Press $CTRL, $SHIFT, 0x41
    Type-Letters 'np'; Press $ENTER
    Check 'the alias is saved' { (Saved) -match '"alias":"np"' }
    Pump 400; Shot 'row'
    Press $ESC; Pump 800

    Show-Form
    Press $CTRL, $ALT, 0x75
    Check 'the shortcut opens the app' { (Title) -eq $PROBE } 10000
    Pump 800; Show-Form
    Check 'another window is in front' { [ShortcutsCheck]::GetForegroundWindow() -eq $form.Handle }
    Press $CTRL, $ALT, 0x75
    Check 'the shortcut brings the app forward' { (Title) -eq $PROBE }
    Pump 1500
    Check 'the app is open once' { @([ShortcutsCheck]::Titled($PROBE)).Count -eq 1 }

    Show-Form; Press $CTRL, $ALT, 0x77
    Check 'the shortcut opens Settings' { (Front) -eq $HOSTED } 15000
    Pump 1500; Show-Form; Press $CTRL, $ALT, 0x77
    Check 'the shortcut brings Settings forward' { (Front) -eq $HOSTED }
    Check 'as the window it had' { Select-String -Path $log -Pattern 'brings windows.immersive' -Quiet }

    Show-Form; Find-App 'np'
    Pump 400; Shot 'alias'
    Press $ENTER
    Check 'the alias finds the app' { (Title) -eq $PROBE } 8000

    foreach ($window in [ShortcutsCheck]::Titled($PROBE)) { [void][ShortcutsCheck]::PostMessageW($window, $WM_CLOSE, 0, 0) }
    Check 'the app closes' { -not [ShortcutsCheck]::Titled($PROBE) }
    Show-Form; Find-App
    Press $CTRL, 0x4B
    Pump 500; Shot 'actions'
    Type-Letters 'remove'; Press 0x20; Type-Letters 'shortcut'; Press $ENTER
    Check 'the shortcut is removed' { (Saved) -notmatch 'F6' }
    Press $ESC; Pump 800; Show-Form
    Press $CTRL, $ALT, 0x75; Pump 1500
    Check 'a removed shortcut does nothing' { -not [ShortcutsCheck]::Titled($PROBE) }

    if ($app.HasExited) { throw "breve exited ($($app.ExitCode))" }
    if ($failures) { throw "failed: $($failures -join ', ')" }
    'ok: aliases and shortcuts work'
} finally {
    foreach ($key in $CTRL, $SHIFT, $ALT) { Key $key $UP }
    foreach ($window in [ShortcutsCheck]::Titled($PROBE)) { [void][ShortcutsCheck]::PostMessageW($window, $WM_CLOSE, 0, 0) }
    if ($form) { [void][ShortcutsCheck]::UnregisterHotKey($form.Handle, 1); $form.Dispose() }
    Stop-Breve $app
    Write-Host "DIAG index: $([IO.File]::ReadAllText("$data\breve\launcher\index.json"))"
    Remove-Item $second -ErrorAction SilentlyContinue
    if ($failures) { Write-Host "breve said:"; Get-Content $log | Where-Object { $_ -ne 'breve: render' } | Select-Object -Last 60 | Write-Host }
    foreach ($shot in 'found', 'card', 'another-app-has-it', 'row', 'alias', 'actions') {
        if (-not (Test-Path "$Out\$shot.png")) { continue }
        $image = [System.Drawing.Image]::FromFile("$Out\$shot.png")
        $small = New-Object System.Drawing.Bitmap $image, 800, ([int](800 * $image.Height / $image.Width))
        $stream = New-Object IO.MemoryStream; $small.Save($stream, [System.Drawing.Imaging.ImageFormat]::Jpeg)
        Write-Host "SHOT $shot $([Convert]::ToBase64String($stream.ToArray()))"
    }
    $env:LOCALAPPDATA = $realData
    Remove-Item $entry -ErrorAction SilentlyContinue
    Remove-Item $data -Recurse -Force -ErrorAction SilentlyContinue
}
