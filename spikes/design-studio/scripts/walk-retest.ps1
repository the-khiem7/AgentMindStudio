# Proof 3 re-run of the steps that failed first (after the fixes) and proof 5 focus checks.
. "$PSScriptRoot\walk-lib.ps1"
function Find($name) { $c = New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::NameProperty, $name); $e = $script:win.FindFirst([Windows.Automation.TreeScope]::Descendants, $c); if ($e) { "   [tree] '{0}' {1} enabled={2} offscreen={3}" -f $name, $e.Current.ControlType.ProgrammaticName.Replace('ControlType.',''), $e.Current.IsEnabled, $e.Current.IsOffscreen } else { "   [tree] '$name' absent" } }
function Begin($envs) { $a = Start-Ams $envs; $script:win = $a.win; return $a }

"##### S10 segmented on Compare"
$a = Begin @{ AMS_GALLERY_ROUTE='compare' }
TabTo 'RadioButton \| Semantic' 10 | Out-Null; Rec 'S10 on Semantic'; Send '{RIGHT}'; Rec 'S10 Right'; Send '{LEFT}'; Rec 'S10 Left'; Send '{TAB}'; Rec 'S10 Tab out of diff area'
$a.proc | Stop-Process; Start-Sleep 1

"##### S12 to S17 Plan and apply sheet, Standard mode"
$a = Begin @{ AMS_GALLERY_ROUTE='plan'; AMS_GALLERY_MODE='standard' }
TabTo 'ComboBox \| Conflict action for Kiro' 6 | Out-Null; Rec 'S12 on combo'; Send ' ' 500; Rec 'S12 Space'; Send '{DOWN}' 300; Send '~' 400; Rec 'S12 Down, Enter'
Send '{ESC}' 300
TabTo 'Continue to final review' 12 | Out-Null; Send '~' 600; Rec 'S13 Enter on Continue (expect Cancel)'
"--- S14 Tab cycle with Apply disabled"
for ($i = 0; $i -lt 7; $i++) { Send '{TAB}'; Rec "S14 Tab $($i+1)" }
for ($i = 0; $i -lt 7; $i++) { Send '+{TAB}'; Rec "S14 Shift+Tab $($i+1)" }
"--- S15"
TabTo 'CheckBox \| I reviewed' 8 | Out-Null; Send ' '; Rec 'S15 ack 1'; Send '{TAB}'; Send ' '; Rec 'S15 ack 2'; Find 'Apply to 2 targets'
"--- S14b Tab cycle with Apply enabled"
for ($i = 0; $i -lt 6; $i++) { Send '{TAB}'; Rec "S14b Tab $($i+1)" }
Send '+{TAB}'; Rec 'S14b Shift+Tab'
"--- S16 / proof 5.2 Escape"
Send '{ESC}' 700; Rec 'S16 after Escape'; Find 'Review before writing'
TabTo 'Continue to final review' 40 | Out-Null; Send '~' 600; Rec 'S16 reopened'
TabTo 'Button \| Cancel' 10 | Out-Null; Send '~' 700; Rec 'P5.2 after Enter on Cancel'
TabTo 'Continue to final review' 40 | Out-Null; Send '~' 600
TabTo 'CheckBox \| I reviewed' 8 | Out-Null; Send ' '; Send '{TAB}'; Send ' '
TabTo 'Button \| Apply to 2 targets' 6 | Out-Null; Rec 'S17 on Apply'; Send '~' 700; Rec 'S17 Enter on Apply'; Find 'Writing, do not close the app'
Send '{ESC}' 600; Rec 'S17 Escape while applying'; Find 'Writing, do not close the app'
"--- P5.1 page behind the open sheet in the UIA tree"
Find 'Back to comparison'; Find 'Skip to content'; Find 'Overview'
$a.proc | Stop-Process; Start-Sleep 1

"##### S18 / P5.4 restore sheet"
$a = Begin @{ AMS_GALLERY_ROUTE='activity'; AMS_GALLERY_SHEET='restore'; AMS_GALLERY_MODE='standard' }
Rec 'S18 restore sheet start'
for ($i = 0; $i -lt 5; $i++) { Send '{TAB}'; Rec "P5.4 restore Tab $($i+1)" }
Send '{ESC}' 600; Rec 'P5.4 Escape on restore'; Find 'Restore snapshot'
$a.proc | Stop-Process; Start-Sleep 1
$a = Begin @{ AMS_GALLERY_ROUTE='plan'; AMS_GALLERY_SHEET='confirm-link' }
Rec 'P5.4 confirm sheet start'
for ($i = 0; $i -lt 4; $i++) { Send '{TAB}'; Rec "P5.4 confirm Tab $($i+1)" }
$a.proc | Stop-Process; Start-Sleep 1

"##### S19 Activity"
$a = Begin @{ AMS_GALLERY_ROUTE='activity'; AMS_GALLERY_MODE='standard' }
TabTo 'ListItem \| op-' 10 | Out-Null; Rec 'S19 list'; Send '{DOWN}'; Rec 'S19 Down'; Send '{DOWN}'; Rec 'S19 Down'; Send '{UP}'; Rec 'S19 Up'
Send '{TAB}'; Rec 'S19 Tab'; Find 'Review restore'
$a.proc | Stop-Process; Start-Sleep 1

"##### S21 Skills in Standard mode"
$a = Begin @{ AMS_GALLERY_ROUTE='skills'; AMS_GALLERY_MODE='standard' }
Find 'Install to 1 client'; TabTo 'telemetry' 15 | Out-Null; Send ' '; Rec 'S21 Space on telemetry'; Find 'Install to 1 client'; Send '{TAB}'; Rec 'S21 Tab'
$a.proc | Stop-Process
