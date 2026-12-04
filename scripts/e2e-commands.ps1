# End-to-end check of `topsy --do` on a live desktop, driving the island by command only, never the cursor:
#   open -> open kits / home / ledge turns the pages -> fold -> clear-ledge empties a seeded ledge ->
#   stash with an empty stash puts up nothing ->
#   set black on / off saves the look and reaches the island -> an unknown command exits 2 and changes nothing ->
#   quit exits the app -> with no topsy running, a command exits 1. The foreground window never changes.
# Shows the island for ~15s and moves nothing. Briefly edits HKCU\Software\topsy\Look (the black notch); restored.
# usage: e2e-commands.ps1 [-Exe target\release\topsy.exe]
param([string]$Exe = "$PSScriptRoot\..\target\release\topsy.exe")
$ErrorActionPreference = 'Stop'
Import-Module "$PSScriptRoot\lib\Topsy.psm1" -DisableNameChecking
$Exe = (Resolve-Path $Exe).Path
Add-Type @"
using System; using System.Runtime.InteropServices; using System.Text;
public static class Commands {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  // The island: the process's visible window that is not the tray icon's.
  public static int IslandHeight(uint pid) {
    int height = -1;
    EnumWindows((h, l) => {
      uint p; GetWindowThreadProcessId(h, out p); if (p != pid || !IsWindowVisible(h)) return true;
      var s = new StringBuilder(256); GetClassName(h, s, 256); if (s.ToString() == "topsy-tray") return true;
      RECT r; GetWindowRect(h, out r); height = r.Bottom - r.Top; return false; }, IntPtr.Zero);
    return height;
  }
}
"@

$work = Join-Path ([IO.Path]::GetTempPath()) "topsy-commands-$PID"
New-Item -ItemType Directory -Force $work | Out-Null
$files = foreach ($name in 'command-a.txt', 'command-b.txt') {
    $path = Join-Path $work $name; Set-Content -Path $path -Value $name; $path
}
$appLog = Join-Path $work 'app.log'

$LookKey = 'HKCU:\Software\topsy'
function Look-Value { (Get-ItemProperty -Path $LookKey -Name Look -ErrorAction SilentlyContinue).Look }
$savedLook = Look-Value

# The exit code of `topsy --do <words>`; a release build is a GUI app, so it is waited for.
function Send-Command([string[]]$words) {
    (Start-Process -FilePath $Exe -ArgumentList (@('--do') + $words) -Wait -PassThru -NoNewWindow).ExitCode
}
function Expect-Command([string[]]$words, [int]$code) {
    $got = Send-Command $words
    if ($got -ne $code) { throw "topsy --do $($words -join ' ') exited $got, not $code" }
}
function Wait-Height([scriptblock]$cond, [string]$what) {
    if (-not (Wait-Until { & $cond ([Commands]::IslandHeight([uint32]$app.Id)) } 3000)) {
        throw "the island did not $what (height $([Commands]::IslandHeight([uint32]$app.Id)))"
    }
}

$topsyEnv = @{
    TOPSY_LOG = '1'
    TOPSY_SEED = $files -join ';'
    TOPSY_STATE = Join-Path $work 'ledge.state'
    TOPSY_NO_MEDIA = '1'
    TOPSY_NO_KITS = '1'
    TOPSY_WELCOME = '0'
}
$app = Start-Topsy -Exe $Exe -Env $topsyEnv -Log $appLog
$failed = $null
try {
    if (-not (Wait-Log $appLog 'seeded 2' 8000)) { throw 'the ledge was never seeded' }
    Start-Sleep -Milliseconds 800
    $foreground = [Commands]::GetForegroundWindow()
    $rest = [Commands]::IslandHeight([uint32]$app.Id)

    Expect-Command @('open') 0
    if (-not (Wait-Log $appLog 'inbox Command\(Open\(None\)\)' 3000)) { throw 'open never reached the island' }
    Wait-Height { param($h) $h -gt $rest + 40 } 'open'
    foreach ($page in 'kits', 'home', 'ledge') {
        Expect-Command @('open', $page) 0
        $name = (Get-Culture).TextInfo.ToTitleCase($page)
        if (-not (Wait-Log $appLog "page $name" 3000)) { throw "open $page did not turn to the page" }
    }

    Expect-Command @('fold') 0
    Wait-Height { param($h) $h -le $rest } 'fold'
    Expect-Command @('fold') 0
    Start-Sleep -Milliseconds 400
    if ([Commands]::IslandHeight([uint32]$app.Id) -gt $rest) { throw 'fold on a folded island opened it' }

    Expect-Command @('clear-ledge') 0
    if (-not (Wait-Log $appLog 'ledge now 0' 3000)) { throw 'clear-ledge did not empty the ledge' }

    Expect-Command @('stash') 0
    if (-not (Wait-Log $appLog 'inbox Command\(Tray\(ShowStash\)\)' 3000)) { throw 'stash never reached the island' }
    Start-Sleep -Milliseconds 300
    if ((Log-Count $appLog 'stash at ') -ne 0) { throw 'stash put up an empty stash' }

    Expect-Command @('set', 'black', 'on') 0
    if (-not (Wait-Until { (Look-Value) -eq 'black' } 3000)) { throw 'set black on did not save the look' }
    if (-not (Wait-Log $appLog 'tray Setting\(Black, true\)' 3000)) { throw 'set black on did not reach the island' }
    Expect-Command @('set', 'black', 'off') 0
    if (-not (Wait-Log $appLog 'tray Setting\(Black, false\)' 3000)) { throw 'set black off did not reach the island' }

    $before = Log-Count $appLog 'inbox '
    Expect-Command @('set', 'black', 'maybe') 2
    Expect-Command @('nonsense') 2
    Start-Sleep -Milliseconds 300
    if ((Log-Count $appLog 'inbox ') -ne $before) { throw 'an unknown command reached the island' }

    if ([Commands]::GetForegroundWindow() -ne $foreground) { throw 'a command changed the foreground window' }

    Expect-Command @('quit') 0
    if (-not $app.WaitForExit(5000)) { throw 'quit did not exit the app' }
    Expect-Command @('open') 1
    Write-Host 'e2e-commands: PASS'
} catch {
    $failed = $_
} finally {
    Stop-Topsy $app
    if ($null -eq $savedLook) {
        Remove-ItemProperty -Path $LookKey -Name Look -ErrorAction SilentlyContinue
    } else {
        Set-ItemProperty -Path $LookKey -Name Look -Value $savedLook
    }
    Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
}
if ($failed) {
    Write-Host "e2e-commands: FAIL: $failed"
    if (Test-Path $appLog) { Get-Content $appLog -Tail 30 }
    exit 1
}
