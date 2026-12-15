# Launch hello-window with given env and save a PNG of its window (SPK-1 DPI / renderer / theme proofs).
# Usage: .\scripts\capture.ps1 -Out shot.png [-Backend winit-software] [-ScaleFactor 2] [-ClickId probe-theme] [-Wait 3] [-Scale 1.0]
param([string]$Out, [string]$Backend = '', [string]$ScaleFactor = '', [string]$ClickId = '', [int]$Wait = 3, [double]$Scale = 1.0,
      [string]$Exe = ".\target\release\hello-window.exe")
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Dpi { [DllImport("user32.dll")] public static extern bool SetProcessDPIAware(); }
"@
[void][Dpi]::SetProcessDPIAware()
$AE = [System.Windows.Automation.AutomationElement]
$Exe = (Resolve-Path $Exe).Path
Remove-Item Env:HELLO_AUTOEXIT_MS, Env:SLINT_BACKEND, Env:SLINT_SCALE_FACTOR -ErrorAction SilentlyContinue
if ($Backend) { $env:SLINT_BACKEND = $Backend }
if ($ScaleFactor) { $env:SLINT_SCALE_FACTOR = $ScaleFactor }
$p = Start-Process $Exe -PassThru
Start-Sleep -Seconds $Wait
$cond = New-Object System.Windows.Automation.PropertyCondition($AE::ProcessIdProperty, $p.Id)
$win = $AE::RootElement.FindFirst([System.Windows.Automation.TreeScope]::Children, $cond)
if ($ClickId) {
  $c2 = New-Object System.Windows.Automation.PropertyCondition($AE::AutomationIdProperty, $ClickId)
  $b = $win.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $c2)
  $b.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
  Start-Sleep -Milliseconds 1200
  # an About click opens a second top-level window: capture that one instead
  $wins = $AE::RootElement.FindAll([System.Windows.Automation.TreeScope]::Children, $cond)
  if ($wins.Count -gt 1 -and $ClickId -eq 'probe-about') { $win = $wins[$wins.Count - 1]; if ($win.Current.Name -notlike 'About*') { $win = $wins[0] } }
}
$r = $win.Current.BoundingRectangle
$bmp = New-Object System.Drawing.Bitmap([int]$r.Width, [int]$r.Height)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen([int]$r.X, [int]$r.Y, 0, 0, $bmp.Size)
if ($Scale -ne 1.0) {
  $nb = New-Object System.Drawing.Bitmap($bmp, [int]($r.Width * $Scale), [int]($r.Height * $Scale)); $bmp.Dispose(); $bmp = $nb
}
New-Item -ItemType Directory (Split-Path $Out -Parent) -Force -ErrorAction SilentlyContinue | Out-Null
$bmp.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
"{0}: window '{1}' rect {2}x{3} at ({4},{5}); png {6} bytes" -f $Out, $win.Current.Name, $r.Width, $r.Height, $r.X, $r.Y, (Get-Item $Out).Length
Stop-Process -Id $p.Id -Force
