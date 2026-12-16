# Item 1: update --prune and update --discover against a local git source (file:// URL), project and global scope.
. "$PSScriptRoot\pass4-lib.ps1"
$sb = New-Sandbox 'upd'
$up = "$($sb.Src)\up"
New-Item -ItemType Directory $up | Out-Null
GitC $up @('init','-q','-b','main')
WriteSkill "$up\skills\alpha" 'alpha'
WriteSkill "$up\skills\beta" 'beta'
GitC $up @('add','-A'); GitC $up @('commit','-q','-m','v1')
$url = 'file:///' + $up.Replace('\','/')
$proj = "$($sb.Work)\proj"; New-Item -ItemType Directory $proj | Out-Null

function Snap($label) {
    Write-Output "=== tree after $label (project)"
    Tree $sb $proj
    $lock = "$proj\skills-lock.json"
    if (Test-Path $lock) { Write-Output "--- skills-lock.json"; Get-Content $lock -Raw | % { Redact $sb $_ } }
}

$r = Sk $sb $proj @('add', $url, '-p', '-y', '--copy', '--agent', 'codex', '--skill', 'alpha', '--skill', 'beta', '--json')
Show $sb $r 'add (project, local git url)'
Snap 'add'

# upstream: delete beta, add gamma, edit alpha
Remove-Item -Recurse -Force "$up\skills\beta"
WriteSkill "$up\skills\gamma" 'gamma'
GitC $up @('add','-A'); GitC $up @('commit','-q','-m','v2: drop beta, add gamma')

Show $sb (Sk $sb $proj @('update','-p','-y')) 'update -p -y (plain, beta deleted upstream, gamma new)'
Snap 'plain update'
Show $sb (Sk $sb $proj @('update','-p','-y','--discover')) 'update -p -y --discover'
Snap 'discover'
Show $sb (Sk $sb $proj @('update','-p','-y','--prune')) 'update -p -y --prune'
Snap 'prune'
