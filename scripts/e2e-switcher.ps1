# End-to-end check of the window switcher on a live desktop, with windows of its own:
#   three plain windows, one minimized after the switcher has seen it, one at opacity 0 and one off
#   every screen -> Alt+Tab opens the switcher (a window titled "Breve switcher") and Escape closes
#   it -> after the minimize, Alt+Tab again. Screenshots of both, and breve's log, go to -Out.
# Read the second screenshot: the minimized window shows its kept picture, and neither the
#   transparent nor the off-screen window is offered.
# Needs the Window switcher kit on: a new lineup has it (a fresh user, a CI runner). Presses Alt,
# Tab and Escape for ~15s; takes no other input and touches no saved setting.
# usage: e2e-switcher.ps1 [-Exe target\release\breve.exe] [-Out shots\switcher]
param(
    [string]$Exe = "$PSScriptRoot\..\target\release\breve.exe",
    [string]$Out = "$PSScriptRoot\..\shots\switcher"
)
$ErrorActionPreference = 'Stop'
Import-Module "$PSScriptRoot\lib\Breve.psm1" -DisableNameChecking
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force -Path $Out | Out-Null
$Out = (Resolve-Path $Out).Path
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices; using System.Text;
public static class SwitcherCheck {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  // Every visible, titled top-level window, for the report.
  public static string Titles() {
    var all = new StringBuilder();
    EnumWindows((h, l) => {
      var s = new StringBuilder(256); GetWindowText(h, s, 256);
      if (IsWindowVisible(h) && s.Length > 0) all.Append(s.ToString()).Append(" | ");
      return true; }, IntPtr.Zero);
    return all.ToString();
  }
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr e);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  public static IntPtr Titled(string title) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => {
      var s = new StringBuilder(256); GetWindowText(h, s, 256);
      if (s.ToString() != title || !IsWindowVisible(h)) return true;
      found = h; return false; }, IntPtr.Zero);
    return found;
  }
}
"@
$ALT = 0x12; $TAB = 0x09; $ESC = 0x1B; $UP = 0x2
function Key($vk, $flags) { [SwitcherCheck]::keybd_event($vk, 0, $flags, [UIntPtr]::Zero); Start-Sleep -Milliseconds 60 }
function Shot($name) {
    $bitmap = New-Object System.Drawing.Bitmap $screen.Width, $screen.Height
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    $graphics.CopyFromScreen($screen.Location, [System.Drawing.Point]::Empty, $screen.Size)
    $bitmap.Save("$Out\$name.png", [System.Drawing.Imaging.ImageFormat]::Png)
    $graphics.Dispose(); $bitmap.Dispose()
}
# How much of each probe's colour the panel shows: the minimized probe is blue, the off-screen one
# gold and the transparent one orange, so blue there is the kept picture and gold or orange a
# window that shouldn't be offered.
function Report($name, $panel) {
    $bitmap = New-Object System.Drawing.Bitmap "$Out\$name.png"
    $counts = @{ blue = 0; gold = 0; orange = 0; red = 0; green = 0 }
    for ($y = [math]::Max($panel.Top, 0); $y -lt [math]::Min($panel.Bottom, $bitmap.Height); $y += 2) {
        for ($x = [math]::Max($panel.Left, 0); $x -lt [math]::Min($panel.Right, $bitmap.Width); $x += 2) {
            $c = $bitmap.GetPixel($x, $y)
            if ($c.B -gt 180 -and $c.R -lt 100 -and $c.G -gt 80 -and $c.G -lt 140) { $counts.blue++ }
            elseif ($c.R -gt 230 -and $c.G -gt 190 -and $c.B -lt 60) { $counts.gold++ }
            elseif ($c.R -gt 230 -and $c.G -gt 120 -and $c.G -lt 160 -and $c.B -lt 40) { $counts.orange++ }
            elseif ($c.R -gt 160 -and $c.G -lt 60 -and $c.B -lt 60) { $counts.red++ }
            elseif ($c.G -gt 120 -and $c.R -lt 80 -and $c.B -gt 70 -and $c.B -lt 120) { $counts.green++ }
        }
    }
    # Which card slots hold a card: a title's white text in the row under each thumbnail. The
    # layout is model::switcher::Sizes at 100%, scaled down as the panel was to fit.
    $fit = ($panel.Right - $panel.Left) / (36 + 4 * 240 + 3 * 10)
    $slots = @()
    foreach ($row in 0..2) {
        foreach ($column in 0..3) {
            $left = $panel.Left + [int]((18 + $column * 250 + 8) * $fit)
            $top = $panel.Top + [int]((18 + $row * 192 + 8 + 140) * $fit)
            $white = 0
            for ($y = $top; $y -lt $top + [int](34 * $fit) -and $y -lt $bitmap.Height; $y++) {
                for ($x = $left; $x -lt $left + [int](224 * $fit) -and $x -lt $bitmap.Width; $x++) {
                    $c = $bitmap.GetPixel($x, $y)
                    if ($c.R -gt 200 -and $c.G -gt 200 -and $c.B -gt 200) { $white++ }
                }
            }
            $slots += [int]($white -gt 20)
        }
    }
    $bitmap.Dispose()
    $line = "cards by slot $($slots -join ''); $name`: panel $($panel.Left),$($panel.Top) to $($panel.Right),$($panel.Bottom) of $($screen.Width)x$($screen.Height); " +
        "pixels blue $($counts.blue), red $($counts.red), green $($counts.green), gold $($counts.gold), orange $($counts.orange)"
    $line
    if ($env:GITHUB_ACTIONS) { "::notice title=$name::$line" }
}

# Holds Alt, presses Tab, shoots the panel, then Escape and lets go: nothing is switched to.
function Switcher($name) {
    Key $ALT 0; Key $TAB 0; Key $TAB $UP
    $opened = Wait-Until { [SwitcherCheck]::Titled('Breve switcher') -ne [IntPtr]::Zero } 3000
    Start-Sleep -Milliseconds 800
    Shot $name
    $panel = New-Object SwitcherCheck+RECT
    [void][SwitcherCheck]::GetWindowRect([SwitcherCheck]::Titled('Breve switcher'), [ref]$panel)
    Report $name $panel
    Key $ESC 0; Key $ESC $UP; Key $ALT $UP
    $closed = Wait-Until { [SwitcherCheck]::Titled('Breve switcher') -eq [IntPtr]::Zero } 3000
    if (-not $opened) { throw "$name`: Alt+Tab opened no switcher" }
    if (-not $closed) { throw "$name`: Escape left the switcher up" }
}

# The windows to offer, in a process of their own so they keep painting while this one waits.
$fixture = Join-Path ([IO.Path]::GetTempPath()) "breve-switcher-fixture-$PID.ps1"
@'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
function Probe($title, $color, $x, $y) {
    $form = New-Object System.Windows.Forms.Form
    $form.Text = $title; $form.BackColor = $color
    $form.StartPosition = 'Manual'; $form.Location = New-Object System.Drawing.Point $x, $y
    $form.Size = New-Object System.Drawing.Size 520, 340
    $label = New-Object System.Windows.Forms.Label
    $label.Text = $title; $label.Dock = 'Fill'; $label.TextAlign = 'MiddleCenter'
    $label.Font = New-Object System.Drawing.Font 'Segoe UI', 28, ([System.Drawing.FontStyle]::Bold)
    $label.ForeColor = [System.Drawing.Color]::White
    $form.Controls.Add($label); $form.Show(); $form
}
$keep = @(
    (Probe 'Probe red' ([System.Drawing.Color]::Firebrick) 40 40),
    (Probe 'Probe green' ([System.Drawing.Color]::SeaGreen) 300 160),
    (Probe 'Probe minimized' ([System.Drawing.Color]::RoyalBlue) 560 280)
)
$hidden = Probe 'Probe transparent' ([System.Drawing.Color]::DarkOrange) 200 200
$hidden.Opacity = 0
$away = Probe 'Probe off screen' ([System.Drawing.Color]::Gold) -20000 -20000
[System.Windows.Forms.Application]::Run()
'@ | Set-Content -Path $fixture -Encoding UTF8

$log = "$Out\breve.log"
$state = Join-Path ([IO.Path]::GetTempPath()) "breve-switcher-state-$PID"
$app = Start-Breve $Exe @{ BREVE_LOG = '1'; BREVE_STATE = $state; BREVE_WELCOME = '0' } $log
$windows = $null
try {
    Start-Sleep -Seconds 4
    if ($app.HasExited) { throw "breve exited at start ($($app.ExitCode))" }
    $windows = Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $fixture -PassThru
    if (-not (Wait-Until { [SwitcherCheck]::Titled('Probe minimized') -ne [IntPtr]::Zero } 15000)) {
        throw 'the probe windows never showed'
    }
    Start-Sleep -Seconds 2
    Shot '0-desktop'
    $titles = 'windows: ' + [SwitcherCheck]::Titles()
    $titles
    if ($env:GITHUB_ACTIONS) { "::notice title=windows::$titles" }
    # The first opening reads every window it lists that has no picture yet.
    Switcher '1-switcher'
    Start-Sleep -Seconds 2
    [void][SwitcherCheck]::ShowWindow([SwitcherCheck]::Titled('Probe minimized'), 6)   # SW_MINIMIZE
    Start-Sleep -Seconds 2
    Switcher '2-switcher-minimized'
    if ($app.HasExited) { throw "breve exited ($($app.ExitCode))" }
    'ok: the switcher opened and closed twice; read the screenshots in ' + $Out
} finally {
    if ($windows -and -not $windows.HasExited) { Stop-Process -Id $windows.Id -Force -ErrorAction SilentlyContinue }
    Stop-Breve $app
    Remove-Item $fixture, $state -Force -ErrorAction SilentlyContinue
}
