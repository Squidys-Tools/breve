# End-to-end check of snippets on a live desktop: types keywords into a text box of its own and
# reads what it holds. A short snippet, one right behind a letter (left alone), one with Shift
# still down, one with keys typed straight after it, lines with {cursor}, a long one, one that asks
# a question in the launcher, and one chosen there. The clipboard must hold what it held before.
# With -Apps it goes on to other programs: a rich text box, Edge (a text area, and a chat-like box where
# Enter sends), a console, Windows Terminal where there is one and Notepad; the import and export dialogs
# with a file as Raycast writes it; and the same snippets over and over in Edge, each time with
# something else on the clipboard.
# Uses a library of its own (BREVE_SNIPPETS). Types and clicks for ~40s, with -Apps ~4 min: keep your hands
# off.
# Needs *Expand snippets* on, set to expand at once, as a fresh user (or a CI runner) has it, and a
# US keyboard layout.
# usage: e2e-snippets.ps1 [-Exe target\release\breve.exe] [-Out shots\snippets] [-Apps]
param(
    [string]$Exe = "$PSScriptRoot\..\target\release\breve.exe",
    [string]$Out = "$PSScriptRoot\..\shots\snippets",
    [switch]$Apps,
    [int]$Rounds = 40
)
$ErrorActionPreference = 'Stop'
Import-Module "$PSScriptRoot\lib\Breve.psm1" -DisableNameChecking
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force -Path $Out | Out-Null
$Out = (Resolve-Path $Out).Path
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices; using System.Text;
public static class SnippetsCheck {
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr e);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern short VkKeyScanW(char c);
  [DllImport("user32.dll")] public static extern uint MapVirtualKeyW(uint code, uint kind);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc cb, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr parent, EnumProc cb, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, StringBuilder s);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  public static string Title(IntPtr h) { var s = new StringBuilder(16384); GetWindowText(h, s, s.Capacity); return s.ToString(); }
  public static string Class(IntPtr h) { var s = new StringBuilder(256); GetClassName(h, s, s.Capacity); return s.ToString(); }
  // The visible top-level window whose title has, or whose class is, what is asked.
  public static IntPtr Find(string title, string cls) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => {
      if (!IsWindowVisible(h) || (!String.IsNullOrEmpty(title) && !Title(h).Contains(title)) || (!String.IsNullOrEmpty(cls) && Class(h) != cls)) return true;
      found = h; return false; }, IntPtr.Zero);
    return found;
  }
  // What the first edit control in a window of another program holds.
  public static string EditText(IntPtr parent) {
    string text = null;
    EnumChildWindows(parent, (h, l) => {
      var c = Class(h);
      if (c != "Edit" && !c.StartsWith("RichEdit")) return true;
      var s = new StringBuilder(16384); SendMessage(h, 0x000D, (IntPtr)s.Capacity, s); // WM_GETTEXT
      text = s.ToString(); return false; }, IntPtr.Zero);
    return text;
  }
}
"@
$SHIFT = 0x10; $ENTER = 0x0D; $LEFT = 0x25; $CTRL = 0x11; $UP = 0x2

# Lets the text box take its input while time passes.
function Pump($ms) {
    $sw = [Diagnostics.Stopwatch]::StartNew()
    while ($sw.ElapsedMilliseconds -lt $ms) { [System.Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 5 }
}
function Key($vk, $flags) {
    [SnippetsCheck]::keybd_event($vk, [byte][SnippetsCheck]::MapVirtualKeyW($vk, 0), $flags, [UIntPtr]::Zero)
}
function Type-Text([string]$text, [int]$gap = 25, [switch]$HoldShift) {
    foreach ($char in $text.ToCharArray()) {
        $code = [SnippetsCheck]::VkKeyScanW($char)
        $vk = $code -band 0xff; $shifted = ($code -band 0x100) -ne 0
        if ($shifted) { Key $SHIFT 0 }
        Key $vk 0; Key $vk $UP
        if ($shifted -and -not $HoldShift) { Key $SHIFT $UP }
        if ($gap) { Pump $gap }
    }
}
function Shot($name) {
    $bitmap = New-Object System.Drawing.Bitmap $screen.Width, $screen.Height
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    $graphics.CopyFromScreen($screen.Location, [System.Drawing.Point]::Empty, $screen.Size)
    $bitmap.Save("$Out\$name.png", [System.Drawing.Imaging.ImageFormat]::Png)
    $graphics.Dispose(); $bitmap.Dispose()
}
function Tap($vk) { Key $vk 0; Key $vk $UP }
function Report($name, $ok, $detail) {
    $line = "$name`: $(if ($ok) { "ok$detail" } else { "FAILED$detail" })"
    $line
    if ($env:GITHUB_ACTIONS) { "::$(if ($ok) { 'notice' } else { 'error' }) title=snippets::$line" }
    if (-not $ok) {
        Shot ($name -replace '\W+', '-'); $script:failures += $name
        $front = [SnippetsCheck]::GetForegroundWindow()
        "  in front: $([SnippetsCheck]::Class($front)) '$([SnippetsCheck]::Title($front))'"
        Get-Content $log | Where-Object { $_ -notmatch 'render' } | Select-Object -Last 6 | ForEach-Object { "  $_" }
    }
}
# As Expect, for what $read returns from another program, and leaves clearing to the caller.
function Expect-From($name, [scriptblock]$read, [string]$want, [switch]$Quiet) {
    $sw = [Diagnostics.Stopwatch]::StartNew()
    do { $got = & $read; if ($got -ceq $want) { break }; Pump 40 } while ($sw.ElapsedMilliseconds -lt 5000)
    Pump 300
    $got = & $read
    $ok = $got -ceq $want
    if ($ok -and $Quiet) { return }
    Report $name $ok $(if (-not $ok) { ", got $(ConvertTo-Json "$got"), wanted $(ConvertTo-Json $want)" })
}
# Puts a window in front with a real click in it, $at of the way down.
function Focus($window, [double]$at = 0.5) {
    $rect = New-Object SnippetsCheck+RECT
    [void][SnippetsCheck]::GetWindowRect($window, [ref]$rect)
    Click ([int](($rect.Left + $rect.Right) / 2)) ([int]($rect.Top + ($rect.Bottom - $rect.Top) * $at)); Pump 400
}
function Await-Window($title, $class, $ms = 20000) {
    $sw = [Diagnostics.Stopwatch]::StartNew()
    while ($sw.ElapsedMilliseconds -lt $ms) {
        $window = [SnippetsCheck]::Find($title, $class)
        if ($window -ne [IntPtr]::Zero) { return $window }
        Pump 100
    }
    [IntPtr]::Zero
}
$failures = @()
# Waits for the box to hold $want, then a little longer: a late second change would be a bug too.
function Expect($name, [string]$want) {
    $sw = [Diagnostics.Stopwatch]::StartNew()
    while ($sw.ElapsedMilliseconds -lt 3000 -and $box.Text -cne $want) { Pump 25 }
    $took = $sw.ElapsedMilliseconds
    Pump 700
    $got = $box.Text
    $ok = $got -ceq $want
    $line = "$name`: $(if ($ok) { "ok, $took ms" } else { "got $(ConvertTo-Json $got), wanted $(ConvertTo-Json $want)" })"
    $line
    if ($env:GITHUB_ACTIONS) { "::$(if ($ok) { 'notice' } else { 'error' }) title=snippets::$line" }
    if (-not $ok) { Shot ($name -replace '\W+', '-'); $script:failures += $name }
    # Left, as a cleared box is nothing typed: breve would still have the last word in mind.
    $box.Clear(); Key $LEFT 0; Key $LEFT $UP; Pump 150
}

$long = ('All work and no play makes a long snippet. ' * 12).Trim()
$short = "caf$([char]0xe9) $([char]::ConvertFromUtf32(0x1F44B)) ok"
$state = Join-Path ([IO.Path]::GetTempPath()) "breve-snippets-state-$PID"
$library = Join-Path ([IO.Path]::GetTempPath()) "breve-snippets-$PID.json"
$snippets = ConvertTo-Json @(
    @{ name = 'Check short'; text = $short; keyword = ';qzs' },
    @{ name = 'Check shifted'; text = 'loud'; keyword = ';qz!' },
    @{ name = 'Check lines'; text = "Top`nMid [{cursor}]`nEnd"; keyword = ';qzl' },
    @{ name = 'Check long'; text = $long; keyword = ';qzb' },
    @{ name = 'Check question'; text = 'Dear {argument name="Who"}, {cursor}!'; keyword = ';qza' }
)
[IO.File]::WriteAllText($library, $snippets)

$log = "$Out\breve.log"
$app = Start-Breve $Exe @{
    BREVE_LOG = '1'; BREVE_STATE = $state; BREVE_WELCOME = '0'; BREVE_NO_MEDIA = '1'; BREVE_SNIPPETS = $library
} $log
$form = $null
try {
    if (-not (Wait-Log $log 'snippets watching 5 keywords' 15000)) {
        throw 'breve watches no keywords: is Expand snippets off?'
    }
    $form = New-Object System.Windows.Forms.Form
    $form.Text = 'Snippets check'; $form.TopMost = $true; $form.StartPosition = 'Manual'
    $form.Location = New-Object System.Drawing.Point 80, 420
    $form.Size = New-Object System.Drawing.Size 700, 300
    $box = New-Object System.Windows.Forms.TextBox
    $box.Multiline = $true; $box.Dock = 'Fill'; $box.MaxLength = 0
    $form.Controls.Add($box); $form.Show(); Pump 500
    Click ($form.Left + 300) ($form.Top + 150); Pump 500
    if ([SnippetsCheck]::GetForegroundWindow() -ne $form.Handle) { throw 'the text box did not get the focus' }
    [System.Windows.Forms.Clipboard]::SetText('kept')

    # The first keys since the click that gave the box the focus.
    Type-Text ';qzs'; Expect 'just clicked' $short
    Type-Text 'a ;qzs'; Expect 'short' "a $short"
    Type-Text 'word;qzs'; Expect 'inside a word' 'word;qzs'
    Type-Text ';qz!' -HoldShift; Pump 300; Key $SHIFT $UP; Expect 'Shift held' 'loud'
    Type-Text ';qzs then more' 40; Expect 'typing on' "$short then more"
    Type-Text ';qzl'; Pump 900; Type-Text 'in'; Expect 'lines and cursor' "Top`r`nMid [in]`r`nEnd"
    Type-Text ';qzb'; Expect 'long' $long
    $kept = [System.Windows.Forms.Clipboard]::GetText()
    if ($kept -cne 'kept') { $failures += 'clipboard'; "clipboard: holds $kept" } else { 'clipboard: ok' }

    Type-Text ';qza'; Pump 2500; Shot 'question'
    Type-Text 'Ana'; Key $ENTER 0; Key $ENTER $UP; Pump 1200; Type-Text 'hi'
    Expect 'question' 'Dear Ana, hi!'

    $here = [SnippetsCheck]::GetForegroundWindow()
    Start-Process $Exe -ArgumentList '--do', 'snippets' -Wait
    Pump 2500; Shot 'launcher'
    Type-Text 'check short'; Pump 300; Key $ENTER 0; Key $ENTER $UP
    Expect 'from the launcher' $short
    if ([SnippetsCheck]::GetForegroundWindow() -ne $here) { $failures += 'focus not handed back' }

    if ($Apps) { . "$PSScriptRoot\lib\snippets-apps.ps1" }

    if ($app.HasExited) { throw "breve exited ($($app.ExitCode))" }
    if ($failures) { throw "failed: $($failures -join ', ')" }
    'ok: every snippet went in'
} finally {
    Key $SHIFT $UP
    if ($form) { $form.Dispose() }
    Stop-Breve $app
    Remove-Item $library, $state -Force -ErrorAction SilentlyContinue
}
