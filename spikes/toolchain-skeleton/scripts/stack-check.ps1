# SPK-2 stack check (GT-01): run the headless gallery renders of the design studio on the MAIN thread of a
# debug build, with a given main-thread stack size, and report stack overflows (exit code 0xC00000FD, or 0xC0000409 from the Rust overflow handler).
# No window is created: the host renders with the Slint testing backend and the software renderer into a buffer.
#
#   .\stack-check.ps1 -Exe <ams-design-studio.exe built in debug> -StackKiB 1024 [-Set kept|all] [-Out <file>]
#
# The stack size is set on a copy of the executable with `editbin /STACK:<bytes>`, which writes the same PE header
# field (SizeOfStackReserve) as the `/STACK` linker argument, so one build serves every size.
param(
  [Parameter(Mandatory)] [string]$Exe,
  [Parameter(Mandatory)] [int]$StackKiB,
  [ValidateSet('kept', 'all')] [string]$Set = 'all',
  [string]$Out = ''
)
$ErrorActionPreference = 'Stop'
$vs = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -products * -latest -property installationPath
$editbin = (Get-ChildItem "$vs\VC\Tools\MSVC\*\bin\Hostx64\x64\editbin.exe" | Select-Object -Last 1).FullName
$work = Join-Path $env:TEMP "ams-stack-$StackKiB.exe"
Copy-Item $Exe $work -Force
& $editbin /NOLOGO "/STACK:$($StackKiB * 1024)" $work | Out-Null
$png = Join-Path $env:TEMP 'ams-stack-shot.png'
$routes = 'overview', 'clients', 'inventory', 'coverage', 'compare', 'plan', 'skills', 'activity', 'settings', 'raw', 'instructions'
$states = 'ready', 'loading', 'empty', 'error', 'busy', 'conflict', 'stale'
$sets = [ordered]@{ dark = @('dark', '0'); light = @('light', '0'); hc = @('dark', '1') }
$cases = @()
foreach ($s in $sets.Keys) {
  foreach ($r in $routes) {
    $list = if ($Set -eq 'all') { $states } else { @('ready') }
    foreach ($st in $list) { $cases += , @($s, $r, $st, '', 0) }
  }
  foreach ($p in 0..3) { $cases += , @($s, 'compare', 'ready', 'apply', $p) }
  $cases += , @($s, 'activity', 'ready', 'restore', 0)
  $cases += , @($s, 'plan', 'ready', 'confirm-link', 0)
  $cases += , @($s, 'overview', 'ready', 'about', 0)
}
$overflow = @(); $other = @(); $ok = 0
$sw = [Diagnostics.Stopwatch]::StartNew()
foreach ($c in $cases) {
  $cs = $sets[$c[0]]
  $env:AMS_GALLERY_ROUTE = $c[1]; $env:AMS_GALLERY_STATE = $c[2]
  $env:AMS_GALLERY_SCHEME = $cs[0]; $env:AMS_GALLERY_HC = $cs[1]
  $env:AMS_GALLERY_SHEET = $c[3]; $env:AMS_GALLERY_PHASE = $c[4]
  $env:AMS_GALLERY_SHOT = $png
  & $work *> $null
  $code = $LASTEXITCODE
  if ($code -eq 0) { $ok++ }
  elseif ($code -eq -1073741571 -or $code -eq -1073740791) { $overflow += ($c -join '/') }
  else { $other += "$($c -join '/') exit=$code" }
}
Remove-Item Env:AMS_GALLERY_* -ErrorAction SilentlyContinue
$line = "stack=${StackKiB}KiB set=$Set cases=$($cases.Count) ok=$ok stack_overflow=$($overflow.Count) other_failures=$($other.Count) seconds=$([int]$sw.Elapsed.TotalSeconds)"
if ($overflow.Count) { $line += " first_overflow=$($overflow[0])" }
if ($other.Count) { $line += " first_other=$($other[0])" }
Write-Output $line
if ($Out) { Add-Content $Out $line }
Remove-Item $work -Force
