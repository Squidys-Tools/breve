$roots = @(Get-Volume | Where-Object { $_.DriveLetter -and $_.FileSystem -eq 'NTFS' -and $_.DriveType -eq 'Fixed' } | ForEach-Object { "$($_.DriveLetter):\" })
"drives: $roots, $env:NUMBER_OF_PROCESSORS cores, $env:THREADS threads"
foreach ($round in 'cold', 'warm') {
    Remove-Item -Recurse -Force "$env:TEMP\breve-files-bench" -ErrorAction SilentlyContinue
    $bench = Start-Process target\release\examples\bench.exe -ArgumentList ($roots + '--' + 'report') -PassThru -NoNewWindow -RedirectStandardOutput out.txt
    $null = $bench.Handle
    $peak = 0
    while (-not $bench.HasExited) { $bench.Refresh(); try { $peak = [Math]::Max($peak, $bench.PeakPagedMemorySize64) } catch { }; Start-Sleep -Milliseconds 100 }
    Get-Content out.txt | Select-Object -First 5 | ForEach-Object { "$round $_" }
    "$round cpu $($bench.TotalProcessorTime.TotalSeconds) s, private peak $([Math]::Round($peak / 1MB)) MB"
}
