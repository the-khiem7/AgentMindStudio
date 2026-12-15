# Hybrid-GPU proof runner (Windows PowerShell 5.1 or PowerShell 7). Runs one configuration N times and prints
# per-run values and medians. Every GUI run is bounded: the probe quits itself, and the script stops it after 60 s.
#   .\run-probe.ps1 -Exe ..\target\release\gpu-probe.exe -Backend winit-femtovg -Runs 5 -ScrollMs 2000
param(
    [Parameter(Mandatory)][string]$Exe,
    [string]$Backend = '',
    [int]$Runs = 5,
    [int]$ScrollMs = 2000,
    [string]$Label = '',
    [string]$Api = '',
    [string]$Exe2 = ''
)
$ErrorActionPreference = 'Stop'
# LUID -> adapter name, from the DirectX registry key (read only)
$luids = @{}
Get-ChildItem 'HKLM:\SOFTWARE\Microsoft\DirectX' | ForEach-Object {
    $d = $_.GetValue('Description'); $l = $_.GetValue('AdapterLuid')
    if ($d -and $l) { $luids[('luid_0x{0:x8}_0x{1:x8}' -f ([int64]$l -shr 32), ([int64]$l -band 0xffffffff))] = $d }
}
function Median($a) { $s = @($a | Sort-Object); if ($s.Count -eq 0) { return $null }; $s[[int][math]::Floor(($s.Count - 1) / 2)] }
$rows = @()
for ($r = 1; $r -le $Runs; $r++) {
    $mf = Join-Path $env:TEMP ("gpu-probe-{0}.txt" -f [guid]::NewGuid().ToString('N'))
    $env:PROBE_METRICS_FILE = $mf
    $env:PROBE_SCROLL_MS = "$ScrollMs"
    if ($Backend) { $env:SLINT_BACKEND = $Backend } else { Remove-Item env:SLINT_BACKEND -ErrorAction SilentlyContinue }
    $ef = "$mf.err"
    if ($Api) { $env:PROBE_API = $Api } else { Remove-Item env:PROBE_API -ErrorAction SilentlyContinue }
    $env:SLINT_DEBUG_PERFORMANCE = 'refresh_lazy,console'
    $proc = Start-Process -FilePath $Exe -PassThru -RedirectStandardError $ef
    $sw = [Diagnostics.Stopwatch]::StartNew()
    $ws = 0; $mem = @{}; $eng = @{}
    while (-not $proc.HasExited -and $sw.Elapsed.TotalSeconds -lt 60) {
        $proc.Refresh(); if ($proc.WorkingSet64 -gt $ws) { $ws = $proc.WorkingSet64 }
        try {
            $pidTag = 'pid_' + $proc.Id + '_'
            $m = (Get-Counter '\GPU Process Memory(*)\Dedicated Usage' -ErrorAction Stop).CounterSamples | Where-Object { $_.InstanceName -like "$pidTag*" }
            foreach ($s in $m) { $l = [regex]::Match($s.InstanceName, 'luid_0x[0-9a-f]{8}_0x[0-9a-f]{8}').Value; if ($s.CookedValue -gt $mem[$l]) { $mem[$l] = $s.CookedValue } }
            $e = (Get-Counter '\GPU Engine(*)\Utilization Percentage' -ErrorAction Stop).CounterSamples | Where-Object { $_.InstanceName -like "$pidTag*" }
            $sum = @{}
            foreach ($s in $e) { $l = [regex]::Match($s.InstanceName, 'luid_0x[0-9a-f]{8}_0x[0-9a-f]{8}').Value; $sum[$l] += $s.CookedValue }
            foreach ($l in $sum.Keys) { if ($sum[$l] -gt $eng[$l]) { $eng[$l] = $sum[$l] } }
        } catch {}
    }
    if (-not $proc.HasExited) { $proc | Stop-Process -Force; "run $r timed out and was stopped" }
    Start-Sleep -Milliseconds 300
    $lines = if (Test-Path $mf) { Get-Content $mf } else { @() }
    $get = { param($k) ($lines | Where-Object { $_ -like "$k=*" } | Select-Object -First 1) -replace "^$k=", '' }
    $ff = [regex]::Match(($lines -join ' '), 'first_frame_ms=(\d+)').Groups[1].Value
    $gm = [regex]::Match(($lines -join ' '), 'gap_median_ms=([\d.]+) gap_p95_ms=([\d.]+)')
    $row = [ordered]@{
        Run = $r; FirstFrameMs = $ff; GlRenderer = (& $get 'GL_RENDERER'); GraphicsApi = (& $get 'graphics_api'); SlintMode = ((Get-Content $ef -ErrorAction SilentlyContinue | Where-Object { $_ -like '*Build config*' } | Select-Object -First 1) -replace '.*Backend: ',''); Notifier = (& $get 'rendering_notifier')
        WorkingSetMB = [math]::Round($ws / 1MB, 1); GapMedianMs = $gm.Groups[1].Value; GapP95Ms = $gm.Groups[2].Value
    }
    foreach ($l in ($mem.Keys + $eng.Keys | Sort-Object -Unique)) {
        $n = if ($luids[$l]) { $luids[$l] } else { $l }
        $row["Mem[$n]MB"] = [math]::Round($mem[$l] / 1MB, 1); $row["Eng[$n]%"] = [math]::Round($eng[$l], 1)
    }
    $rows += [pscustomobject]$row
    Remove-Item $mf, $ef -ErrorAction SilentlyContinue
}
Remove-Item env:PROBE_METRICS_FILE, env:PROBE_SCROLL_MS -ErrorAction SilentlyContinue
Remove-Item env:SLINT_BACKEND -ErrorAction SilentlyContinue
"== $Label exe=$(Split-Path $Exe -Leaf) SLINT_BACKEND='$Backend' runs=$Runs"
$rows | Format-Table -AutoSize | Out-String -Width 300
$med = [ordered]@{}
foreach ($c in $rows[0].PSObject.Properties.Name) { if ($c -notin 'Run','GlRenderer','GraphicsApi','Notifier','SlintMode') { $v = $rows | ForEach-Object { $_.$c } | Where-Object { $_ -ne $null -and "$_" -ne '' }; $med[$c] = Median ($v | ForEach-Object { [double]$_ }) } }
foreach ($c in 'GlRenderer','GraphicsApi','Notifier','SlintMode') { $med[$c] = ($rows | Select-Object -First 1).$c }
"MEDIAN: " + (($med.GetEnumerator() | ForEach-Object { "$($_.Key)=$($_.Value)" }) -join '; ')





