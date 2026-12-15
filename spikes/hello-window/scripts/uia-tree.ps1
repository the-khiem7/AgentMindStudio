# UI Automation inspection of the running hello-window (SPK-1 accessibility proof).
# Usage: .\scripts\uia-tree.ps1 [-Exe .\target\release\hello-window.exe] [-Tabs 25] [-MaxDepth 12]
param([string]$Exe = ".\target\release\hello-window.exe", [int]$Tabs = 25, [int]$MaxDepth = 12)
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms
$AE = [System.Windows.Automation.AutomationElement]
$Exe = (Resolve-Path $Exe).Path
Remove-Item Env:HELLO_AUTOEXIT_MS -ErrorAction SilentlyContinue
$p = Start-Process $Exe -PassThru
Start-Sleep -Seconds 3
$cond = New-Object System.Windows.Automation.PropertyCondition($AE::ProcessIdProperty, $p.Id)
$win = $AE::RootElement.FindFirst([System.Windows.Automation.TreeScope]::Children, $cond)
if (-not $win) { 'window not found'; $p.Kill(); exit 1 }
function Describe($e) {
  $c = $e.Current
  $pat = ($e.GetSupportedPatterns() | % { $_.ProgrammaticName -replace 'Identifiers.Pattern','' }) -join ','
  "{0} | name='{1}' | id='{2}' | class='{3}' | focusable={4} | enabled={5} | patterns=[{6}]" -f $c.ControlType.ProgrammaticName.Replace('ControlType.',''), $c.Name, $c.AutomationId, $c.ClassName, $c.IsKeyboardFocusable, $c.IsEnabled, $pat
}
function Walk($e, $depth) {
  if ($depth -gt $MaxDepth) { return }
  ('  ' * $depth) + (Describe $e)
  $w = [System.Windows.Automation.TreeWalker]::RawViewWalker
  $ch = $w.GetFirstChild($e)
  while ($ch) { Walk $ch ($depth + 1); $ch = $w.GetNextSibling($ch) }
}
"=== UIA tree (raw view)"
Walk $win 0
"=== Focus order (Tab presses from window focus)"
try { $win.SetFocus() } catch { "SetFocus failed: $_" }
Start-Sleep -Milliseconds 500
for ($i = 0; $i -lt $Tabs; $i++) {
  $f = $AE::FocusedElement
  $c = $f.Current
  "{0,2}: {1} '{2}' id='{3}'" -f $i, $c.ControlType.ProgrammaticName.Replace('ControlType.',''), $c.Name, $c.AutomationId
  [System.Windows.Forms.SendKeys]::SendWait('{TAB}')
  Start-Sleep -Milliseconds 250
}
$p.Kill()
