# Item 1, second part: prune refusals (local edit, global scope, combined flags, a skill named on the command line)
# against a local git source, then a GitHub source (needs the network, run with -Network).
param([switch]$Network, [switch]$OnlyNetwork)
. "$PSScriptRoot\pass4-lib.ps1"

function NewUp($sb) {
    $up = "$($sb.Src)\up"; New-Item -ItemType Directory $up | Out-Null
    GitC $up @('init','-q','-b','main')
    WriteSkill "$up\skills\alpha" 'alpha'; WriteSkill "$up\skills\beta" 'beta'
    GitC $up @('add','-A'); GitC $up @('commit','-q','-m','v1')
    $up
}
function Upstream-V2($up) {
    Remove-Item -Recurse -Force "$up\skills\beta"; WriteSkill "$up\skills\gamma" 'gamma'
    GitC $up @('add','-A'); GitC $up @('commit','-q','-m','v2')
}
function Names($sb, $root) { (Get-ChildItem "$root" -Recurse -Directory -Force -ErrorAction SilentlyContinue | Where-Object { $_.FullName -match '\\skills\\[^\\]+$' } | ForEach-Object { $_.FullName.Substring($root.Length + 1) }) -join '; ' }
function LockNames($file) { if (Test-Path $file) { ((Get-Content $file -Raw | ConvertFrom-Json).skills.PSObject.Properties.Name) -join ', ' } else { '(no lock)' } }

if (-not $OnlyNetwork) {
# B: local edit of the installed copy blocks prune
$sb = New-Sandbox 'prB'; $up = NewUp $sb; $url = 'file:///' + $up.Replace('\','/'); $proj = "$($sb.Work)\proj"; mkdir $proj | Out-Null
$null = Sk $sb $proj @('add',$url,'-p','-y','--copy','--agent','codex','--skill','alpha','--skill','beta','--json')
Upstream-V2 $up
Add-Content "$proj\.agents\skills\beta\SKILL.md" 'LOCAL EDIT'
Show $sb (Sk $sb $proj @('update','-p','-y','--prune')) 'B: prune with a locally edited beta'
Write-Output ("B result: folders [{0}]; lock [{1}]" -f (Names $sb $proj), (LockNames "$proj\skills-lock.json"))
RemoveSandbox $sb

# B2: an extra file next to the installed copy blocks prune too
$sb = New-Sandbox 'prB2'; $up = NewUp $sb; $url = 'file:///' + $up.Replace('\','/'); $proj = "$($sb.Work)\proj"; mkdir $proj | Out-Null
$null = Sk $sb $proj @('add',$url,'-p','-y','--copy','--agent','codex','--skill','alpha','--skill','beta','--json')
Upstream-V2 $up
Set-Content "$proj\.agents\skills\beta\notes.txt" 'user notes'
Show $sb (Sk $sb $proj @('update','-p','-y','--prune')) 'B2: prune with an extra file in beta'
Write-Output ("B2 result: folders [{0}]; lock [{1}]" -f (Names $sb $proj), (LockNames "$proj\skills-lock.json"))
RemoveSandbox $sb

# C: global scope
$sb = New-Sandbox 'prC'; $up = NewUp $sb; $url = 'file:///' + $up.Replace('\','/'); $proj = "$($sb.Work)\proj"; mkdir $proj | Out-Null
$null = Sk $sb $proj @('add',$url,'-g','-y','--copy','--agent','codex','--skill','alpha','--skill','beta','--json')
Write-Output "C setup: global lock [$(LockNames "$($sb.Home)\.agents\.skill-lock.json")]"
Upstream-V2 $up
Show $sb (Sk $sb $proj @('update','-g','-y','--prune')) 'C: update -g --prune'
Write-Output ("C result after prune: folders [{0}]; lock [{1}]" -f (Names $sb "$($sb.Home)\.agents"), (LockNames "$($sb.Home)\.agents\.skill-lock.json"))
Show $sb (Sk $sb $proj @('update','-g','-y','--discover')) 'C: update -g --discover'
Write-Output ("C result after discover: folders [{0}]; lock [{1}]" -f (Names $sb $sb.Home), (LockNames "$($sb.Home)\.agents\.skill-lock.json"))
Write-Output "C tree:"; Tree $sb "$($sb.Home)"
RemoveSandbox $sb

# E: both flags together, with a skill named on the command line
$sb = New-Sandbox 'prE'; $up = NewUp $sb; $url = 'file:///' + $up.Replace('\','/'); $proj = "$($sb.Work)\proj"; mkdir $proj | Out-Null
$null = Sk $sb $proj @('add',$url,'-p','-y','--copy','--agent','codex','--skill','alpha','--skill','beta','--json')
Upstream-V2 $up
Show $sb (Sk $sb $proj @('update','alpha','-p','-y','--prune')) 'E1: update alpha --prune (beta is not named)'
Write-Output ("E1 result: folders [{0}]; lock [{1}]" -f (Names $sb $proj), (LockNames "$proj\skills-lock.json"))
Show $sb (Sk $sb $proj @('update','-p','-y','--prune','--discover')) 'E2: update --prune --discover'
Write-Output ("E2 result: folders [{0}]; lock [{1}]" -f (Names $sb $proj), (LockNames "$proj\skills-lock.json"))
Show $sb (Sk $sb $proj @('check')) 'E3: check afterwards'
RemoveSandbox $sb

}
if (-not $Network -and -not $OnlyNetwork) { return }

# D: GitHub source, with a logging proxy to record the hosts
$sb = New-Sandbox 'prD'; $proj = "$($sb.Work)\proj"; mkdir $proj | Out-Null
$logf = "$($sb.Root)\net.log"
$pp = Start-Process node -ArgumentList @("`"$PSScriptRoot\connlog.mjs`"", "`"$logf`"") -PassThru -NoNewWindow -RedirectStandardOutput "$($sb.Root)\proxy.out"
Start-Sleep -Milliseconds 800
$proxyPort = (Select-String -Path "$($sb.Root)\proxy.out" -Pattern 'LISTEN (\d+)').Matches[0].Groups[1].Value
$px = @{ HTTPS_PROXY = "http://127.0.0.1:$proxyPort"; HTTP_PROXY = "http://127.0.0.1:$proxyPort"; NODE_USE_ENV_PROXY = '1' }
$repo = 'vercel-labs/agent-skills'
Show $sb (Sk $sb $proj @('add',$repo,'-p','-y','--copy','--agent','codex','--skill','web-design-guidelines','--json') $px) 'D1: add one skill of a GitHub repository (project scope)'
Write-Output "D1 lock:"; Get-Content "$proj\skills-lock.json" -Raw
Show $sb (Sk $sb $proj @('update','-p','-y') $px) 'D2: update -p -y (new skills exist upstream)'
$beforeFiles = (Get-ChildItem $proj -Recurse -File -Force).Count
Show $sb (Sk $sb $proj @('update','-p','-y','--discover') $px) 'D3: update -p -y --discover'
$afterFiles = (Get-ChildItem $proj -Recurse -File -Force).Count
Write-Output ("D3 files before {0}, after {1}; folders [{2}]; lock [{3}]" -f $beforeFiles, $afterFiles, (Names $sb $proj), (LockNames "$proj\skills-lock.json"))
# D4: tampered entry: the skill path does not exist upstream, the recorded commit is real
$lockPath = "$proj\skills-lock.json"; $lock = Get-Content $lockPath -Raw | ConvertFrom-Json
$wd = $lock.skills.'web-design-guidelines'
$ghost = $wd.PSObject.Copy(); $ghost.skillPath = 'skills/ghost-skill/SKILL.md'; $ghost.computedHash = ('0' * 64)
$lock.skills | Add-Member -NotePropertyName 'ghost-skill' -NotePropertyValue $ghost
$lock | ConvertTo-Json -Depth 6 | Set-Content $lockPath
Copy-Item "$proj\.agents\skills\web-design-guidelines" "$proj\.agents\skills\ghost-skill" -Recurse
Show $sb (Sk $sb $proj @('update','-p','-y','--prune') $px) 'D4: update --prune with a ghost-skill lock entry (path absent upstream, hash not verifiable)'
Write-Output ("D4 result: folders [{0}]; lock [{1}]" -f (Names $sb $proj), (LockNames $lockPath))
Show $sb (Sk $sb $proj @('update','-g','-y','--discover') $px) 'D5: update -g --discover with no global skills'
# D6 to D8: the same repository in global scope
$null = Sk $sb $proj @('add',$repo,'-g','-y','--copy','--agent','codex','--skill','web-design-guidelines','--json') $px
$gl = "$($sb.Home)\.agents\.skill-lock.json"
Write-Output "D6 global lock after add:"; Redact $sb (Get-Content $gl -Raw)
Show $sb (Sk $sb $proj @('update','-g','-y','--discover') $px) 'D7: update -g -y --discover'
Write-Output ("D7 result: folders [{0}]; lock [{1}]" -f (Names $sb "$($sb.Home)\.agents"), (LockNames $gl))
$gj = Get-Content $gl -Raw | ConvertFrom-Json
$gg = $gj.skills.'web-design-guidelines'.PSObject.Copy(); $gg.skillPath = 'skills/ghost-skill/SKILL.md'
$gj.skills | Add-Member -NotePropertyName 'ghost-skill' -NotePropertyValue $gg
$gj | ConvertTo-Json -Depth 6 | Set-Content $gl
Copy-Item "$($sb.Home)\.agents\skills\web-design-guidelines" "$($sb.Home)\.agents\skills\ghost-skill" -Recurse
Show $sb (Sk $sb $proj @('update','-g','-y','--prune') $px) 'D8: update -g -y --prune with a ghost-skill entry'
Write-Output ("D8 result: folders [{0}]; lock [{1}]" -f (Names $sb "$($sb.Home)\.agents"), (LockNames $gl))
Stop-Process -Id $pp.Id -Force -ErrorAction SilentlyContinue
Write-Output '--- hosts contacted (all of D1 to D8)'
Get-Content $logf | ForEach-Object { ($_ -replace ' up=\d+ down=\d+','') } | Group-Object | Sort-Object Name | ForEach-Object { "{0} x{1}" -f $_.Name, $_.Count }
RemoveSandbox $sb
