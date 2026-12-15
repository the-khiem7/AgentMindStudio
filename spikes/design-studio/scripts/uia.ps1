# UI Automation helpers for proofs 3 to 5 (Windows PowerShell 5.1 or PowerShell 7).
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms
Add-Type @"
using System; using System.Runtime.InteropServices;
public class W {
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
  // Windows only lets the foreground process steal focus; a synthetic Alt press lifts that lock.
  public static bool Activate(IntPtr h) { keybd_event(0x12, 0, 0, UIntPtr.Zero); ShowWindow(h, 9); bool ok = SetForegroundWindow(h); keybd_event(0x12, 0, 2, UIntPtr.Zero); return ok && GetForegroundWindow() == h; }
}
"@
function Start-Ams([hashtable]$envs = @{}) {
  for ($try = 1; $try -le 4; $try++) {
    $r = Start-AmsOnce $envs
    # the accessibility tree reports focus only after the first key event; Tab then Shift+Tab returns to the start point
    for ($k = 0; $k -lt 6; $k++) { Send '{TAB}' 400; $f = [Windows.Automation.AutomationElement]::FocusedElement; if ($f.Current.ControlType -ne [Windows.Automation.ControlType]::Pane) { break } }
    Send '+{TAB}' 300
    $f = [Windows.Automation.AutomationElement]::FocusedElement
    if ($f.Current.ProcessId -eq $r.proc.Id -and $f.Current.ControlType -ne [Windows.Automation.ControlType]::Pane) { return $r }
    Write-Warning ("try {0}: focus pid={1} ams={2} type={3} fg={4} hwnd={5}" -f $try, $f.Current.ProcessId, $r.proc.Id, $f.Current.ControlType.ProgrammaticName, [W]::GetForegroundWindow(), $script:hwnd)
    $r.proc | Stop-Process; Start-Sleep 1
  }
  throw "could not give the window keyboard focus"
}
function Start-AmsOnce([hashtable]$envs) {
  foreach ($k in 'AMS_GALLERY_SHOT','AMS_GALLERY_ROUTE','AMS_GALLERY_STATE','AMS_GALLERY_SCHEME','AMS_GALLERY_HC','AMS_GALLERY_SHEET','AMS_GALLERY_PHASE','AMS_GALLERY_SIZE','AMS_GALLERY_MODE') { Remove-Item "env:$k" -ea 0 }
  foreach ($k in $envs.Keys) { Set-Item "env:$k" $envs[$k] }
  $exe = Join-Path (Split-Path -Parent $PSScriptRoot) "target\release\ams-design-studio.exe"
  if ($script:stdout) { $p = Start-Process $exe -PassThru -RedirectStandardOutput $script:stdout } else { $p = Start-Process $exe -PassThru }
  # the process owns helper windows too, so find the top-level window by process id and title
  $cond = New-Object Windows.Automation.AndCondition (New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::ProcessIdProperty, $p.Id)), (New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::NameProperty, "AgentMindStudio"))
  $root = $null
  for ($i = 0; $i -lt 40 -and $root -eq $null; $i++) { Start-Sleep -Milliseconds 250; $root = [Windows.Automation.AutomationElement]::RootElement.FindFirst([Windows.Automation.TreeScope]::Children, $cond) }
  $hwnd = [IntPtr]$root.Current.NativeWindowHandle
  Start-Sleep 1
  $ok = $false; for ($i = 0; $i -lt 8 -and -not $ok; $i++) { $ok = [W]::Activate($hwnd); Start-Sleep -Milliseconds 500 } if (-not $ok) { Write-Warning "window is not in the foreground; keyboard steps will not reach it" }
  # first UIA request makes the toolkit build its accessibility tree; touch it, wait, take the foreground again
  $null = $root.FindAll([Windows.Automation.TreeScope]::Descendants, [Windows.Automation.Condition]::TrueCondition); Start-Sleep 1
  [W]::Activate($hwnd) | Out-Null; Start-Sleep -Milliseconds 600
  $script:hwnd = $hwnd; $script:amsPid = $p.Id
  return @{ proc = $p; win = $root }
}
function Get-Focus { $e = [Windows.Automation.AutomationElement]::FocusedElement; $x = ""
  # a terminal on the same desktop can take focus for a moment; wait for it to come back
  for ($i = 0; $i -lt 10 -and $script:amsPid -and $e.Current.ProcessId -ne $script:amsPid; $i++) { if ($script:hwnd -ne [IntPtr]::Zero) { [W]::Activate($script:hwnd) | Out-Null }; Start-Sleep -Milliseconds 200; $e = [Windows.Automation.AutomationElement]::FocusedElement }
  if ($script:amsPid -and $e.Current.ProcessId -ne $script:amsPid) { return "(focus outside AMS)" }
  try { $p = $e.GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern); $x = " [" + $p.Current.ExpandCollapseState + "]" } catch {}
  try { $p = $e.GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern); $x += " [" + $p.Current.ToggleState + "]" } catch {}
  if (-not $e.Current.IsEnabled) { $x += " [disabled]" }
  "{0} | {1}{2}" -f $e.Current.ControlType.ProgrammaticName.Replace('ControlType.',''), $e.Current.Name, $x }
$script:hwnd = [IntPtr]::Zero
# Other programs on a shared desktop can take the foreground at any time, so check before every key.
function Send($keys, $wait = 250) {
  if ($script:hwnd -ne [IntPtr]::Zero -and [W]::GetForegroundWindow() -ne $script:hwnd) { for ($i = 0; $i -lt 10 -and -not [W]::Activate($script:hwnd); $i++) { Start-Sleep -Milliseconds 200 } }
  [Windows.Forms.SendKeys]::SendWait($keys); Start-Sleep -Milliseconds $wait }
function Dump-Tree($el, $depth = 0, $max = 40) {
  $walker = [Windows.Automation.TreeWalker]::ControlViewWalker
  $c = $walker.GetFirstChild($el)
  while ($c -ne $null) {
    $ci = $c.Current
    "{0}{1} '{2}' id='{3}' focusable={4} enabled={5}" -f ('  ' * $depth), $ci.ControlType.ProgrammaticName.Replace('ControlType.',''), $ci.Name, $ci.AutomationId, $ci.IsKeyboardFocusable, $ci.IsEnabled
    if ($depth -lt $max) { Dump-Tree $c ($depth + 1) $max }
    $c = $walker.GetNextSibling($c)
  }
}
