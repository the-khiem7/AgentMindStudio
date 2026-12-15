# Proof 3: keyboard-only walk, steps 3 to 22 of proofs.md. Run from spikes/design-studio/scripts after a release build.
. "$PSScriptRoot\walk-lib.ps1"
function Find($name) { $c = New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::NameProperty, $name); $e = $script:win.FindFirst([Windows.Automation.TreeScope]::Descendants, $c); if ($e) { "   [tree] '{0}' {1} enabled={2} offscreen={3}" -f $name, $e.Current.ControlType.ProgrammaticName.Replace('ControlType.',''), $e.Current.IsEnabled, $e.Current.IsOffscreen } else { "   [tree] '$name' absent" } }
function Begin($envs) { $a = Start-Ams $envs; $script:win = $a.win; return $a }

"##### Part A: read-only, dark, Overview"
$a = Begin @{ AMS_GALLERY_SCHEME='dark' }
Rec 'S1 start point'
TabTo 'Skip to content' 30 | Out-Null; Rec 'S3 on skip link'
Send '~'; Rec 'S3 Enter on Skip to content'; Send '{TAB}'; Rec 'S3 next Tab'
TabTo 'Button \| Scan now' 5 | Out-Null; Send '~' 500; Rec 'S4 Enter on Scan now'
Send '{TAB}'; Rec 'S4 Tab'; Send '{TAB}'; Rec 'S4 Tab'
TabTo 'ListItem \| Codex' 20 | Out-Null; Rec 'S5 card'
Send '~'; Rec 'S5 Enter'; Send '{RIGHT}'; Rec 'S5 Right'; Send '{LEFT}'; Rec 'S5 Left'; Send ' '; Rec 'S5 Space'
TabTo 'ListItem \| Coverage$' 40 | Out-Null; Send '~' 600; Rec 'S6 Enter on Coverage'
TabTo 'ListItem \| collision, Copilot CLI' 10 | Out-Null; Rec 'S7 grid entered'
Send '{TAB}'; Rec 'S7 Tab again (leaves grid?)'; Send '+{TAB}'; Rec 'S7 Shift+Tab back'
Send '{RIGHT}'; Rec 'S8 Right'; Send '{DOWN}'; Rec 'S8 Down'; Send '{END}'; Rec 'S8 End'; Send '{HOME}'; Rec 'S8 Home'
Send '^{END}'; Rec 'S8 Ctrl+End'; Send '^{HOME}'; Rec 'S8 Ctrl+Home'; Send '{UP}'; Rec 'S8 Up at top'
Send '{RIGHT}'; Send '~' 600; Rec 'S9 Enter on a cell'
for ($i = 0; $i -lt 4; $i++) { Send '{TAB}'; Rec "S10 Tab $($i+1)" }
Send '{RIGHT}'; Rec 'S10 Right on segmented'; Send '{LEFT}'; Rec 'S10 Left'
Find 'Review plan'; Find 'Use left endpoint in right'; Find 'Read-only mode. Switch in Settings to plan changes.'
$a.proc | Stop-Process; Start-Sleep 1

"##### Part B: Standard mode, plan and apply sheet"
$a = Begin @{ AMS_GALLERY_ROUTE='settings'; AMS_GALLERY_SCHEME='dark' }
TabTo 'RadioButton \| Read-only' 5 | Out-Null; Send '{RIGHT}'; Rec 'S11a Settings mode Right'; Find 'Standard mode'
TabTo 'ListItem \| Coverage$' 40 | Out-Null; Send '~' 600
TabTo 'ListItem \| collision, Copilot CLI' 10 | Out-Null; Send '{DOWN}{DOWN}'; Rec 'S11b grid cell'; Send '~' 600; Rec 'S11c Compare'
TabTo 'Review plan' 10 | Out-Null; Rec 'S11d on Review plan'; Send '~' 600; Rec 'S11e Enter on Review plan'
TabTo 'CheckBox \| Target Kiro' 5 | Out-Null; Send ' '; Rec 'S12 Space on target checkbox'; Send ' '; Rec 'S12 Space again'
Send '{TAB}'; Rec 'S12 Tab to combo'; Send '%{DOWN}' 400; Rec 'S12 Alt+Down'; Send '{DOWN}' ; Rec 'S12 Down in popup'; Send '{ESC}' 300; Rec 'S12 Escape popup'
TabTo 'Continue to final review' 10 | Out-Null; Rec 'S13 on Continue'; Send '~' 600; Rec 'S13 Enter on Continue'
Find 'Review before writing'
for ($i = 0; $i -lt 8; $i++) { Send '{TAB}'; Rec "S14 Tab $($i+1)" }
for ($i = 0; $i -lt 8; $i++) { Send '+{TAB}'; Rec "S14 Shift+Tab $($i+1)" }
Find 'Apply to 2 targets'; Find 'Confirm the targets to enable Apply.'
TabTo 'CheckBox \| I reviewed' 10 | Out-Null; Send ' '; Rec 'S15 Space ack 1'; Send '{TAB}'; Send ' '; Rec 'S15 Space ack 2'; Find 'Apply to 2 targets'
Send '{ESC}' 600; Rec 'S16 Escape before Apply'; Find 'Review before writing'
TabTo 'Continue to final review' 40 | Out-Null; Send '~' 600; Rec 'S17 sheet reopened'
TabTo 'CheckBox \| I reviewed' 10 | Out-Null; Send ' '; Send '{TAB}'; Send ' '; TabTo 'Button \| Apply to 2 targets' 6 | Out-Null; Rec 'S17 on Apply'
Send '~' 600; Rec 'S17 Enter on Apply'; Find 'Writing, do not close the app'
Send '{ESC}' 600; Rec 'S17 Escape while applying'; Find 'Writing, do not close the app'; Find 'Close'
$a.proc | Stop-Process; Start-Sleep 1

"##### Part C: apply sheet done phase and restore"
$a = Begin @{ AMS_GALLERY_ROUTE='compare'; AMS_GALLERY_SHEET='apply'; AMS_GALLERY_PHASE='2' }
Rec 'S18 start'; TabTo 'Button \| Review restore' 15 | Out-Null; Rec 'S18 on Review restore'; Send '~' 600; Rec 'S18 Enter'
Find 'Restore snapshot'; TabTo 'Restore snapshot' 15 | Out-Null; Rec 'S18 reach Restore snapshot'
$a.proc | Stop-Process; Start-Sleep 1

"##### Part D: Activity, Raw Config, Skills, Instructions"
$a = Begin @{ AMS_GALLERY_ROUTE='activity' }
TabTo 'ListItem \| op-' 10 | Out-Null; Rec 'S19 list'; Send '{DOWN}'; Rec 'S19 Down'; Send '{DOWN}'; Rec 'S19 Down'; Send '~'; Rec 'S19 Enter'
Send '{TAB}'; Rec 'S19 Tab'; Find 'Review restore'
$a.proc | Stop-Process; Start-Sleep 1
$a = Begin @{ AMS_GALLERY_ROUTE='raw' }
TabTo 'Edit \| Raw configuration text' 10 | Out-Null; Rec 'S20 in editor'; Send '{TAB}'; Rec 'S20 Tab out of editor'; Send '+{TAB}'; Rec 'S20 Shift+Tab back'; Send '+{TAB}'; Rec 'S20 Shift+Tab out'
$a.proc | Stop-Process; Start-Sleep 1
$a = Begin @{ AMS_GALLERY_ROUTE='skills' }
Find 'Install to 1 client'; TabTo 'telemetry' 15 | Out-Null; Send ' '; Rec 'S21 Space on telemetry'; Find 'Install to 1 client'
$a.proc | Stop-Process; Start-Sleep 1
$a = Begin @{ AMS_GALLERY_ROUTE='instructions' }
"S22 buttons on Instructions:"; $all = $script:win.FindAll([Windows.Automation.TreeScope]::Descendants, (New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::IsKeyboardFocusableProperty, $true)))
foreach ($e in $all) { "   " + $e.Current.ControlType.ProgrammaticName.Replace('ControlType.','') + " | " + $e.Current.Name }
$a.proc | Stop-Process
