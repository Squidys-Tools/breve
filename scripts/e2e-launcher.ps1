# End-to-end check of how the launcher opens on a live desktop: presses Alt+Space over an app with a window menu,
# letting go of Alt sooner or later, and follows the launcher's window about every millisecond. It must only ever
# show hanging from the top centre, grow without a stall, have the focus when it is out, come at every press and be
# gone soon after Escape.
# A trace of each press goes to -Out. Uses a data folder of its own. Presses Alt, Space and Escape for about a minute:
# keep your hands off.
# usage: e2e-launcher.ps1 [-Exe target\release\breve.exe] [-Out shots\launcher] [-Presses 16]
param(
    [string]$Exe = "$PSScriptRoot\..\target\release\breve.exe",
    [string]$Out = "$PSScriptRoot\..\shots\launcher",
    [int]$Presses = 16
)
$ErrorActionPreference = 'Stop'
Import-Module "$PSScriptRoot\lib\Breve.psm1" -DisableNameChecking
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force -Path $Out | Out-Null
$Out = (Resolve-Path $Out).Path
Add-Type @"
using System; using System.Collections.Generic; using System.Diagnostics; using System.Runtime.InteropServices;
using System.Text; using System.Threading;
public static class LauncherCheck {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  [StructLayout(LayoutKind.Sequential)] struct GUITHREADINFO {
    public int size, flags; public IntPtr active, focus, capture, menuOwner, moveSize, caret; public RECT rect; }
  [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr e);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowW(string cls, string title);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] static extern int GetWindowRgnBox(IntPtr h, out RECT r);
  [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint thread, ref GUITHREADINFO info);
  [DllImport("winmm.dll")] static extern uint timeBeginPeriod(uint ms);
  public class Sample {
    public double At; public bool There, Visible, Front, Menu; public int Left, Top, Width, Height, Region;
    public bool Same(Sample o) { return There == o.There && Visible == o.Visible && Front == o.Front && Menu == o.Menu
      && Left == o.Left && Top == o.Top && Width == o.Width && Height == o.Height && Region == o.Region; }
    // Region: -1 is none, 0 is empty (nothing shows), else its height.
    public bool Shows { get { return Visible && Region != 0; } }
    public override string ToString() { return string.Format("{0,7:0.0} ms {1} at {2},{3} {4}x{5} region {6}{7}{8}", At,
      !There ? "none" : Visible ? "visible" : "hidden", Left, Top, Width, Height, Region, Front ? " front" : "", Menu ? " app-in-menu" : ""); }
  }
  public static bool There(string title) { return FindWindowW(null, title) != IntPtr.Zero; }
  static Sample Look(double at) {
    var s = new Sample { At = at };
    var h = FindWindowW(null, "Breve launcher");
    var gui = new GUITHREADINFO(); gui.size = Marshal.SizeOf(gui);
    if (GetGUIThreadInfo(0, ref gui)) s.Menu = (gui.flags & 4) != 0;
    if (h == IntPtr.Zero) return s;
    RECT r, g;
    s.There = true; s.Visible = IsWindowVisible(h); s.Front = GetForegroundWindow() == h;
    if (GetWindowRect(h, out r)) { s.Left = r.Left; s.Top = r.Top; s.Width = r.Right - r.Left; s.Height = r.Bottom - r.Top; }
    int kind = GetWindowRgnBox(h, out g);
    s.Region = kind == 0 ? -1 : kind == 1 ? 0 : g.Bottom - g.Top;
    return s;
  }
  // Presses Alt+Space, lets go of Alt `held` ms later, and follows the window for `ms`: every change.
  public static Sample[] Press(int held, int ms) {
    timeBeginPeriod(1);
    var all = new List<Sample>(); var clock = Stopwatch.StartNew();
    var keys = new Thread(() => {
      keybd_event(0x12, 0x38, 0, UIntPtr.Zero); Thread.Sleep(20); keybd_event(0x20, 0x39, 0, UIntPtr.Zero);
      var first = Math.Min(held, 40); Thread.Sleep(first); keybd_event(0x20, 0x39, 2, UIntPtr.Zero);
      Thread.Sleep(held - first); keybd_event(0x12, 0x38, 2, UIntPtr.Zero); });
    keys.Start();
    while (clock.ElapsedMilliseconds < ms) {
      var now = Look(clock.Elapsed.TotalMilliseconds);
      if (all.Count == 0 || !now.Same(all[all.Count - 1])) all.Add(now);
      Thread.Sleep(1);
    }
    keys.Join();
    return all.ToArray();
  }
  public static void Escape() { keybd_event(0x1B, 1, 0, UIntPtr.Zero); Thread.Sleep(30); keybd_event(0x1B, 1, 2, UIntPtr.Zero); }
  public static void Up() { keybd_event(0x20, 0x39, 2, UIntPtr.Zero); keybd_event(0x12, 0x38, 2, UIntPtr.Zero); }
}
"@
$title = 'Breve launcher'
function Gone { -not [LauncherCheck]::There($title) }

# The app it opens over, in a process of its own so it answers its own Alt.
$fixture = Join-Path ([IO.Path]::GetTempPath()) "breve-launcher-fixture-$PID.ps1"
@'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$form = New-Object System.Windows.Forms.Form
$form.Text = 'Launcher check'; $form.StartPosition = 'Manual'; $form.BackColor = 'SteelBlue'
$form.Location = New-Object System.Drawing.Point 20, 20
$form.Size = New-Object System.Drawing.Size 900, 640
$menu = New-Object System.Windows.Forms.MenuStrip
[void]$menu.Items.Add('&File'); [void]$menu.Items.Add('&Edit'); $form.Controls.Add($menu)
[System.Windows.Forms.Application]::Run($form)
'@ | Set-Content $fixture
$data = Join-Path ([IO.Path]::GetTempPath()) "breve-launcher-$PID"
New-Item -ItemType Directory -Force $data | Out-Null
$met = @((Get-PSDrive -PSProvider FileSystem).Root)
[IO.File]::WriteAllText("$data\file-search.json", (@{ home = $false; met = $met } | ConvertTo-Json))
$log = "$Out\breve.log"
$failures = @()
$app = $null
$under = Start-Process powershell.exe -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $fixture -PassThru
try {
    if (-not (Wait-Until { [LauncherCheck]::There('Launcher check') } 15000)) { throw 'no app to open over' }
    $app = Start-Breve $Exe @{
        BREVE_LOG = '1'; BREVE_WELCOME = '0'; BREVE_NO_MEDIA = '1'; BREVE_STATE = "$data\shelf.txt"; BREVE_LAUNCHER = $data
    } $log
    if (-not (Wait-Until { Test-Path "$data\index.json" } 20000)) { throw 'breve never read the apps' }
    Start-Sleep -Milliseconds 1500
    foreach ($n in 1..$Presses) {
        $held = (0, 3, 10, 40, 90, 160, 300, 0)[($n - 1) % 8]
        Click 400 500
        Start-Sleep -Milliseconds 300
        $trace = [LauncherCheck]::Press($held, 1500)
        $trace | ForEach-Object { "$_" } | Set-Content "$Out\press-$n-held-$held.txt"
        $shown = @($trace | Where-Object Shows)
        $wrong = @($shown | Where-Object { [math]::Abs($_.Left + $_.Width / 2 - $screen.Width / 2) -gt 2 -or $_.Top -ne 0 })
        $last = $trace[-1]
        $full = @($shown | Where-Object { $_.Height -ge 480 * $scale -and $_.Region -ge 480 * $scale } | Select-Object -First 1)
        # The longest it stood still on its way down.
        $gap = 0
        $down = @($shown | Where-Object { $_.Left -lt $screen.Width / 2 - 100 })
        for ($i = 1; $i -lt $down.Count -and $down[$i - 1].Height -lt 470 * $scale; $i++) { $gap = [math]::Max($gap, $down[$i].At - $down[$i - 1].At) }
        $problem = @(
            if ($wrong) { "off centre ($($wrong[0]))" }
            if (-not $last.Visible) { 'not there after 1.5 s' }
            elseif (-not $last.Front) { 'without the focus' }
            if ($last.Visible -and $last.Height -lt 470 * $scale) { "stuck at $($last.Height) px" }
            # The first one draws everything for the first time.
            if ($n -gt 1 -and $gap -gt 200) { "stalled $([int]$gap) ms" }
        ) -join ', '
        "press $n, Alt held $held ms: first shown $(if ($shown) { [int]$shown[0].At }) ms, full $(if ($full) { [int]$full[0].At }) ms, longest still $([int]$gap) ms; $(if ($problem) { $problem } else { 'ok' })"
        if ($problem) { $failures += $n }
        if (-not (Gone)) { [LauncherCheck]::Escape() }
        if (-not (Wait-Until { Gone } 3000)) { "press ${n}: Escape left it open"; $failures += $n; Click 20 740; Start-Sleep 1 }
        if ($app.HasExited) { throw "breve exited ($($app.ExitCode))" }
    }
    if ($failures) { throw "$(@($failures | Select-Object -Unique).Count) of $Presses presses went wrong" }
    'ok: the launcher drops from the top centre at every press'
} finally {
    [LauncherCheck]::Up()
    if ($app) { Stop-Breve $app }
    if (-not $under.HasExited) { Stop-Process -Id $under.Id -Force }
    Remove-Item $fixture -ErrorAction SilentlyContinue
    Remove-Item $data -Recurse -Force -ErrorAction SilentlyContinue
}
