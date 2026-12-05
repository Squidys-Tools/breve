# How many times does the island re-render while idle? (needs a build with the `render` log line)
# usage: count-renders.ps1 [-Seconds 10]
param(
    [int]$Seconds = 10,
    [string]$Exe = "$PSScriptRoot\..\target\release\breve.exe"
)
Import-Module "$PSScriptRoot\lib\Breve.psm1" -DisableNameChecking
$err = Join-Path $env:TEMP 'breve-render.log'
Remove-Item $err -ErrorAction SilentlyContinue
$app = Start-Breve -Exe $Exe -Env @{ BREVE_LOG = '1'; BREVE_STATE = (Join-Path $env:TEMP 'breve-count-state.txt') } -Log $err
Start-Sleep -Seconds 6                      # startup + first frames
$startLines = @(Get-Content $err -ErrorAction SilentlyContinue | Where-Object { $_ -match 'render' }).Count
Start-Sleep -Seconds $Seconds
$endLines = @(Get-Content $err -ErrorAction SilentlyContinue | Where-Object { $_ -match 'render' }).Count
Stop-Breve $app
"renders: $startLines during startup, $($endLines - $startLines) over the next ${Seconds}s of idle"
