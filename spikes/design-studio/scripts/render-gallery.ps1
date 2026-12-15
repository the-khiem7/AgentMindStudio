# Renders every route x state x colour set to PNG through the host's snapshot hook (proof 2).
# Usage (from spikes/design-studio/scripts, after `cargo build --release`):  .\render-gallery.ps1 [-OutDir <dir>]
param([string]$OutDir = "")
$studio = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $studio "target\release\ams-design-studio.exe"
if (-not $OutDir) { $OutDir = Join-Path (git -C $studio rev-parse --show-toplevel) "docs\spikes\spk-10-slint-design\shots" }
New-Item -ItemType Directory -Force $OutDir | Out-Null
$out = (Resolve-Path $OutDir).Path
$routes = 'overview','clients','inventory','coverage','compare','plan','skills','activity','settings','raw','instructions'
$states = 'ready','loading','empty','error','busy','conflict','stale'
$sets = [ordered]@{ dark=@('dark','0'); light=@('light','0'); hc=@('dark','1') }
function Shot($name, $route, $state, $set, $sheet, $phase) {
  $env:AMS_GALLERY_ROUTE=$route; $env:AMS_GALLERY_STATE=$state
  $env:AMS_GALLERY_SCHEME=$set[0]; $env:AMS_GALLERY_HC=$set[1]
  $env:AMS_GALLERY_SHEET=$sheet; $env:AMS_GALLERY_PHASE=$phase
  $env:AMS_GALLERY_SHOT="$out\$name.png"
  & $exe | Out-Null
}
foreach ($s in $sets.Keys) {
  foreach ($r in $routes) { foreach ($st in $states) { Shot "$s-$r-$st" $r $st $sets[$s] '' 0 } }
  foreach ($p in 0..3) { Shot "$s-sheet-apply-phase$p" 'compare' 'ready' $sets[$s] 'apply' $p }
  Shot "$s-sheet-restore" 'activity' 'ready' $sets[$s] 'restore' 0
  Shot "$s-sheet-confirm-link" 'plan' 'ready' $sets[$s] 'confirm-link' 0
  Shot "$s-sheet-about" 'overview' 'ready' $sets[$s] 'about' 0
}
