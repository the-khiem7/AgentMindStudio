# TST-40 reparse-point proof (SPK-7): generate links in a temp copy of a skill fixture and classify them
# without following them outside the declared root. Read-only against fixtures/.
param([string]$Fixtures = "fixtures\clients\kiro\skill\cases\valid")
$ErrorActionPreference = 'Stop'
$tmp = Join-Path $env:TEMP ("ams-spk7-reparse-" + (Get-Date -Format yyyyMMddHHmmss))
$root = Join-Path $tmp 'root'; $outside = Join-Path $tmp 'outside'
New-Item -ItemType Directory $root, $outside | Out-Null
Copy-Item -Recurse "$((Resolve-Path $Fixtures).Path)\*" $root
"outside-file stand-in" | Set-Content (Join-Path $outside 'target.txt')
New-Item -ItemType Junction -Path (Join-Path $root 'linked-junction') -Target $outside | Out-Null
$sym = 'created'
try { New-Item -ItemType SymbolicLink -Path (Join-Path $root 'linked-symlink-file') -Target (Join-Path $outside 'target.txt') | Out-Null }
catch { $sym = "not created: $($_.Exception.Message)" }
"symlink creation without elevation: $sym"
function Scan($dir, $declaredRoot) {
  foreach ($e in Get-ChildItem $dir -Force) {
    $rel = $e.FullName.Substring($declaredRoot.Length)
    if ($e.Attributes -band [IO.FileAttributes]::ReparsePoint) {
      $inside = $false
      foreach ($t in @($e.Target)) { if ($t -and $t.StartsWith($declaredRoot, [StringComparison]::OrdinalIgnoreCase)) { $inside = $true } }
      "{0,-28} reparse-point type={1} target-inside-root={2} followed=no" -f $rel, $e.LinkType, $inside
    } elseif ($e.PSIsContainer) { Scan $e.FullName $declaredRoot }
  }
}
"--- scan (links are reported, never traversed)"
Scan $root $root
"--- control: a naive recursive scan that follows the junction finds the outside file, count:"
(Get-ChildItem $root -Recurse -File -Force | Where-Object Name -eq 'target.txt' | Measure-Object).Count
if ($tmp -like "$env:TEMP\ams-spk7-reparse-*") {
  Get-ChildItem $root -Recurse -Force | Where-Object { $_.Attributes -band [IO.FileAttributes]::ReparsePoint } | ForEach-Object { $_.Delete() }
  Remove-Item $tmp -Recurse -Force
}
"cleanup done: $(-not (Test-Path $tmp)); outside file untouched by cleanup is irrelevant (temp deleted)"
