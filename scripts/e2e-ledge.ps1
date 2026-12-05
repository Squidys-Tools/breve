# End-to-end check of the ledge on a live desktop, driving the real input chain:
#   click the pill to open the notch -> drag a chip out onto a separate app (it must receive the
#   file and the chip must leave the ledge) -> Escape mid-drag (the chip must stay) -> remove a
#   chip with its cross -> a chip's right-click menu takes the keyboard -> click a chip to open it
#   -> the bin -> drop a file from another app onto the island (it must still be a drop target
#   after being dragged out of).
# Moves the real cursor for ~30s. Opens (and closes) one Explorer window for the open check.
# usage: e2e-ledge.ps1 [-Exe target\release\breve.exe]
param([string]$Exe = "$PSScriptRoot\..\target\release\breve.exe")
$ErrorActionPreference = 'Stop'
Import-Module "$PSScriptRoot\lib\Breve.psm1" -DisableNameChecking
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @"
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text;
public static class Native {
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X; public int Y; }
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(POINT p);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int dx, int dy, uint d, UIntPtr e);
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr e);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  public static IntPtr VisibleWindowOf(uint pid) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid && IsWindowVisible(h)) { found = h; return false; } return true; }, IntPtr.Zero);
    return found;
  }
  public static IntPtr[] VisibleWindowsOfClass(string cls) {
    var list = new List<IntPtr>();
    EnumWindows((h, l) => { var s = new StringBuilder(256); GetClassName(h, s, 256); if (s.ToString() == cls && IsWindowVisible(h)) list.Add(h); return true; }, IntPtr.Zero);
    return list.ToArray();
  }
}
"@
$LEFTDOWN = 0x2; $LEFTUP = 0x4; $RIGHTDOWN = 0x8; $RIGHTUP = 0x10

$work = Join-Path $env:TEMP 'breve-e2e-ledge'
Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory $work | Out-Null
$files = 'ledge-a.txt', 'ledge-b.txt', 'ledge-c.txt' | ForEach-Object { $p = Join-Path $work $_; Set-Content $p "breve $_"; $p }
$dir = Join-Path $work 'ledge-dir'; New-Item -ItemType Directory $dir | Out-Null
$appLog = Join-Path $work 'app.log'
$tgtLog = Join-Path $work 'target.log'
$shots = Join-Path (Split-Path $PSScriptRoot) 'shots'
New-Item -ItemType Directory $shots -Force | Out-Null

# Settles 120 ms before pressing, not the module's 150.
function Click($x, $y) {
    Move-Cursor $x $y; Start-Sleep -Milliseconds 120
    [Native]::mouse_event($LEFTDOWN, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 50
    [Native]::mouse_event($LEFTUP, 0, 0, 0, [UIntPtr]::Zero)
}
function Tap($vk) { [Native]::keybd_event($vk, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 40; [Native]::keybd_event($vk, 0, 2, [UIntPtr]::Zero); Start-Sleep -Milliseconds 150 }
function Menu-Up { @([Native]::VisibleWindowsOfClass('#32768') | Where-Object { $p = 0; [void][Native]::GetWindowThreadProcessId($_, [ref]$p); $p -eq $app.Id }).Count -gt 0 }
# Right-click chip $i (a full press and release, as a hand does) and press $keys in its menu, then
# check the menu closed and logged exactly $expect ('' for nothing picked).
function Use-ChipMenu($i, $keys, $expect, $what) {
    Ensure-Open
    $c = Chip-Center $i; Assert-Ours $c[0] $c[1] "chip $i"
    $before = Log-Count $appLog 'breve: chip '
    Move-Cursor $c[0] $c[1]; Start-Sleep -Milliseconds 120
    [Native]::mouse_event($RIGHTDOWN, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 50
    [Native]::mouse_event($RIGHTUP, 0, 0, 0, [UIntPtr]::Zero)
    if (-not (Wait-Until { Menu-Up } 2500)) { throw "the chip menu did not open ($what)" }
    Start-Sleep -Milliseconds 300
    if ((Log-Count $appLog 'breve: chip ') -ne $before) { throw "releasing the right button picked an item ($what)" }
    foreach ($k in $keys) { if ($k -is [string]) { & "$PSScriptRoot\shot.ps1" -Out (Join-Path $shots $k) } else { Tap $k } }
    if (-not (Wait-Until { -not (Menu-Up) } 2000)) { throw "the keys did not reach the chip menu ($what)" }
    Start-Sleep -Milliseconds 300
    $picked = @(Select-String -Path $appLog -Pattern 'breve: chip ' | Select-Object -Skip $before | ForEach-Object { $_.Line -replace '.*breve: chip ', '' })
    if ($expect -eq '' -and $picked.Count -ne 0) { throw "$what picked [$($picked -join ', ')], not nothing" }
    if ($expect -ne '' -and ($picked.Count -ne 1 -or $picked[0] -notmatch $expect)) { throw "$what picked [$($picked -join ', ')], not $expect" }
}
function Pill-Rect {
    $h = [Native]::VisibleWindowOf($app.Id)
    if ($h -eq [IntPtr]::Zero) { throw 'the island has no visible window' }
    $r = New-Object Native+RECT; [void][Native]::GetWindowRect($h, [ref]$r); $r
}
function Is-Open { (Pill-Rect).Bottom - (Pill-Rect).Top -ge 100 * $scale }
# Click the idle pill to open the notch, which opens on Home, then the ledge's button in the page
# capsule under it (the second of four, 42px apart), and wait for the springs to settle.
function Ensure-Open {
    if (-not (Is-Open)) {
        $r = Pill-Rect
        Click (($r.Left + $r.Right) / 2) (($r.Top + $r.Bottom) / 2)
        $sw = [Diagnostics.Stopwatch]::StartNew()
        while (-not (Is-Open)) { if ($sw.ElapsedMilliseconds -gt 3000) { throw 'clicking the pill did not open the tray' }; Start-Sleep -Milliseconds 30 }
        Start-Sleep -Milliseconds 500
        $turns = Log-Count $appLog 'breve: page Ledge'
        $r = Pill-Rect
        Click ((($r.Left + $r.Right) / 2) - 21 * $scale) ($r.Bottom - 16 * $scale)
        if (-not (Wait-Until { (Log-Count $appLog 'breve: page Ledge') -gt $turns } 2000)) { throw 'the capsule did not turn to the ledge' }
        Start-Sleep -Milliseconds 500
    }
}
# Where things are inside the open notch, from its layout: the window leaves 16px either side for
# the notch's ears, then 10px padding, a 28px row of round buttons, 6px gap, and a row of 104px
# chips 6px apart, each a 66px picture frame (6px down, centred) over its name.
$ear = 16   # notch::EAR
function Chip-Center($i) { $r = Pill-Rect; @(($r.Left + ($ear + 10 + 110 * $i + 52) * $scale), ($r.Top + 83 * $scale)) }
function Cross-Center($i) { $r = Pill-Rect; @(($r.Left + ($ear + 10 + 110 * $i + 78) * $scale), ($r.Top + 57 * $scale)) }
function Assert-Ours($x, $y, $what) {
    $pt = New-Object Native+POINT; $pt.X = [int]$x; $pt.Y = [int]$y
    $ownerPid = 0; [void][Native]::GetWindowThreadProcessId([Native]::WindowFromPoint($pt), [ref]$ownerPid)
    if ($ownerPid -ne $app.Id) { throw "$what is not under the cursor (that window belongs to pid $ownerPid); aborting" }
}
# Press a chip and drag it onto the fixture window. -Escape cancels mid-drag instead of dropping.
function Drag-Chip($i, [switch]$Escape) {
    $c = Chip-Center $i
    Assert-Ours $c[0] $c[1] "chip $i"
    Move-Cursor $c[0] $c[1]; Start-Sleep -Milliseconds 150
    [Native]::mouse_event($LEFTDOWN, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 100
    $tx = $tgtX + 160; $ty = $tgtY + 100
    foreach ($d in 4, 8, 12, 16) { Move-Cursor ($c[0] + $d) $c[1]; Start-Sleep -Milliseconds 15 }
    $fx = $c[0] + 16; $fy = $c[1]
    for ($s = 1; $s -le 25; $s++) {
        Move-Cursor ($fx + ($tx - $fx) * $s / 25) ($fy + ($ty - $fy) * $s / 25)
        Start-Sleep -Milliseconds 15
    }
    Start-Sleep -Milliseconds 300
    if ($Escape) { [Native]::keybd_event(0x1B, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 250; [Native]::keybd_event(0x1B, 0, 2, [UIntPtr]::Zero); Start-Sleep -Milliseconds 150 }
    [Native]::mouse_event($LEFTUP, 0, 0, 0, [UIntPtr]::Zero)
}

$tgtX = 300; $tgtY = 500
$app = Start-Breve -Exe $Exe -Log $appLog -Env @{
    BREVE_LOG = '1'
    # Keep the notch down at rest, so there is something to click.
    BREVE_IDLE = 'peek'
    BREVE_SEED = ($files + $dir) -join ';'
    BREVE_STATE = Join-Path $work 'ledge.state'
    # A playing song changes the peek this clicks.
    BREVE_NO_MEDIA = '1'
    BREVE_NO_KITS = '1'
}
$tgt = Start-Process powershell -ArgumentList @('-NoProfile', '-STA', '-File', "$PSScriptRoot\drop-target.ps1", $tgtX, $tgtY, $tgtLog) -PassThru
$failed = $null
$src = $null
try {
    if (-not (Wait-Log $appLog 'seeded 4' 8000)) { throw 'the ledge was never seeded' }
    if (-not (Wait-Log $tgtLog 'target: ready' 8000)) { throw 'the drop target never came up' }
    Start-Sleep -Milliseconds 600
    & "$PSScriptRoot\shot.ps1" -Out (Join-Path $shots 'ledge-0-idle.png')

    # 1. Click the pill: the notch opens with four chips.
    Ensure-Open
    & "$PSScriptRoot\shot.ps1" -Out (Join-Path $shots 'ledge-1-open.png')

    # 2. Drag chip 0 (ledge-a.txt) onto the other app: it must receive the file, and the chip leaves.
    Drag-Chip 0
    if (-not (Wait-Log $tgtLog 'target: dropped .*ledge-a\.txt' 3000)) { throw 'the drop target never received ledge-a.txt' }
    if (-not (Wait-Log $appLog 'dragout done ledge-a\.txt \(dropped\)' 3000)) { throw 'the island did not see the drag out complete' }
    if (-not (Wait-Log $appLog 'ledge now 3' 2000)) { throw 'the dragged-out chip did not leave the ledge' }
    if (Test-Path $files[0]) { } else { throw 'dragging out must not delete the original file' }

    # 3. Drag chip 0 (now ledge-b.txt) and press Escape: nothing is delivered, the chip stays.
    Ensure-Open
    Drag-Chip 0 -Escape
    if (-not (Wait-Log $appLog 'dragout done ledge-b\.txt \(cancelled\)' 3000)) { throw 'Escape did not cancel the drag out' }
    Start-Sleep -Milliseconds 300
    if (Select-String -Path $tgtLog -Pattern 'ledge-b' -Quiet) { throw 'the cancelled drag still delivered ledge-b.txt' }
    if ((Log-Count $appLog 'ledge now') -ne 2) { throw 'the cancelled drag changed the ledge' }   # seeded + ledge-a leaving

    # 4. The chip's cross removes it from the ledge (not from disk) without opening it.
    Ensure-Open
    $c = Chip-Center 0; Move-Cursor $c[0] $c[1]; Start-Sleep -Milliseconds 200
    & "$PSScriptRoot\shot.ps1" -Out (Join-Path $shots 'ledge-2-hover.png')
    $x = Cross-Center 0; Assert-Ours $x[0] $x[1] 'the remove cross'
    Click $x[0] $x[1]
    if (-not (Wait-Log $appLog 'removed ledge-b\.txt' 2000)) { throw 'the cross did not remove the chip' }
    if (-not (Wait-Log $appLog 'ledge now 2' 1000)) { throw 'the ledge did not shrink to two' }
    if (Select-String -Path $appLog -Pattern 'open ledge-b' -Quiet) { throw 'clicking the cross also opened the file' }
    if (-not (Test-Path $files[1])) { throw 'removing a chip must not delete the file' }

    # 5. A chip's right-click menu takes the keyboard, and hands the foreground back when it closes:
    #    Escape picks nothing, an arrow highlights a row, and R (Remove from ledge) removes ledge-c.
    $fg = [Native]::GetForegroundWindow()
    Use-ChipMenu 0 @(0x1B) '' 'Escape'
    Use-ChipMenu 0 @(0x26, 'ledge-3-menu-key.png', 0x1B) '' 'Up, then Escape'
    Use-ChipMenu 0 @(0x52) '^Remove ledge-c\.txt$' 'R'
    if (-not (Wait-Log $appLog 'ledge now 1' 1000)) { throw 'R did not remove the chip' }
    if ([Native]::GetForegroundWindow() -ne $fg) { throw 'the chip menu did not hand the foreground back' }

    # 6. Clicking a chip opens it: chip 0 is now the folder, which opens in Explorer.
    Ensure-Open
    $before = @([Native]::VisibleWindowsOfClass('CabinetWClass'))
    $c = Chip-Center 0; Assert-Ours $c[0] $c[1] 'the folder chip'
    Click $c[0] $c[1]
    if (-not (Wait-Log $appLog 'open ledge-dir \(ok\)' 3000)) { throw 'clicking the folder chip did not open it' }
    Start-Sleep -Milliseconds 1500
    # Close only a window that is new (a folder opened as a tab of an existing window is left alone).
    foreach ($h in [Native]::VisibleWindowsOfClass('CabinetWClass')) { if ($before -notcontains $h) { [void][Native]::SendMessage($h, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) } }

    # 7. The bin, with nothing picked, empties the ledge.
    Ensure-Open
    $r = Pill-Rect; $cx = $r.Left + ($ear + 436) * $scale; $cy = $r.Top + 24 * $scale
    Assert-Ours $cx $cy 'the bin button'
    Click $cx $cy
    if (-not (Wait-Log $appLog 'ledge now 0' 2000)) { throw 'the bin did not empty the ledge' }
    Start-Sleep -Milliseconds 300
    & "$PSScriptRoot\shot.ps1" -Out (Join-Path $shots 'ledge-4-empty.png')

    # 8. The island must still take drops from other apps after its own chips were dragged out
    #    (a drag out pauses its drop target and has to put it back).
    $srcLog = Join-Path $work 'source.log'
    $payload = Join-Path $work 'ledge-in.txt'; Set-Content $payload 'breve ledge-in'
    $srcX = 700; $srcY = 500
    $src = Start-Process powershell -ArgumentList @('-NoProfile', '-STA', '-File', "$PSScriptRoot\drag-source.ps1", $payload, $srcX, $srcY, $srcLog) -PassThru
    if (-not (Wait-Log $srcLog 'source: ready' 8000)) { throw 'the external drag source never came up' }
    Start-Sleep -Milliseconds 600
    $r = Pill-Rect
    $tx = ($r.Left + $r.Right) / 2; $ty = $r.Top + 12 * $scale
    Assert-Ours $tx $ty 'the island'
    $px = $srcX + 160; $py = $srcY + 110
    Move-Cursor $px $py; Start-Sleep -Milliseconds 100
    [Native]::mouse_event($LEFTDOWN, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 100
    foreach ($d in 6, 12, 18) { Move-Cursor ($px + $d) $py; Start-Sleep -Milliseconds 10 }
    $fx = $px + 18
    for ($i = 1; $i -le 20; $i++) {
        Move-Cursor ($fx + ($tx - $fx) * $i / 20) ($py + ($ty - $py) * $i / 20)
        Start-Sleep -Milliseconds 15
    }
    Start-Sleep -Milliseconds 300
    [Native]::mouse_event($LEFTUP, 0, 0, 0, [UIntPtr]::Zero)
    if (-not (Wait-Log $appLog 'drop \[.*ledge-in\.txt' 3000)) { throw 'the island stopped accepting drops after a drag out' }
    if (-not (Wait-Until { (Log-Count $appLog 'ledge now 1$') -eq 2 } 1000)) { throw 'the dropped file did not land on the ledge' }
    Start-Sleep -Milliseconds 500
    & "$PSScriptRoot\shot.ps1" -Out (Join-Path $shots 'ledge-5-external-drop.png')
} catch {
    $failed = $_
    [Native]::keybd_event(0x1B, 0, 0, [UIntPtr]::Zero); [Native]::keybd_event(0x1B, 0, 2, [UIntPtr]::Zero)
    [Native]::mouse_event($LEFTUP, 0, 0, 0, [UIntPtr]::Zero)
} finally {
    Start-Sleep -Milliseconds 200
    Stop-Breve $app
    Stop-Process -Id $tgt.Id -Force -ErrorAction SilentlyContinue
    if ($src) { Stop-Process -Id $src.Id -Force -ErrorAction SilentlyContinue }
}
"--- app log (render lines omitted)"; if (Test-Path $appLog) { Get-Content $appLog | Where-Object { $_ -notmatch 'breve: render$' } }
"--- target log"; if (Test-Path $tgtLog) { Get-Content $tgtLog }
if ($srcLog -and (Test-Path $srcLog)) { "--- source log"; Get-Content $srcLog }
if ($failed) { "FAIL: $($failed.Exception.Message)"; exit 1 }
"PASS"
