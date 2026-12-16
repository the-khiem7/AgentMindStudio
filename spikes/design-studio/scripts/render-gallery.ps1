# Renders the gallery to PNG headless (proof 2 and 7): the host runs on the Slint testing backend with the software
# renderer and draws into a buffer. No window is created or shown and no input is sent.
# Usage (from spikes/design-studio, after `cargo build`):
#   .\scripts\render-gallery.ps1                    # the kept set of docs/spikes/spk-10-slint-design/shots (about 60 files)
#   .\scripts\render-gallery.ps1 -All -OutDir <dir> # every route x state x colour set plus sheets (252 files)
param([string]$OutDir = "", [switch]$All)
$studio = Split-Path -Parent $PSScriptRoot
$targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $studio "target" }
$exe = Join-Path $targetDir "debug\ams-design-studio.exe"
if (-not (Test-Path $exe)) { $exe = Join-Path $studio "target\release\ams-design-studio.exe" }
if (-not $OutDir) { $OutDir = Join-Path (git -C $studio rev-parse --show-toplevel) "docs\spikes\spk-10-slint-design\shots" }
New-Item -ItemType Directory -Force $OutDir | Out-Null
$out = (Resolve-Path $OutDir).Path
$routes = 'overview','clients','inventory','coverage','compare','plan','skills','activity','settings','raw','instructions'
$states = 'ready','loading','empty','error','busy','conflict','stale'
$sets = [ordered]@{ dark=@('dark','0'); light=@('light','0'); hc=@('dark','1') }
function Shot($name, $route, $state, $set, $sheet, $phase, $extra = @{}) {
  $env:AMS_GALLERY_ROUTE=$route; $env:AMS_GALLERY_STATE=$state
  $env:AMS_GALLERY_SCHEME=$set[0]; $env:AMS_GALLERY_HC=$set[1]
  $env:AMS_GALLERY_SHEET=$sheet; $env:AMS_GALLERY_PHASE=$phase
  $env:AMS_GALLERY_SHOT="$out\$name.png"
  foreach ($k in $extra.Keys) { Set-Item "Env:$k" $extra[$k] }
  & $exe | Out-Null
  foreach ($k in $extra.Keys) { Remove-Item "Env:$k" }
}
function Sheets($s) {
  foreach ($p in 0..3) { Shot "$s-sheet-apply-phase$p" 'compare' 'ready' $sets[$s] 'apply' $p }
  Shot "$s-sheet-restore" 'activity' 'ready' $sets[$s] 'restore' 0
  Shot "$s-sheet-confirm-link" 'plan' 'ready' $sets[$s] 'confirm-link' 0
  Shot "$s-sheet-about" 'overview' 'ready' $sets[$s] 'about' 0
}
if ($All) {
  foreach ($s in $sets.Keys) {
    foreach ($r in $routes) { foreach ($st in $states) { Shot "$s-$r-$st" $r $st $sets[$s] '' 0 } }
    Sheets $s
  }
  return
}
# the kept set: every screen ready in each colour set, the sheets, the Coverage states and the apply phases in dark
foreach ($s in $sets.Keys) {
  foreach ($r in $routes) { Shot "$s-$r-ready" $r 'ready' $sets[$s] '' 0 }
  Shot "$s-sheet-apply-phase0" 'compare' 'ready' $sets[$s] 'apply' 0
  Shot "$s-sheet-restore" 'activity' 'ready' $sets[$s] 'restore' 0
  Shot "$s-sheet-confirm-link" 'plan' 'ready' $sets[$s] 'confirm-link' 0
  Shot "$s-sheet-about" 'overview' 'ready' $sets[$s] 'about' 0
}
foreach ($st in 'loading','empty','error','busy','conflict','stale') { Shot "dark-coverage-$st" 'coverage' $st $sets['dark'] '' 0 }
foreach ($p in 1..3) { Shot "dark-sheet-apply-phase$p" 'compare' 'ready' $sets['dark'] 'apply' $p }
# proof 7: text size 225 percent, narrow widths, WCAG text spacing. Display scales other than 1.0 cannot be snapshotted on the testing backend (proof 7.1).
Shot 'proof7-width640-coverage' 'coverage' 'ready' $sets['dark'] '' 0 @{ AMS_GALLERY_SIZE='640x800' }
Shot 'proof7-width320-coverage' 'coverage' 'ready' $sets['dark'] '' 0 @{ AMS_GALLERY_SIZE='320x640' }
# text spacing and text size fixes: every route at WCAG 1.4.12 spacing and at text size 225 percent (design-review bar off, tall window)
foreach ($r in $routes) {
  Shot "fix-wcag-spacing-$r" $r 'ready' $sets['dark'] '' 0 @{ AMS_GALLERY_SPACING='wcag'; AMS_GALLERY_SIZE='1280x1800'; AMS_GALLERY_BAR='0' }
  Shot "fix-textscale225-$r" $r 'ready' $sets['dark'] '' 0 @{ AMS_GALLERY_TEXT_SCALE='2.25'; AMS_GALLERY_SIZE='1280x1300'; AMS_GALLERY_BAR='0' }
}