# Renderer comparison run (SPK-1 proof 2 and 3). Usage: .\scripts\run-renderer.ps1 -Exe .\target\release\hello-window.exe
param([string]$Exe = ".\target\release\hello-window.exe", [string]$Backends = 'unset,winit-femtovg,winit-software', [int]$Runs = 5)
$Exe = (Resolve-Path $Exe).Path
foreach ($b in ($Backends -split ',' | ForEach-Object { if ($_ -eq 'unset') { '' } else { $_ } })) {
  $label = if ($b) { $b } else { '(unset)' }
  $wall = @(); $first = @(); $ws = @(); $codes = @()
  for ($i = 0; $i -lt $Runs; $i++) {
    $m = Join-Path $env:TEMP "hello-metrics-$PID.txt"; Remove-Item $m -ErrorAction SilentlyContinue
    if ($b) { $env:SLINT_BACKEND = $b } else { Remove-Item Env:SLINT_BACKEND -ErrorAction SilentlyContinue }
    $env:HELLO_METRICS_FILE = $m; $env:HELLO_AUTOEXIT_MS = '2500'
    $sw = [Diagnostics.Stopwatch]::StartNew()
    $p = Start-Process $Exe -PassThru
    Start-Sleep -Milliseconds 1500
    $p.Refresh(); $ws += [math]::Round($p.WorkingSet64 / 1MB, 1)
    $p.WaitForExit(); $sw.Stop()
    $wall += $sw.ElapsedMilliseconds; $codes += $p.ExitCode
    $line = (Get-Content $m -ErrorAction SilentlyContinue | Select-String 'first_frame_ms=(\d+)').Matches
    if ($line) { $first += [int]$line[0].Groups[1].Value }
    if ($i -eq 0) { "--- metrics file ($label):"; Get-Content $m }
  }
  "{0}: exit codes [{1}] wall_ms [{2}] first_frame_ms [{3}] working_set_MB@1.5s [{4}]" -f $label, ($codes -join ','), ($wall -join ','), ($first -join ','), ($ws -join ',')
}
Remove-Item Env:SLINT_BACKEND, Env:HELLO_METRICS_FILE, Env:HELLO_AUTOEXIT_MS -ErrorAction SilentlyContinue
