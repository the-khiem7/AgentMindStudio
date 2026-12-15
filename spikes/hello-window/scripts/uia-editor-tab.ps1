# SPK-1 proof: Tab leaves the TextEdit (no keyboard trap), and the tree of the Editor, List and Markdown tabs.
param([string]$Exe = ".\target\release\hello-window.exe")
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms
$AE = [System.Windows.Automation.AutomationElement]; $TS = [System.Windows.Automation.TreeScope]
$p = Start-Process (Resolve-Path $Exe).Path -PassThru; Start-Sleep 3
$win = $AE::RootElement.FindFirst($TS::Children, (New-Object System.Windows.Automation.PropertyCondition($AE::ProcessIdProperty, $p.Id)))
function Dump($e, $d = 0) { $c = $e.Current; ('  ' * $d) + "$($c.ControlType.ProgrammaticName.Replace('ControlType.','')) name='$($c.Name)' id='$($c.AutomationId)' focusable=$($c.IsKeyboardFocusable)"; $w = [System.Windows.Automation.TreeWalker]::RawViewWalker; $ch = $w.GetFirstChild($e); $n = 0; while ($ch -and $n -lt 6) { Dump $ch ($d + 1); $ch = $w.GetNextSibling($ch); $n++ } }
foreach ($tab in 'List', 'Editor', 'Markdown') {
  $t = $win.FindFirst($TS::Descendants, (New-Object System.Windows.Automation.PropertyCondition($AE::NameProperty, $tab)))
  $t.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select(); Start-Sleep -Milliseconds 700
  "=== tab ${tab} - first items of the content pane"
  $pane = $win.FindFirst($TS::Children, (New-Object System.Windows.Automation.PropertyCondition($AE::NameProperty, $tab)))
  if ($pane) { Dump $pane 0 } else { 'pane not found by name' }
  if ($tab -eq 'Editor') {
    $ed = $win.FindFirst($TS::Descendants, (New-Object System.Windows.Automation.PropertyCondition($AE::AutomationIdProperty, 'probe-editor')))
    $ed.SetFocus(); Start-Sleep -Milliseconds 400
    "editor patterns: " + (($ed.GetSupportedPatterns() | % { $_.ProgrammaticName -replace 'Identifiers.Pattern','' }) -join ',')
    "focus before Tab: " + $AE::FocusedElement.Current.AutomationId
    foreach ($i in 1..4) { [System.Windows.Forms.SendKeys]::SendWait('{TAB}'); Start-Sleep -Milliseconds 300; $f = $AE::FocusedElement.Current; "after Tab $i : $($f.ControlType.ProgrammaticName.Replace('ControlType.','')) '$($f.Name)' id='$($f.AutomationId)'" }
    $ed2 = $win.FindFirst($TS::Descendants, (New-Object System.Windows.Automation.PropertyCondition($AE::AutomationIdProperty, 'probe-editor')))
    try { $v = $ed2.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern); "editor ValuePattern value length: " + $v.Current.Value.Length } catch { "editor has no ValuePattern" }
  }
}
Stop-Process $p -Force
