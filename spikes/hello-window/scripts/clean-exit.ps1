# SPK-1 proof 3: clean exit by Quit button, by window close, and while minimized. Prints exit code and leftover processes.
param([string]$Exe = ".\target\release\hello-window.exe")
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$AE = [System.Windows.Automation.AutomationElement]; $TS = [System.Windows.Automation.TreeScope]
$Exe = (Resolve-Path $Exe).Path
foreach ($mode in 'quit-button', 'close-window', 'minimized-then-close') {
  $p = Start-Process $Exe -PassThru; Start-Sleep -Seconds 3
  $win = $AE::RootElement.FindFirst($TS::Children, (New-Object System.Windows.Automation.PropertyCondition($AE::ProcessIdProperty, $p.Id)))
  if ($mode -eq 'quit-button') { $b = $win.FindFirst($TS::Descendants, (New-Object System.Windows.Automation.PropertyCondition($AE::AutomationIdProperty, 'probe-quit'))); $b.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke() }
  else {
    if ($mode -eq 'minimized-then-close') { $wp = $win.GetCurrentPattern([System.Windows.Automation.WindowPattern]::Pattern); $wp.SetWindowVisualState([System.Windows.Automation.WindowVisualState]::Minimized); Start-Sleep -Milliseconds 800 }
    [void]$p.CloseMainWindow()
  }
  $sw = [Diagnostics.Stopwatch]::StartNew(); $done = $p.WaitForExit(10000)
  "{0}: exited={1} exit code={2} after {3} ms; processes left={4}" -f $mode, $done, $(if ($done) { $p.ExitCode } else { 'n/a' }), $sw.ElapsedMilliseconds, @(Get-Process -Id $p.Id -ErrorAction SilentlyContinue).Count
  if (-not $done) { Stop-Process -Id $p.Id -Force }
}
