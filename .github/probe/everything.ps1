$ErrorActionPreference = 'Stop'
$dir = "$env:RUNNER_TEMP\everything"; New-Item -ItemType Directory -Force $dir | Out-Null
Invoke-WebRequest https://www.voidtools.com/Everything-SDK.zip -OutFile "$dir\sdk.zip"
Expand-Archive "$dir\sdk.zip" "$dir\sdk"
$dll = (Get-ChildItem "$dir\sdk" -Recurse -Filter Everything64.dll | Select-Object -First 1).FullName
Add-Type @"
using System; using System.Diagnostics; using System.Runtime.InteropServices;
public static class Ev {
  const string D = @"$dll";
  [DllImport(D, CharSet = CharSet.Unicode)] static extern void Everything_SetSearchW(string s);
  [DllImport(D)] static extern void Everything_SetMax(uint n);
  [DllImport(D)] static extern bool Everything_QueryW(bool wait);
  [DllImport(D)] static extern uint Everything_GetNumResults();
  [DllImport(D)] static extern uint Everything_GetTotResults();
  [DllImport(D)] public static extern bool Everything_IsDBLoaded();
  [DllImport(D)] public static extern uint Everything_GetLastError();
  [DllImport(D)] public static extern uint Everything_GetMajorVersion();
  [DllImport(D)] public static extern uint Everything_GetMinorVersion();
  public static string Time(string s) {
    Everything_SetSearchW(s); Everything_SetMax(100);
    var t = new double[25];
    for (int i = 0; i < 25; i++) {
      // Another search between, or the same one again is answered from the last.
      Everything_SetSearchW("qqzz" + i); Everything_QueryW(true);
      Everything_SetSearchW(s);
      var w = Stopwatch.StartNew();
      if (!Everything_QueryW(true)) return s + " error " + Everything_GetLastError();
      t[i] = w.Elapsed.TotalMilliseconds;
    }
    Array.Sort(t);
    return String.Format("{0,-24} {1,8} in all {2,8:F3} ms (best {3:F3})", s, Everything_GetTotResults(), t[12], t[0]);
  }
}
"@
$roots = @(Get-Volume | Where-Object { $_.DriveLetter -and $_.FileSystem -eq 'NTFS' -and $_.DriveType -eq 'Fixed' } | ForEach-Object { "$($_.DriveLetter):\" })
"drives: $roots, $env:NUMBER_OF_PROCESSORS cores"
$queries = 'report', 'readme', 'a', 'ext:pdf', 'ext:dll', 'config.json', 'zzqqxx', 'src main', 'invoice 2024', 'the quick brown', 'img_0042', 'wedding photo', 'chrome browser main', 'python test', 'windows system32 driver'
foreach ($version in '1.4.1.1032', '1.5.0.1424b') {
    "=== Everything $version"
    Invoke-WebRequest "https://www.voidtools.com/Everything-$version.x64.zip" -OutFile "$dir\$version.zip"
    Expand-Archive "$dir\$version.zip" "$dir\$version"
    $exe = (Get-ChildItem "$dir\$version" -Filter 'Everything*.exe' | Select-Object -First 1).FullName
    Get-AuthenticodeSignature $exe | ForEach-Object { "$($_.Status) $($_.SignerCertificate.Subject)" }
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $app = Start-Process $exe -ArgumentList '-startup' -PassThru
    while (-not [Ev]::Everything_IsDBLoaded() -and $clock.Elapsed.TotalSeconds -lt 180) { Start-Sleep -Milliseconds 100 }
    "loaded $([Ev]::Everything_IsDBLoaded()) after $($clock.Elapsed.TotalSeconds) s, version $([Ev]::Everything_GetMajorVersion()).$([Ev]::Everything_GetMinorVersion())"
    Start-Sleep 5
    [Ev]::Time('')
    foreach ($round in 1, 2) { foreach ($query in $queries) { [Ev]::Time($query) }; '' }
    Stop-Process -Id $app.Id -Force; Start-Sleep 3
}
"=== breve"
foreach ($round in 1, 2) { & target\release\examples\bench.exe @roots -- @queries }
