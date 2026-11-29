# Checks the notch follows a display change without a restart: with topsy running, the primary
# monitor's resolution is changed for a few seconds (not saved; put back in a finally), and the
# top edge above the new centre must bring the notch down there.
# Changes the real display mode and moves the real cursor along the top of the screen.
# Use a release build. A debug build is a console app, and its console window takes focus.
# usage: check-displays.ps1 [-Exe target\release\topsy.exe]
param([string]$Exe = "$PSScriptRoot\..\target\release\topsy.exe")
$ErrorActionPreference = 'Stop'
Import-Module "$PSScriptRoot\lib\Topsy.psm1" -DisableNameChecking
if (-not ('TopsyLive.Display' -as [type])) {
    Add-Type @"
using System; using System.Runtime.InteropServices;
namespace TopsyLive {
  public static class Display {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    public struct DEVMODE {
      [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string dmDeviceName;
      public short dmSpecVersion, dmDriverVersion, dmSize, dmDriverExtra;
      public int dmFields, dmPositionX, dmPositionY, dmDisplayOrientation, dmDisplayFixedOutput;
      public short dmColor, dmDuplex, dmYResolution, dmTTOption, dmCollate;
      [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string dmFormName;
      public short dmLogPixels;
      public int dmBitsPerPel, dmPelsWidth, dmPelsHeight, dmDisplayFlags, dmDisplayFrequency;
      public int dmICMMethod, dmICMIntent, dmMediaType, dmDitherType, dmReserved1, dmReserved2;
      public int dmPanningWidth, dmPanningHeight;
    }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern bool EnumDisplaySettings(string device, int mode, ref DEVMODE dm);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern int ChangeDisplaySettingsEx(string device, ref DEVMODE dm, IntPtr hwnd, int flags, IntPtr param);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern int ChangeDisplaySettingsEx(string device, IntPtr dm, IntPtr hwnd, int flags, IntPtr param);
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X; public int Y; }
    [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(POINT p);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  }
}
"@
}
function New-DevMode { $dm = New-Object TopsyLive.Display+DEVMODE; $dm.dmSize = [Runtime.InteropServices.Marshal]::SizeOf($dm); $dm }
function Pid-At($x, $y) {
    $pt = New-Object TopsyLive.Display+POINT; $pt.X = [int]$x; $pt.Y = [int]$y
    $p = 0; [void][TopsyLive.Display]::GetWindowThreadProcessId([TopsyLive.Display]::WindowFromPoint($pt), [ref]$p); $p
}
# Move-Cursor scales by the screen size it was imported with; after the change it is another.
function Move-To($x, $y, $width, $height) {
    $nx = [int]([math]::Round($x * 65535 / ($width - 1))); $ny = [int]([math]::Round($y * 65535 / ($height - 1)))
    [TopsyLive.Input]::mouse_event(0x8001, $nx, $ny, 0, [UIntPtr]::Zero)
}
function Reveals-At($x, $width, $height, $mine) {
    Move-To $x (300 * $scale) $width $height; Start-Sleep -Milliseconds 600
    Move-To ($x - 40 * $scale) 0 $width $height; Start-Sleep -Milliseconds 30; Move-To $x 0 $width $height
    $shown = Wait-Until { (Pid-At $x (16 * $scale)) -eq $mine } 2000
    Move-To $x (300 * $scale) $width $height
    $shown
}

$device = [System.Windows.Forms.Screen]::PrimaryScreen.DeviceName
$current = New-DevMode
if (-not [TopsyLive.Display]::EnumDisplaySettings($device, -1, [ref]$current)) { throw 'could not read the display mode' }
# The widest mode narrower than now, at the same height, depth and refresh where there is one.
$modes = for ($i = 0; ; $i++) {
    $dm = New-DevMode
    if (-not [TopsyLive.Display]::EnumDisplaySettings($device, $i, [ref]$dm)) { break }
    if ($dm.dmPelsWidth -lt $current.dmPelsWidth - 200 -and $dm.dmBitsPerPel -eq $current.dmBitsPerPel) { $dm }
}
$target = $modes | Sort-Object { $_.dmPelsHeight -ne $current.dmPelsHeight }, { $_.dmDisplayFrequency -ne $current.dmDisplayFrequency }, { - $_.dmPelsWidth } | Select-Object -First 1
if (-not $target) { throw 'no narrower display mode to switch to' }
$target.dmFields = 0x80000 -bor 0x100000 -bor 0x40000 -bor 0x400000   # PELSWIDTH | PELSHEIGHT | BITSPERPEL | DISPLAYFREQUENCY
$old = @($current.dmPelsWidth, $current.dmPelsHeight)
$new = @($target.dmPelsWidth, $target.dmPelsHeight)

$appLog = Join-Path $env:TEMP 'topsy-displays.log'
$app = Start-Topsy -Exe $Exe -Env @{ TOPSY_STATE = (Join-Path $env:TEMP 'topsy-displays-state.txt'); TOPSY_LOG = '1'; TOPSY_NO_MEDIA = '1' } -Log $appLog
$failures = @()
$changed = $false
try {
    $mine = $app.Id
    if (-not (Wait-Log $appLog 'topsy: render' 15000)) { throw 'the island never rendered' }
    Start-Sleep -Milliseconds 1000
    $before = Reveals-At ($old[0] / 2) $old[0] $old[1] $mine
    "at $($old -join 'x'): reveals at the centre: $before"
    if (-not $before) { throw 'the notch did not reveal before the change; nothing to compare' }

    $result = [TopsyLive.Display]::ChangeDisplaySettingsEx($device, [ref]$target, [IntPtr]::Zero, 0, [IntPtr]::Zero)
    if ($result -ne 0) { throw "could not switch to $($new -join 'x') (code $result)" }
    $changed = $true
    Start-Sleep -Milliseconds 2500
    $heard = Wait-Log $appLog 'displays changed: hanging' 3000
    $after = Reveals-At ($new[0] / 2) $new[0] $new[1] $mine
    "at $($new -join 'x'): heard the change: $heard; reveals at the new centre: $after"
    if (-not $after) { $failures += "the notch did not follow the change to $($new -join 'x')" }

    [void][TopsyLive.Display]::ChangeDisplaySettingsEx($device, [IntPtr]::Zero, [IntPtr]::Zero, 0, [IntPtr]::Zero)
    $changed = $false
    Start-Sleep -Milliseconds 2500
    $back = Reveals-At ($old[0] / 2) $old[0] $old[1] $mine
    "back at $($old -join 'x'): reveals at the centre: $back"
    if (-not $back) { $failures += 'the notch did not follow the mode back' }
} finally {
    if ($changed) { [void][TopsyLive.Display]::ChangeDisplaySettingsEx($device, [IntPtr]::Zero, [IntPtr]::Zero, 0, [IntPtr]::Zero) }
    Stop-Topsy $app
}
if ($failures) { "FAIL: " + ($failures -join '; '); exit 1 }
"PASS"
