# The -Apps part of e2e-snippets.ps1, which dot-sources it: it uses that script's functions, its
# library of snippets and its running breve.
$temp = Join-Path ([IO.Path]::GetTempPath()) "breve-snippets-apps-$PID"
New-Item -ItemType Directory -Force -Path $temp | Out-Null
$started = @()
try {
    # A rich text box, as WordPad and many older programs have.
    $rich = New-Object System.Windows.Forms.RichTextBox
    $rich.Dock = 'Fill'; $box.Visible = $false; $form.Controls.Add($rich); [void]$rich.Focus(); Pump 300
    Type-Text ';qzs'; Expect-From 'rich text, short' { $rich.Text } $short
    $rich.Clear(); Tap $LEFT; Pump 150
    Type-Text ';qzl'; Pump 900; Type-Text 'in'; Expect-From 'rich text, lines' { $rich.Text } "Top`nMid [in]`nEnd"
    $rich.Dispose(); $box.Visible = $true

    # Import, with what a Raycast export holds: one here already, one whose keyword is taken, one
    # whose keyword can't be one, a new one, and one with no keyword.
    $raycast = "$temp\raycast.json"
    [IO.File]::WriteAllText($raycast, (ConvertTo-Json @(
        @{ name = 'Check shifted'; text = 'loud'; keyword = ';qz!' },
        @{ name = 'Taken'; text = 'other'; keyword = ';qzs' },
        @{ name = 'Spaced'; text = 'spaced'; keyword = 'a b' },
        @{ name = 'From Raycast'; text = "Imported on {date format=""yyyy""}, `"quoted`" \ {unknown}"; keyword = '!qzr' },
        @{ name = 'No keyword'; text = 'plain' }
    )))
    Start-Process $Exe -ArgumentList '--do', 'import-snippets' -Wait
    $dialog = Await-Window $null '#32770'
    if ($dialog -eq [IntPtr]::Zero) { Report 'import' $false ', no dialog' } else {
        Pump 1500; Shot 'import-dialog'
        Type-Text $raycast 15; Pump 300; Tap $ENTER
        $came = Wait-Log $log 'snippets watching 6 keywords' 6000
        Pump 2000; Shot 'imported'
        $names = @((Get-Content $library -Raw -Encoding UTF8 | ConvertFrom-Json) | ForEach-Object name)
        Report 'import' ($came -and $names.Count -eq 9) ", $($names.Count) snippets: $($names -join ', ')"
    }
    Click ($form.Left + 300) ($form.Top + 150); Pump 1200
    $box.Clear(); Tap $LEFT; Pump 200
    Type-Text '!qzr'; Expect 'imported snippet' "Imported on $((Get-Date).Year), `"quoted`" \ {unknown}"

    $exported = "$temp\exported.json"
    Start-Process $Exe -ArgumentList '--do', 'export-snippets' -Wait
    $dialog = Await-Window $null '#32770'
    if ($dialog -eq [IntPtr]::Zero) { Report 'export' $false ', no dialog' } else {
        Pump 1500; Shot 'export-dialog'
        Type-Text $exported 15; Pump 300; Tap $ENTER
        $came = Wait-Until { Test-Path $exported } 6000
        Pump 1500; Shot 'exported'
        $same = $came -and (Get-Content $exported -Raw -Encoding UTF8) -ceq (Get-Content $library -Raw -Encoding UTF8)
        Report 'export' $same ''
    }
    Click ($form.Left + 300) ($form.Top + 150); Pump 1200

    $form.Hide(); Pump 300

    # Edge says what its boxes hold in the window's title.
    $page = "$temp\page.html"
    @'
<!DOCTYPE html><meta charset="utf-8"><title>breve:</title>
<style>*{box-sizing:border-box}body{margin:0;height:100vh;display:grid;grid-template-rows:1fr 1fr}
textarea,div{width:100%;height:100%;font:20px sans-serif;border:2px solid #888;overflow:auto}</style>
<textarea id="t"></textarea><div id="c" contenteditable></div>
<script>
let sent = 0;
const say = () => document.title = 'breve:' + encodeURIComponent(JSON.stringify(
  { t: t.value, c: c.innerText.replace(/\u00a0/g, ' ').replace(/\n+/g, '\n').trim(), sent }));
c.addEventListener('keydown', e => { if (e.key === 'Enter' && !e.shiftKey) { sent++; e.preventDefault(); say(); } });
document.addEventListener('input', say); say();
</script>
'@ | Set-Content -Path $page -Encoding UTF8
    $edge = "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe"
    if (-not (Test-Path $edge)) { 'Edge: not here, skipped' } else {
        $url = ([Uri]$page).AbsoluteUri
        $started += Start-Process $edge -PassThru -ArgumentList "--user-data-dir=$temp\edge", '--no-first-run',
            '--no-default-browser-check', '--window-position=60,60', '--window-size=900,600', "--app=$url"
        $window = Await-Window 'breve:' 'Chrome_WidgetWin_1' 40000
        if ($window -eq [IntPtr]::Zero) { Report 'Edge' $false ', no window' } else {
            function Page { try { [Uri]::UnescapeDataString([SnippetsCheck]::Title($window).Substring(6)) | ConvertFrom-Json } catch { $null } }
            function Empty { Key $CTRL 0; Tap 0x41; Key $CTRL $UP; Pump 60; Tap 0x08; Pump 150 }
            Pump 2000; Focus $window 0.3
            Type-Text 'a ;qzs'; Expect-From 'Edge, short' { (Page).t } "a $short"; Empty
            Type-Text ';qzl'; Pump 900; Type-Text 'in'; Expect-From 'Edge, lines' { (Page).t } "Top`nMid [in]`nEnd"; Empty
            Type-Text ';qzb'; Expect-From 'Edge, long' { (Page).t } $long; Empty
            Type-Text ';qza'; Pump 2500; Type-Text 'Ana'; Tap $ENTER; Pump 1200; Type-Text 'hi'
            Expect-From 'Edge, question' { (Page).t } 'Dear Ana, hi!'; Empty

            Focus $window 0.75
            Type-Text 'a ;qzs'; Expect-From 'chat box, short' { (Page).c } "a $short"; Empty
            Type-Text ';qzl'; Pump 900; Type-Text 'in'; Expect-From 'chat box, lines' { (Page).c } "Top`nMid [in]`nEnd"
            Shot 'edge'
            Report 'chat box, nothing sent' ((Page).sent -eq 0) ", $((Page).sent) sent"; Empty

            # Over and over at a typist's uneven pace, each time with something else on the clipboard.
            Focus $window 0.3
            $before = $failures.Count
            foreach ($round in 1..$Rounds) {
                $data = New-Object System.Windows.Forms.DataObject
                $data.SetText("round $round"); $data.SetData('HTML Format', "Version:0.9 <b>$round</b>")
                [System.Windows.Forms.Clipboard]::SetDataObject($data, $true)
                $gap = 8 + (($round * 37) % 70)
                if ($round % 2) { Type-Text "x ;qzs y" $gap; $want = "x $short y" }
                else { Type-Text ';qzl' $gap; Pump 700; Type-Text 'in' $gap; $want = "Top`nMid [in]`nEnd" }
                Expect-From "round $round at $gap ms" { (Page).t } $want -Quiet
                $kept = [System.Windows.Forms.Clipboard]::GetDataObject()
                if ($kept.GetText() -cne "round $round" -or -not $kept.GetDataPresent('HTML Format')) {
                    Report "round $round clipboard" $false ", holds '$($kept.GetText())': $($kept.GetFormats() -join ', ')"
                }
                Empty
            }
            Report "$Rounds rounds" ($failures.Count -eq $before) ", $($failures.Count - $before) failed"
        }
    }

    # A program reading lines from a console.
    $reader = "$temp\reader.ps1"
    'param($file) $Host.UI.RawUI.WindowTitle = "breve console"; while ($true) { [IO.File]::AppendAllText($file, (Read-Host) + "`n") }' |
        Set-Content -Path $reader -Encoding UTF8
    $hosts = @(@{ name = 'console'; exe = 'conhost.exe'; first = @() })
    if (Get-Command wt.exe -ErrorAction SilentlyContinue) {
        $hosts += @{ name = 'Windows Terminal'; exe = 'wt.exe'; first = @('new-tab') }
    } else { 'Windows Terminal: not here, skipped' }
    foreach ($terminal in $hosts) {
        $file = "$temp\$($terminal.exe).txt"
        $started += Start-Process $terminal.exe -PassThru -ArgumentList ($terminal.first + @(
            'powershell.exe', '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $reader, $file))
        $window = Await-Window 'breve console' $null 30000
        if ($window -eq [IntPtr]::Zero) { Report $terminal.name $false ', no window'; continue }
        Pump 1500; Focus $window
        $read = { if (Test-Path $file) { ([IO.File]::ReadAllText($file)).TrimEnd("`n") } }
        Type-Text 'say ;qzs'; Pump 600; Tap $ENTER; Expect-From "$($terminal.name), short" $read "say $short"
        Remove-Item $file -ErrorAction SilentlyContinue
        Type-Text ';qzb'; Pump 900; Shot $terminal.exe; Tap $ENTER; Expect-From "$($terminal.name), long" $read $long
        Key $CTRL 0; Tap 0x43; Key $CTRL $UP; Pump 800
    }

    $started += Start-Process notepad.exe -PassThru
    $window = Await-Window $null 'Notepad' 20000
    if ($window -eq [IntPtr]::Zero) { Report 'Notepad' $false ', no window' } else {
        Pump 1500; Focus $window
        $read = { ([SnippetsCheck]::EditText($window) -replace "`r`n?", "`n") }
        $front = [SnippetsCheck]::GetForegroundWindow()
        "Notepad: window $window, in front $front $([SnippetsCheck]::Class($front)) '$([SnippetsCheck]::Title($front))'"
        foreach ($char in ';qzs'.ToCharArray()) {
            Type-Text $char 40; $front = [SnippetsCheck]::GetForegroundWindow()
            "  after '$char': front $front $([SnippetsCheck]::Class($front)), holds '$(& $read)'"
        }
        Expect-From 'Notepad, first' $read $short
        Key $CTRL 0; Tap 0x41; Key $CTRL $UP; Pump 60; Tap 0x08; Pump 200
        Type-Text ';qzs and '; Type-Text ';qzl'; Pump 900; Type-Text 'in'
        Expect-From 'Notepad' $read "$short and Top`nMid [in]`nEnd"
        Shot 'notepad'
    }
} finally {
    # Only what this script started, by its own PID.
    foreach ($process in $started) {
        if (-not $process.HasExited) { Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue }
    }
    Start-Sleep -Milliseconds 500
    Remove-Item $temp -Recurse -Force -ErrorAction SilentlyContinue
}
