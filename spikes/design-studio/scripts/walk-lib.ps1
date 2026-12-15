# Proof 3 keyboard-only walk. Keys are sent with SendKeys to the AMS window only; focus is read through UI Automation.
. "$PSScriptRoot\uia.ps1"
function Rec($label) { "{0,-56} -> {1}" -f $label, (Get-Focus) }
function TabTo($pat, $max = 40, $keys = '{TAB}') { for ($i = 1; $i -le $max; $i++) { Send $keys 180; if ((Get-Focus) -match $pat) { return $true } }; "   (target '$pat' not reached in $max presses)"; return $false }
function Cycle($route, $envs = @{}) {
  $envs.AMS_GALLERY_ROUTE = $route; $a = Start-Ams $envs; $seen = @(); $first = Get-Focus
  for ($i = 0; $i -lt 60; $i++) { Send '{TAB}' 150; $f = Get-Focus; if ($f -eq $first -and $i -gt 0) { break }; $seen += $f }
  "=== Tab cycle on $route ($($seen.Count) stops before wrap)"; $seen | % { "   $_" }; $a.proc | Stop-Process; Start-Sleep 1
}
