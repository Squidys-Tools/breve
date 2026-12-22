$ErrorActionPreference = 'Continue'
New-Item -ItemType Directory out -Force | Out-Null
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
$b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
"screen $b" | Tee-Object out/info.txt
# Something to see through the glass.
$bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.Clear([System.Drawing.Color]::FromArgb(24,33,43))
$cols = 'Tomato','Orange','SteelBlue','SeaGreen','Orchid','RoyalBlue'
for ($i = 0; $i -lt 6; $i++) {
  $x = 20 + ($i % 3) * 335; $y = 50 + [math]::Floor($i / 3) * 330
  $g.FillRectangle((New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromName($cols[$i]))), $x, $y, 310, 150)
  $g.FillEllipse((New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromName($cols[($i + 2) % 6]))), $x + 200, $y + 30, 90, 90)
  for ($k = 0; $k -lt 6; $k++) { $g.FillRectangle([System.Drawing.Brushes]::Gainsboro, $x, $y + 168 + $k * 22, 150 + 25 * $k, 10) }
}
$bmp.Save("$pwd\back.png")
$show = Start-Process powershell -PassThru -WindowStyle Hidden -ArgumentList '-Command', "Add-Type -AssemblyName System.Windows.Forms,System.Drawing; `$f=New-Object Windows.Forms.Form; `$f.FormBorderStyle='None'; `$f.StartPosition='Manual'; `$f.Location='0,0'; `$f.Size=New-Object Drawing.Size($($b.Width),$($b.Height - 60)); `$f.BackgroundImage=[Drawing.Image]::FromFile('$pwd\back.png'); [Windows.Forms.Application]::Run(`$f)"
Start-Sleep 3
$env:BREVE_LOG = '1'; $env:BREVE_STATE = "$pwd\state.txt"; $env:BREVE_NO_KEYS = '1'
$env:BREVE_SEED = "$pwd\README.md;$pwd\Cargo.toml;$pwd\LICENSE"
$breve = Start-Process app\breve.exe -PassThru -RedirectStandardError out/breve.log
Start-Sleep 6
function Do-Breve { param([string]$words) $p = Start-Process app\breve.exe -ArgumentList "--do $words" -Wait -PassThru -WindowStyle Hidden; "$words -> $($p.ExitCode)" | Add-Content out/info.txt }
function Record { param($name, $seconds, [scriptblock]$act)
  $w = 880; $x = [int](($b.Width - $w) / 2)
  $r = Start-Process ffmpeg -PassThru -WindowStyle Hidden -RedirectStandardError "out/$name.log" -ArgumentList "-y -f gdigrab -framerate 30 -draw_mouse 0 -offset_x $x -offset_y 0 -video_size ${w}x420 -t $seconds -i desktop -c:v libx264 -qp 0 -preset ultrafast out/$name.mkv"
  Start-Sleep 1.2; & $act; $r.WaitForExit(30000) | Out-Null }
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Text;
public static class W { public struct R { public int L, T, Rt, B; }
 delegate bool E(IntPtr h, IntPtr l);
 [DllImport("user32.dll")] static extern bool EnumWindows(E e, IntPtr l);
 [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
 [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out R r);
 [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
 public static string Rects(uint pid) { var s = new StringBuilder();
  EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); R r; if (p == pid && IsWindowVisible(h) && GetWindowRect(h, out r) && r.T == 0 && r.Rt - r.L > 100) s.Append((r.Rt - r.L) + "x" + (r.B - r.T) + " "); return true; }, IntPtr.Zero); return s.ToString(); } }
'@
function Watch-Notch { param($name, $ms) $t = [Diagnostics.Stopwatch]::StartNew(); $was = ''
  while ($t.ElapsedMilliseconds -lt $ms) { $now = [W]::Rects([uint32]$breve.Id); if ($now -ne $was) { "$name $($t.ElapsedMilliseconds) ms: $now" | Add-Content out/info.txt; $was = $now }; Start-Sleep -Milliseconds 15 } }
foreach ($style in 'slide', 'shrink') {
  Do-Breve "motion $style"; Do-Breve 'motion slower 10'
  Record "volume-$style" 6 { Do-Breve 'motion play volume'; Watch-Notch "volume $style" 4000 }
  Start-Sleep 7; Do-Breve 'fold'; Start-Sleep 5
}
if (-not $breve.HasExited) { Stop-Process -Id $breve.Id }
Stop-Process -Id $show.Id
