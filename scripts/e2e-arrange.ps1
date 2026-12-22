# End-to-end check of Arrange windows on a live desktop, with a window of its own:
#   Caps Lock and an arrow put the window in a half, again in a third, two arrows in a corner ->
#   Space maximizes it and Backspace puts it back -> Escape leaves it alone -> a tap of Caps Lock
#   still toggles it, and an arranging hold doesn't -> held, the ring opens at the pointer and
#   follows it, and letting go puts the window where the pane was. Screenshots of the ring and
#   breve's log go to -Out.
# Switches the Arrange windows kit on for the run and puts the saved lineup and options back.
# Presses Caps Lock, arrows, Space, Backspace and Escape and moves the pointer for ~25s: hands off.
# usage: e2e-arrange.ps1 [-Exe target\release\breve.exe] [-Out shots\arrange]
param(
    [string]$Exe = "$PSScriptRoot\..\target\release\breve.exe",
    [string]$Out = "$PSScriptRoot\..\shots\arrange"
)
$ErrorActionPreference = 'Stop'
Import-Module "$PSScriptRoot\lib\Breve.psm1" -DisableNameChecking
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force -Path $Out | Out-Null
$Out = (Resolve-Path $Out).Path
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class ArrangeCheck {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string cls, string title);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
  [DllImport("user32.dll")] public static extern short GetKeyState(int vk);
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr e);
  [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h, int what, out RECT r, int size);
  // What is seen of the window, without the invisible borders GetWindowRect counts.
  public static RECT Frame(IntPtr h) { RECT r; DwmGetWindowAttribute(h, 9, out r, 16); return r; }
  // The arrows are extended keys.
  public static void Key(byte vk, bool down) {
    uint extended = vk >= 0x25 && vk <= 0x28 ? 1u : 0u;
    keybd_event(vk, 0, extended | (down ? 0u : 2u), UIntPtr.Zero);
  }
}
"@
$CAPS = 0x14; $LEFT = 0x25; $UP = 0x26; $RIGHT = 0x27; $SPACE = 0x20; $BACK = 0x08; $ESC = 0x1B
$TITLE = 'Breve arrange probe'
$script:failed = @(); $script:report = @()

function Down($vk) { [ArrangeCheck]::Key($vk, $true); Start-Sleep -Milliseconds 30 }
function Up($vk) { [ArrangeCheck]::Key($vk, $false); Start-Sleep -Milliseconds 30 }
# Held with Caps Lock, the keys go down in turn and come up together.
function Chord([int[]]$keys) {
    Down $CAPS
    foreach ($vk in $keys) { Down $vk }
    foreach ($vk in $keys) { Up $vk }
    Up $CAPS
}
function Frame {
    $r = [ArrangeCheck]::Frame($probe)
    @($r.Left, $r.Top, $r.Right, $r.Bottom)
}
function Caps-On { [System.Windows.Forms.Control]::IsKeyLocked('CapsLock') }
function Check($name, $ok, $detail) {
    $line = "$(if ($ok) { 'ok' } else { 'FAILED' }): $name ($detail)"
    $line
    $script:report += $line
    if (-not $ok) { $script:failed += $name }
}
# What screenshot `name` shows, for a run nobody watches: the colour at each named point, and the
# hardest step from one pixel to the next along the window's stripes. Glass over them blurs it.
function Look($name, $points) {
    $bitmap = New-Object System.Drawing.Bitmap "$Out\$name.png"
    $colours = foreach ($point in $points.GetEnumerator()) {
        $c = $bitmap.GetPixel($point.Value[0], $point.Value[1])
        '{0} {1:x2}{2:x2}{3:x2}' -f $point.Key, $c.R, $c.G, $c.B
    }
    $step = 0; $last = $null
    foreach ($along in ($first[0] + 40)..($first[0] + 200)) {
        $now = $bitmap.GetPixel($along, $first[3] - 60).G
        if ($null -ne $last) { $step = [math]::Max($step, [math]::Abs($now - $last)) }
        $last = $now
    }
    $bitmap.Dispose()
    $line = "look: $name`: $($colours -join ', '); stripes step $step"
    $line
    $script:report += $line
}
# The window comes to rest within a pixel or two of `want`: left, top, right, bottom.
function Expect($name, $want) {
    $there = Wait-Until {
        $now = Frame
        -not (0..3 | Where-Object { [math]::Abs($now[$_] - $want[$_]) -gt 2 })
    } 2000
    Check $name $there "at $((Frame) -join ','), wanted $($want -join ',')"
}
function Shot($name) {
    $bitmap = New-Object System.Drawing.Bitmap $screen.Width, $screen.Height
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    $graphics.CopyFromScreen($screen.Location, [System.Drawing.Point]::Empty, $screen.Size)
    $bitmap.Save("$Out\$name.png", [System.Drawing.Imaging.ImageFormat]::Png)
    $graphics.Dispose(); $bitmap.Dispose()
}

# The window to arrange, in a process of its own so it keeps painting while this one waits.
$fixture = Join-Path ([IO.Path]::GetTempPath()) "breve-arrange-fixture-$PID.ps1"
@"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
`$form = New-Object System.Windows.Forms.Form
`$form.Text = '$TITLE'; `$form.BackColor = [System.Drawing.Color]::WhiteSmoke
`$form.StartPosition = 'Manual'; `$form.Location = New-Object System.Drawing.Point 260, 180
`$form.Size = New-Object System.Drawing.Size 560, 380
`$form.Add_Paint({ param(`$s, `$e)
    for (`$x = 0; `$x -lt `$form.Width; `$x += 32) { `$e.Graphics.FillRectangle([System.Drawing.Brushes]::Black, `$x, 0, 16, `$form.Height) } })
`$form.Add_Resize({ `$form.Invalidate() })
`$form.Add_Shown({ `$form.Activate() })
[System.Windows.Forms.Application]::Run(`$form)
"@ | Set-Content -Path $fixture -Encoding UTF8

# The user's own lineup and options, put back at the end.
$lineupKey = 'HKCU:\Software\breve'; $optionsKey = 'HKCU:\Software\breve\Droplets'
function Saved($key, $name) { (Get-ItemProperty -Path $key -Name $name -ErrorAction SilentlyContinue).$name }
function Put-Back($key, $name, $value) {
    if ($null -ne $value) { Set-ItemProperty -Path $key -Name $name -Value $value }
    else { Remove-ItemProperty -Path $key -Name $name -ErrorAction SilentlyContinue }
}
$lineup = Saved $lineupKey 'Widgets'; $options = Saved $optionsKey 'arrange'
$capsBefore = Caps-On

$log = "$Out\breve.log"
$state = Join-Path ([IO.Path]::GetTempPath()) "breve-arrange-state-$PID"
$app = $null; $window = $null
try {
    if (-not (Test-Path $lineupKey)) { New-Item -Path $lineupKey -Force | Out-Null }
    Set-ItemProperty -Path $lineupKey -Name 'Widgets' -Value 'arrange'
    Remove-ItemProperty -Path $optionsKey -Name 'arrange' -ErrorAction SilentlyContinue
    $app = Start-Breve $Exe @{ BREVE_LOG = '1'; BREVE_STATE = $state; BREVE_WELCOME = '0' } $log
    Start-Sleep -Seconds 4
    if ($app.HasExited) { throw "breve exited at start ($($app.ExitCode))" }
    $window = Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-WindowStyle', 'Hidden', '-File', $fixture -PassThru
    if (-not (Wait-Until { [ArrangeCheck]::FindWindowW([NullString]::Value, $TITLE) -ne [IntPtr]::Zero } 15000)) {
        throw 'the probe window never showed'
    }
    Start-Sleep -Seconds 1
    $probe = [ArrangeCheck]::FindWindowW([NullString]::Value, $TITLE)
    Click 500 300
    if (-not (Wait-Until { [ArrangeCheck]::GetForegroundWindow() -eq $probe } 3000)) { throw 'the probe window is not in front' }
    if (Caps-On) { Down $CAPS; Up $CAPS; Start-Sleep -Milliseconds 300 }

    $work = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea
    $l, $t, $r, $b = $work.Left, $work.Top, $work.Right, $work.Bottom
    $halfway = [int](($l + $r) / 2); $level = [int](($t + $b) / 2)
    $first = Frame

    Chord $LEFT; Expect 'left half' @($l, $t, $halfway, $b)
    Chord $LEFT; Expect 'left third' @($l, $t, [int]($l + ($r - $l) / 3), $b)
    Chord $RIGHT, $UP; Expect 'top right corner' @($halfway, $t, $r, $level)
    Chord $SPACE
    Check 'maximized' (Wait-Until { [ArrangeCheck]::IsZoomed($probe) } 2000) "at $((Frame) -join ',')"
    Chord $BACK; Expect 'back where it was' $first
    Down $CAPS; Down $LEFT; Up $LEFT; Down $ESC; Up $ESC; Up $CAPS
    Start-Sleep -Milliseconds 400; Expect 'called off' $first
    Check 'arranging leaves Caps Lock alone' (-not (Caps-On)) "on: $(Caps-On)"

    Down $CAPS; Up $CAPS
    Check 'a tap turns Caps Lock on' (Wait-Until { Caps-On } 1000) "on: $(Caps-On)"
    Down $CAPS; Up $CAPS
    Check 'a tap turns it off' (Wait-Until { -not (Caps-On) } 1000) "on: $(Caps-On)"

    $x = [int]($l + ($r - $l) * 0.45); $y = [int]($t + ($b - $t) * 0.5)
    Move-Cursor $x $y; Start-Sleep -Milliseconds 200
    Down $CAPS; Start-Sleep -Milliseconds 900; Shot '1-ring'
    Move-Cursor ($x + 60) $y; Start-Sleep -Milliseconds 900; Shot '2-right-half'
    Move-Cursor ($x + 45) ($y + 45); Start-Sleep -Milliseconds 900; Shot '3-corner'
    Move-Cursor ($x + 16) $y; Start-Sleep -Milliseconds 900; Shot '4-fill'
    Move-Cursor ($x - 60) $y; Start-Sleep -Milliseconds 900; Shot '5-left-half'
    Check 'the ring takes no focus' ([ArrangeCheck]::GetForegroundWindow() -eq $probe) 'the window in front'
    Up $CAPS; Expect 'let go over the left half' @($l, $t, $halfway, $b)
    Start-Sleep -Milliseconds 600; Shot '6-placed'
    $band = [int](48 * $scale); $edge = [int](9 * $scale)
    $points = [ordered]@{
        'ring disc' = @($x, ($y + [int](30 * $scale))); 'ring left' = @(($x - $band), $y)
        'ring right' = @(($x + $band), $y); 'pane edge' = @(($l + $edge), $level)
        'pane' = @(($l + 60), ($b - 60))
    }
    foreach ($name in '1-ring', '2-right-half', '4-fill', '5-left-half') { Look $name $points }
    if ($app.HasExited) { throw "breve exited ($($app.ExitCode))" }
    if ($script:failed) { throw "failed: $($script:failed -join '; ')" }
    'ok: every place, the ring and Caps Lock; read the screenshots in ' + $Out
} finally {
    # One notice for it all: a step shows only its first ten.
    if ($env:GITHUB_ACTIONS) { "::notice title=arrange::$($script:report -join '%0A')" }
    foreach ($vk in $LEFT, $UP, $RIGHT, $SPACE, $BACK, $ESC, $CAPS) { [ArrangeCheck]::Key($vk, $false) }
    if ($window -and -not $window.HasExited) { Stop-Process -Id $window.Id -Force -ErrorAction SilentlyContinue }
    if ($app) { Stop-Breve $app }
    if ((Caps-On) -ne $capsBefore) { Down $CAPS; Up $CAPS }
    Put-Back $lineupKey 'Widgets' $lineup
    Put-Back $optionsKey 'arrange' $options
    Remove-Item $fixture, $state -Force -ErrorAction SilentlyContinue
}
