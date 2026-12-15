. "$PSScriptRoot\walk-lib.ps1"
function Find($name) { $c = New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::NameProperty, $name); $e = $script:win.FindFirst([Windows.Automation.TreeScope]::Descendants, $c); if ($e) { "   [tree] '{0}' {1} enabled={2}" -f $name, $e.Current.ControlType.ProgrammaticName.Replace('ControlType.',''), $e.Current.IsEnabled } else { "   [tree] '$name' absent" } }
function Begin($envs) { $a = Start-Ams $envs; $script:win = $a.win; return $a }
"##### S17 Apply then Escape and Tab"
$a = Begin @{ AMS_GALLERY_ROUTE='plan'; AMS_GALLERY_MODE='standard' }
TabTo 'Continue to final review' 12 | Out-Null; Send '~' 600; Rec 'S17 sheet open'
TabTo 'CheckBox \| I reviewed' 8 | Out-Null; Send ' '; Send '{TAB}'; Send ' '
Send '{TAB}'; Send '{TAB}'; Rec 'S17 on Apply'; Send '~' 700; Rec 'S17 Enter on Apply'; Find 'Writing, do not close the app'
Send '{ESC}' 600; Rec 'S17 Escape while applying'; Find 'Writing, do not close the app'
Send '{TAB}'; Rec 'S17 Tab while applying'; Send '+{TAB}'; Rec 'S17 Shift+Tab while applying'
$a.proc | Stop-Process; Start-Sleep 1
"##### S18 restore sheet from Activity"
$a = Begin @{ AMS_GALLERY_ROUTE='activity'; AMS_GALLERY_MODE='standard' }
TabTo 'Button \| Review restore' 10 | Out-Null; Send '~' 700; Rec 'S18 Enter on Review restore'
for ($i = 0; $i -lt 4; $i++) { Send '{TAB}'; Rec "S18 Tab $($i+1)" }
Send '+{TAB}'; Rec 'S18 Shift+Tab'; Send '{ESC}' 600; Rec 'S18 Escape'; Find 'Restore op-0007'
$a.proc | Stop-Process; Start-Sleep 1
"##### P5.4 confirm sheet from Compare (link scenario)"
$a = Begin @{ AMS_GALLERY_ROUTE='plan' }
$a.proc | Stop-Process
