# Shows `cargo xtask fixtures` failing on planted faults in a temporary copy of the fixtures.
# Usage (from spikes/toolchain-skeleton): pwsh scripts/fixtures-fault-demo.ps1
# The real fixtures folder is only read. Secret samples are assembled here at run time.
$ErrorActionPreference = 'Stop'
$top = (git -C $PSScriptRoot rev-parse --show-toplevel).Trim()
$repoFixtures = (Resolve-Path (Join-Path $top 'fixtures')).Path
$tmp = Join-Path $env:TEMP ("ams-fixtures-demo-" + [guid]::NewGuid().ToString('N').Substring(0, 8))
Copy-Item -Recurse $repoFixtures $tmp
try {
    function Run([string]$title) {
        Write-Host "--- $title"
        cargo run -q -p xtask -- fixtures --root $tmp 2>&1 | ForEach-Object { "$_" }
        Write-Host "exit code: $LASTEXITCODE"
    }
    Run 'clean copy (expect exit 0)'

    $codex = Join-Path $tmp 'clients\codex\mcp\cases\empty\codex-home\config.toml'
    $kiro = Join-Path $tmp 'clients\kiro\mcp\cases\empty\kiro-home\settings\mcp.json'
    $bearer = 'Authori' + 'zation = "Bear' + 'er ' + ('9f8e7d6c' * 3) + '"'
    $key = '-----BEGIN RSA ' + 'PRIVATE KEY-----'
    $conn = 'url = "postgres://admin:' + 'hunter22@db.internal/app"'
    $path = 'home = "C:\Us' + 'ers\jdoe\.codex"'
    $token = 'token = "gh' + 'p_0123456789abcdefghijklmnopqrstuvwxyz"'
    Add-Content $codex ($bearer, $key, $conn, $path, $token)
    Run 'planted secrets in one config file (expect exit 1, five rules, no values printed)'
    Copy-Item (Join-Path $repoFixtures 'clients\codex\mcp\cases\empty\codex-home\config.toml') $codex -Force

    Remove-Item (Join-Path $tmp 'clients\kilo\skill\manifest.json')
    New-Item -ItemType Directory (Join-Path $tmp 'clients\codex\mcp\cases\not-in-manifest') | Out-Null
    Set-Content (Join-Path $tmp 'clients\codex\mcp\cases\not-in-manifest\a.toml') 'a = 1'
    Set-Content (Join-Path $tmp 'clients\kiro\mcp\cases\empty\kiro-home\settings\extra.json') '{}'
    Set-Content $kiro '{ broken'
    Run 'structure faults: missing manifest, unlisted case directory, unlisted file, unparseable file marked valid (expect exit 1)'
}
finally {
    Remove-Item -Recurse -Force $tmp
}
