# What breve costs in use, on a release build: the time and CPU to start, what wakes it at idle, by thread, and the
# CPU, time and private memory of opening the notch and the launcher and of each letter typed there. It has a launcher
# folder of its own that searches one small folder, so your places and history are left alone. Opens the launcher and
# types into it for ~50s a round: keep your hands off.
# usage: measure-use.ps1 [-Exe target\release\breve.exe] [-Rounds 3] [-IdleSec 15]
param(
    [string]$Exe = "$PSScriptRoot\..\target\release\breve.exe",
    [int]$Rounds = 3,
    [int]$IdleSec = 15
)
$ErrorActionPreference = 'Stop'
Import-Module "$PSScriptRoot\lib\Breve.psm1" -DisableNameChecking
$Exe = (Resolve-Path $Exe).Path
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class UseCheck {
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr e);
  [DllImport("kernel32.dll")] static extern IntPtr OpenThread(uint access, bool inherit, uint id);
  [DllImport("kernel32.dll")] static extern int GetThreadDescription(IntPtr thread, out IntPtr name);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);
  [DllImport("kernel32.dll")] static extern IntPtr LocalFree(IntPtr memory);
  public static string Name(uint id) {
    IntPtr thread = OpenThread(0x800, false, id), name;
    if (thread == IntPtr.Zero) return "gone";
    GetThreadDescription(thread, out name);
    string text = Marshal.PtrToStringUni(name);
    LocalFree(name); CloseHandle(thread);
    return String.IsNullOrEmpty(text) ? "unnamed" : text;
  }
}
"@

function Press([byte]$key) {
    [UseCheck]::keybd_event($key, 0, 0, [UIntPtr]::Zero)
    [UseCheck]::keybd_event($key, 0, 2, [UIntPtr]::Zero)
}
function Invoke-Breve([string]$words) { Start-Process $Exe "--do $words" -Wait }
function Cpu { $app.Refresh(); $app.TotalProcessorTime.TotalMilliseconds }
function Private-MB { $app.Refresh(); [math]::Round($app.PrivateMemorySize64 / 1MB, 1) }
# Context switches of each of breve's threads so far.
function Switches {
    $threads = @{}
    Get-CimInstance Win32_PerfRawData_PerfProc_Thread -Filter "IDProcess = $($app.Id)" |
        ForEach-Object { $threads[[uint32]$_.IDThread] = [long]$_.ContextSwitchesPersec }
    $threads
}

$folder = Join-Path $env:TEMP 'breve-use'
Remove-Item $folder -Recurse -Force -ErrorAction SilentlyContinue
$launcher = New-Item -ItemType Directory -Force "$folder\launcher"
$files = New-Item -ItemType Directory -Force "$folder\files"
1..50 | ForEach-Object { New-Item "$files\report $_.txt" | Out-Null }
# Drives already met stay off, or the whole computer would be read.
$met = @((Get-PSDrive -PSProvider FileSystem).Root)
$places = @{ home = $false; added = @("$files"); met = $met; left_out = @(); hidden = $false } | ConvertTo-Json
[IO.File]::WriteAllText("$launcher\file-search.json", $places)

$results = for ($round = 1; $round -le $Rounds; $round++) {
    $log = "$folder\log$round.txt"
    $started = [Diagnostics.Stopwatch]::StartNew()
    $app = Start-Breve -Exe $Exe -Log $log -Env @{
        BREVE_LOG = '1'; BREVE_WELCOME = '0'; BREVE_STATE = "$folder\state.txt"; BREVE_LAUNCHER = "$launcher"
    }
    try {
        if (-not (Wait-Log $log 'render' 20000)) { throw 'breve drew nothing' }
        $result = [ordered]@{ 'start ms' = $started.ElapsedMilliseconds }
        Start-Sleep -Seconds 8
        $result['start cpu ms'] = Cpu
        $result['idle MB'] = Private-MB
        $result['threads'] = $app.Threads.Count
        $before = Switches; $cpu = Cpu
        Start-Sleep -Seconds $IdleSec
        $result['idle cpu ms/s'] = [math]::Round(((Cpu) - $cpu) / $IdleSec, 2)
        $after = Switches
        $result['idle wakes/s'] = [math]::Round((($after.Keys | ForEach-Object { $after[$_] - $before[$_] }) |
            Measure-Object -Sum).Sum / $IdleSec, 1)
        $wakers = $after.Keys | Where-Object { $after[$_] - $before[$_] -gt 0 } |
            Sort-Object { $before[$_] - $after[$_] } |
            ForEach-Object { "$([UseCheck]::Name($_)) $($after[$_] - $before[$_])" }
        $cpu = Cpu
        Invoke-Breve 'open'; Start-Sleep -Seconds 2
        $result['notch cpu ms'] = (Cpu) - $cpu
        Invoke-Breve 'fold'; Start-Sleep -Seconds 2
        $result['folded MB'] = Private-MB
        $cpu = Cpu
        for ($turn = 1; $turn -le 4; $turn++) {
            Invoke-Breve 'launcher'; Start-Sleep -Milliseconds 1500
            if ($turn -eq 1) { $result['launcher MB'] = Private-MB; $result['launcher cpu ms'] = (Cpu) - $cpu }
            if ($turn -eq 4) { $cpu = Cpu }
            if ($turn -eq 4) {
                foreach ($letter in 'REPORT'.ToCharArray()) { Press ([byte]$letter); Start-Sleep -Milliseconds 250 }
                $result['letter cpu ms'] = [math]::Round(((Cpu) - $cpu) / 6, 1)
            }
            Press 0x1B; Start-Sleep -Seconds 1
        }
        $result['after MB'] = Private-MB
        $shown = @(Select-String $log -Pattern 'launcher first render ([\d.]+)(\S+)' | ForEach-Object {
            [double]$_.Matches[0].Groups[1].Value * $(if ($_.Matches[0].Groups[2].Value -eq 'ms') { 1 } else { 0.001 })
        })
        if ($shown.Count -ne 4) { throw "the launcher drew $($shown.Count) of 4 times it was opened" }
        $result['launcher first ms'] = [math]::Round($shown[0], 1)
        $result['launcher later ms'] = [math]::Round(($shown[1..3] | Measure-Object -Average).Average, 1)
        Write-Host "round ${round}: woke at idle: $($wakers -join ', ')"
        [pscustomobject]$result
    } finally { Stop-Breve $app }
}
foreach ($name in $results[0].PSObject.Properties.Name) {
    $values = @($results | ForEach-Object { $_.$name } | Sort-Object)
    '{0,-20} {1,8}   ({2})' -f $name, $values[[int][math]::Floor($values.Count / 2)], ($values -join ', ')
}
Remove-Item $folder -Recurse -Force -ErrorAction SilentlyContinue
