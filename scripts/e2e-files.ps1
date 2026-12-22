# End-to-end check of file search on a live desktop: makes a small folder of files, has breve read only that, and
# searches it from the launcher with real keystrokes. Files must be found, one made meanwhile too, a copied one must
# be on the clipboard, Enter must open one, and a folder left out must be gone from the results. Captures the
# previews and the Files settings into -Out for a look. Uses a launcher folder of its own, so your places and index
# are left alone, but puts a file on your clipboard. Types, and opens and closes windows, for ~60s: keep your hands off.
# -On puts the files somewhere else than the temporary folder, such as a stick with another file system.
# usage: e2e-files.ps1 [-Exe target\release\breve.exe] [-Out shots\files] [-On E:\]
param(
    [string]$Exe = "$PSScriptRoot\..\target\release\breve.exe",
    [string]$Out = "$PSScriptRoot\..\shots\files",
    [string]$On = [IO.Path]::GetTempPath()
)
$ErrorActionPreference = 'Stop'
Import-Module "$PSScriptRoot\lib\Breve.psm1" -DisableNameChecking
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force -Path $Out | Out-Null
$Out = (Resolve-Path $Out).Path
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text;
public static class FilesCheck {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr e);
  [DllImport("user32.dll")] public static extern uint MapVirtualKeyW(uint code, uint kind);
  [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc cb, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
  public static IntPtr[] Titled(string part) {
    var found = new List<IntPtr>();
    EnumWindows((h, l) => {
      var title = new StringBuilder(256); GetWindowTextW(h, title, 256);
      if (IsWindowVisible(h) && title.ToString().Contains(part)) found.Add(h);
      return true;
    }, IntPtr.Zero);
    return found.ToArray();
  }
}
"@
$CTRL = 0x11; $ENTER = 0x0D; $ESC = 0x1B; $UP = 0x2; $WM_CLOSE = 0x10

function Key($vk, $flags = 0) {
    [FilesCheck]::keybd_event($vk, [byte][FilesCheck]::MapVirtualKeyW($vk, 0), $flags, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 25
}
function Press([int[]]$keys) {
    foreach ($key in $keys) { Key $key }
    [array]::Reverse($keys)
    foreach ($key in $keys) { Key $key $UP }
    Start-Sleep -Milliseconds 100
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
function Check($name, [scriptblock]$cond, $ms = 5000) {
    $ok = Wait-Until $cond $ms
    $line = "$name`: $(if ($ok) { 'ok' } else { 'failed' })"
    Write-Host $line
    if ($env:GITHUB_ACTIONS) { Write-Host "::$(if ($ok) { 'notice' } else { 'error' }) title=files::$line" }
    if (-not $ok) { Shot ($name -replace '\W+', '-'); $script:failures += $name }
}
# What the last search found.
function Found {
    $line = Select-String -Path $log -Pattern 'files found (\d+)' | Select-Object -Last 1
    if ($line) { [int]$line.Matches[0].Groups[1].Value } else { -1 }
}
# The launcher's page of files, searched for this.
function Search([string]$text) {
    Press $ESC; Press $ESC; Press $ESC; Start-Sleep -Milliseconds 700
    Start-Process $Exe -ArgumentList '--do', 'files' -Wait
    Start-Sleep -Milliseconds 1200
    Type-Letters $text
    Start-Sleep -Milliseconds 900
}

$data = Join-Path ([IO.Path]::GetTempPath()) "breve-files-$PID"
$files = Join-Path $On "breve-files-$PID-searched"
$places = "$data\file-search.json"
foreach ($folder in $data, "$files\Pictures\Lisbon", "$files\Projects\harbour\src", "$files\Documents") {
    New-Item -ItemType Directory -Force $folder | Out-Null
}
$picture = New-Object System.Drawing.Bitmap 1200, 800
$graphics = [System.Drawing.Graphics]::FromImage($picture)
$sky = New-Object System.Drawing.Drawing2D.LinearGradientBrush ([System.Drawing.Point]::Empty), (New-Object System.Drawing.Point 0, 800), ([System.Drawing.Color]::MidnightBlue), ([System.Drawing.Color]::Coral)
$graphics.FillRectangle($sky, 0, 0, 1200, 800)
$graphics.FillEllipse([System.Drawing.Brushes]::Moccasin, 700, 420, 160, 160)
$graphics.Dispose()
$picture.Save("$files\Pictures\Lisbon\Lisbon sunset.jpg", [System.Drawing.Imaging.ImageFormat]::Jpeg)
$picture.Dispose()
Set-Content "$files\Projects\harbour\src\tide.rs" "//! When the tide turns.`n`nuse std::time::Duration;`n`npub fn turns(hours: u64) -> Duration {`n    Duration::from_secs(hours * 3600)`n}"
Set-Content "$files\Documents\qzxnotes.txt" "Notes for the harbour project`n`nAsk about the moorings."
foreach ($number in 1..40) { Set-Content "$files\Documents\Invoice $number.csv" "Item,Total`nMooring,$number" }
# Drives already met stay off, or the whole computer would be read.
$met = @((Get-PSDrive -PSProvider FileSystem).Root)
[IO.File]::WriteAllText($places, (@{ home = $false; added = @($files); met = $met; left_out = @(); hidden = $false } | ConvertTo-Json))

$log = "$Out\breve.log"
$app = Start-Breve $Exe @{
    BREVE_LOG = '1'; BREVE_WELCOME = '0'; BREVE_NO_MEDIA = '1'; BREVE_STATE = "$data\shelf.txt"; BREVE_LAUNCHER = $data
} $log
try {
    Check 'the folder is read' { Test-Path "$data\files\files-*.idx" } 20000

    Search 'sunset'
    Check 'a picture is found' { (Found) -eq 1 }
    Start-Sleep 2; Shot 'picture'
    [System.Windows.Forms.Clipboard]::Clear()
    Press $CTRL, 0x43
    Check 'Ctrl+C copies the file' { "$([System.Windows.Forms.Clipboard]::GetFileDropList())" -like '*\Lisbon\Lisbon sunset.jpg' }

    Search 'tide'
    Check 'a code file is found' { (Found) -eq 1 }
    Start-Sleep 1; Shot 'code'
    Search 'harbour'
    Check 'a folder is found' { (Found) -ge 1 }
    Start-Sleep 1; Shot 'folder'
    Search 'invoice'
    Check 'every invoice is found' { (Found) -eq 40 }
    Shot 'many'
    Search 'lisbon.jpg'
    Check 'a word and an extension are enough' { (Found) -eq 1 }
    Search 'sunsett'
    Check 'a typo is forgiven' { (Found) -eq 1 }

    Set-Content "$files\Projects\harbour\qzxlate.md" '# Made while breve ran'
    Search 'qzxlate'
    Check 'a file made since is found' { (Found) -eq 1 }
    Remove-Item "$files\Projects\harbour\qzxlate.md"
    Search 'qzxlate'
    Check 'a deleted file is not' { (Found) -eq 0 }

    Search 'qzxnotes'
    Press $ENTER
    Check 'Enter opens the file' { [FilesCheck]::Titled('qzxnotes') } 15000
    foreach ($window in [FilesCheck]::Titled('qzxnotes')) { [void][FilesCheck]::PostMessageW($window, $WM_CLOSE, 0, 0) }
    Start-Sleep 1

    Search 'sunset'
    Press $CTRL, 0x4B
    Start-Sleep -Milliseconds 500; Shot 'actions'
    Type-Letters 'leave'; Press $ENTER
    Check 'a folder is left out' { (Get-Content $places -Raw | ConvertFrom-Json).left_out -contains "$files\Pictures\Lisbon" }
    Search 'sunset'
    Check 'and no longer searched' { (Found) -eq 0 }
    Press $ESC; Press $ESC; Press $ESC; Start-Sleep 1

    # The Files section is the fourth down the side of the settings page.
    $middle = $screen.Width / 2
    Move-Cursor $middle (60 * $scale)
    Start-Process $Exe -ArgumentList '--do', 'open', 'settings' -Wait
    Start-Sleep 2
    Click ($middle - 274 * $scale) (101 * $scale)
    Start-Sleep 1; Shot 'settings'

    if ($app.HasExited) { throw "breve exited ($($app.ExitCode))" }
    Select-String -Path $log -Pattern 'files (found|read)' | ForEach-Object { Write-Host $_.Line }
    if ($failures) { throw "failed: $($failures -join ', ')" }
    'ok: files are found, previewed, copied and opened'
} finally {
    Key $CTRL $UP
    foreach ($window in [FilesCheck]::Titled('qzxnotes')) { [void][FilesCheck]::PostMessageW($window, $WM_CLOSE, 0, 0) }
    Stop-Breve $app
    if ($failures) { Write-Host 'breve said:'; Get-Content $log | Where-Object { $_ -ne 'breve: render' } | Select-Object -Last 60 | Write-Host }
    Remove-Item $data, $files -Recurse -Force -ErrorAction SilentlyContinue
}
