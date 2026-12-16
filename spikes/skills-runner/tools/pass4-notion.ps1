# Item 2: Notion sources in skills 1.11.0. The runner shells out to the Notion CLI (`ntn`) and downloads the directory URL
# that `ntn api` returns. Cases: no ntn on PATH, ntn without credentials, and the real ntn 0.23.38 against a local mock of
# the Notion API (synthetic token, keyring off, loopback only). No request reaches Notion.
# Needs the ntn executable extracted from the npm tarball into $NtnBin (see results.md); the real profile is not read.
param([string]$NtnBin = (Join-Path (Get-Item $env:TEMP).FullName 'ams-p4-ntn\bin'))
. "$PSScriptRoot\pass4-lib.ps1"

$pageUrl = 'https://www.notion.so/Demo-Skill-11111111222233334444555555555555'
$sysPath = { param($sb) "$(Split-Path (Get-Command node).Source);$(Split-Path (Get-Command git).Source);$env:SystemRoot\System32" }
function Names($root) { (Get-ChildItem $root -Directory -Force -ErrorAction SilentlyContinue | ForEach-Object Name) -join ', ' }

# N1, N2: no ntn on the PATH
$sb = New-Sandbox 'nt1'
Show $sb (Sk $sb $sb.Work @('add',$pageUrl,'-g','-y','--copy','--agent','codex','--json')) 'N1: add <notion page URL>, ntn absent'
Show $sb (Sk $sb $sb.Work @('add','notion','-g','-y','--copy','--agent','codex','--json')) 'N2: add notion (packs), ntn absent'
Write-Output "files after N1/N2:"; Tree $sb $sb.Home
RemoveSandbox $sb

# N3: real ntn, no credentials (keyring off so the OS credential store is not read)
$sb = New-Sandbox 'nt3'
$pathWithNtn = (& $sysPath $sb) + ";$NtnBin"
$envNoAuth = @{ PATH = $pathWithNtn; NOTION_KEYRING = '0' }
Show $sb (Sk $sb $sb.Work @('add',$pageUrl,'-g','-y','--copy','--agent','codex','--json') $envNoAuth) 'N3: add <notion page URL>, ntn present, not logged in'
Write-Output "files after N3:"; Tree $sb $sb.Home
RemoveSandbox $sb

# N4 to N8: ntn against the local mock
foreach ($mode in 'skill','hook') {
    $sb = New-Sandbox "nt4$mode"
    $portf = "$($sb.Root)\mock.addr"; $logf = "$($sb.Root)\mock.log"
    $mp = Start-Process node -ArgumentList @("`"$PSScriptRoot\notionmock.mjs`"", "`"$portf`"", "`"$logf`"", $mode) -PassThru -NoNewWindow
    for ($i = 0; $i -lt 40 -and -not (Test-Path $portf); $i++) { Start-Sleep -Milliseconds 100 }
    $mockPort = (Get-Content $portf).Trim()
    $e = @{ PATH = $pathWithNtn; NOTION_KEYRING = '0'; NOTION_API_TOKEN = 'synthetic-token-not-a-secret'; NOTION_API_BASE_URL = "http://127.0.0.1:$mockPort"; NOTION_BASE_URL = "http://127.0.0.1:$mockPort"; NOTION_WORKSPACE_ID = 'ws-mock'; SKILLS_DEBUG = '1' }
    Write-Output "##### mock mode: $mode"
    Show $sb (Sk $sb $sb.Work @('add',$pageUrl,'-g','-y','--copy','--agent','codex','--json') $e) "N4($mode): add <notion page URL> through ntn and the mock"
    Write-Output "tree:"; Tree $sb $sb.Home
    $lock = "$($sb.Home)\.agents\.skill-lock.json"
    if (Test-Path $lock) { Write-Output 'lock:'; Redact $sb (Get-Content $lock -Raw) }
    Show $sb (Sk $sb $sb.Work @('ls','-g','--json') $e) "N5($mode): ls -g --json"
    Show $sb (Sk $sb $sb.Work @('check') $e) "N6($mode): check"
    Show $sb (Sk $sb $sb.Work @('update','-g','-y') $e) "N7($mode): update -g -y (page unchanged)"
    Set-Content "$portf.v2" 'changed'
    Show $sb (Sk $sb $sb.Work @('check') $e) "N7b($mode): check after the page changed"
    Show $sb (Sk $sb $sb.Work @('update','-g','-y') $e) "N7c($mode): update -g -y after the page changed"
    Write-Output 'tree after update:'; Tree $sb $sb.Home; Get-Content "$($sb.Home)\.agents\skills\notion-demo\SKILL.md"
    Remove-Item "$portf.v2"
    $sb1 = $sb
    $sb = New-Sandbox "nt8$mode"
    Show $sb (Sk $sb $sb.Work @('add','notion','--list') $e) "N8($mode): add notion --list"
    Show $sb (Sk $sb $sb.Work @('add','notion','-g','-y','--copy','--agent','codex','--json') $e) "N9($mode): add notion (all packs)"
    Write-Output "tree:"; Tree $sb $sb.Home
    $lock = "$($sb.Home)\.agents\.skill-lock.json"
    if (Test-Path $lock) { Write-Output 'lock:'; Redact $sb (Get-Content $lock -Raw) }
    Show $sb (Sk $sb $sb.Work @('update','-g','-y') $e) "N10($mode): update -g -y after a pack install"
    Stop-Process -Id $mp.Id -Force -ErrorAction SilentlyContinue
    Write-Output "--- mock log ($mode)"; Get-Content $logf
    RemoveSandbox $sb; RemoveSandbox $sb1
}
