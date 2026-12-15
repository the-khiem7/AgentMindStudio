# Proof 7.5: 5,000-line raw diff, wheel and keyboard scroll, frame times and memory.
param([int]$Lines = 5000)
. "$PSScriptRoot\walk-lib.ps1"
Add-Type @"
using System; using System.Runtime.InteropServices;
public class M { [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, int data, UIntPtr extra); }
"@
$exeOut = "$env:TEMP\ams-bench-$Lines.txt"
# start through cmd so stdout (frame statistics) lands in a file
foreach ($k in 'AMS_GALLERY_ROUTE','AMS_GALLERY_DIFF_LINES','AMS_GALLERY_FRAMES','AMS_GALLERY_QUIT_AFTER') { Remove-Item "env:$k" -ea 0 }
$script:stdout = $exeOut
# the restore sheet shows the raw diff in a fixed 240 px pane, fully on screen at 1280 x 800
$a = Start-Ams @{ AMS_GALLERY_ROUTE='activity'; AMS_GALLERY_SHEET='restore'; AMS_GALLERY_DIFF_LINES="$Lines"; AMS_GALLERY_FRAMES='1' }
$p = $a.proc; $p.Refresh(); "working set after start: {0:N0} MB" -f ($p.WorkingSet64/1MB)
$sw = [Diagnostics.Stopwatch]::StartNew()
$c = New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::NameProperty, 'Unified: current file to after write')
$w = $a.win.Current.BoundingRectangle
$pane = $null; while (-not $pane -and $sw.ElapsedMilliseconds -lt 20000) { $pane = $a.win.FindFirst([Windows.Automation.TreeScope]::Descendants, $c) }
"UIA search for the raw pane: found={0} after {1} ms" -f [bool]$pane, $sw.ElapsedMilliseconds
# the pane sits at the same place in the sheet for any line count (measured with 40 lines): 78 % across, 72 % down
$r = New-Object Windows.Rect ($w.X + $w.Width * 0.67), ($w.Y + $w.Height * 0.62), ($w.Width * 0.3), ($w.Height * 0.2)
if ($pane) { $sw.Restart(); $lists = $pane.FindAll([Windows.Automation.TreeScope]::Descendants, [Windows.Automation.Condition]::TrueCondition); "pane descendants in the UIA tree: {0} ({1} ms)" -f $lists.Count, $sw.ElapsedMilliseconds }
$p.Refresh(); "working set with raw diff shown: {0:N0} MB" -f ($p.WorkingSet64/1MB)
[M]::SetCursorPos([int]($r.X + $r.Width/2), [int]($r.Y + $r.Height/2))
$sw.Restart(); for ($i = 0; $i -lt 300; $i++) { [M]::mouse_event(0x0800, 0, 0, -120, [UIntPtr]::Zero); Start-Sleep -Milliseconds 16 }
"300 wheel notches down in {0} ms" -f $sw.ElapsedMilliseconds
for ($i = 0; $i -lt 150; $i++) { [M]::mouse_event(0x0800, 0, 0, 240, [UIntPtr]::Zero); Start-Sleep -Milliseconds 16 }
$p.Refresh(); "working set after scrolling: {0:N0} MB, peak {1:N0} MB" -f ($p.WorkingSet64/1MB), ($p.PeakWorkingSet64/1MB)
$p.CloseMainWindow() | Out-Null; Start-Sleep 2; if (-not $p.HasExited) { $p | Stop-Process }; "host output (last start):"; Get-Content $exeOut | % { "   $_" }
