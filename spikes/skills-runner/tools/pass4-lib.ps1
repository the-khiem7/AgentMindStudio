# Helpers for the fourth-pass proofs (update --prune / --discover, Notion, symlink mode).
# Everything runs against a sandbox profile under %TEMP%; the real profile is never touched.
# Usage: . .\pass4-lib.ps1 ; $sb = New-Sandbox 'prune' ; Sk $sb $sb.Work @('ls','--json')

$script:RealTemp = (Get-Item $env:TEMP).FullName
$script:Runner = if ($env:GT08_RUNNER) { $env:GT08_RUNNER } else { Join-Path $script:RealTemp 'ams-gt08-runner' }
$script:Cli = Join-Path $script:Runner 'node_modules\skills\bin\cli.mjs'

function New-Sandbox([string]$label) {
    $root = Join-Path $script:RealTemp ("ams-p4-{0}-{1}" -f $label, (Get-Date -Format 'HHmmssfff'))
    $sb = [ordered]@{ Root = $root; Home = "$root\Users\SENTINEL_USER_7f3a"; AppData = "$root\appdata"; Local = "$root\localappdata"; Tmp = "$root\tmp"; Work = "$root\work"; Src = "$root\src" }
    foreach ($k in 'Home','AppData','Local','Tmp','Work','Src') { New-Item -ItemType Directory -Force $sb[$k] | Out-Null }
    [pscustomobject]$sb
}

# Runs the pinned CLI with a cleared environment. Returns exit code, stdout, stderr, milliseconds.
function Sk($sb, [string]$cwd, [string[]]$cliArgs, [hashtable]$extraEnv = @{}, [int]$timeoutSec = 90) {
    $node = (Get-Command node).Source
    $git = Split-Path (Get-Command git).Source
    $sysroot = $env:SystemRoot
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $node
    $psi.WorkingDirectory = $cwd
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true
    $psi.CreateNoWindow = $true
    $psi.ArgumentList.Add($script:Cli)
    foreach ($a in $cliArgs) { $psi.ArgumentList.Add($a) }
    $psi.Environment.Clear()
    $e = @{ SystemRoot = $sysroot; PATH = "$(Split-Path $node);$git;$sysroot\System32"; PATHEXT = '.COM;.EXE;.BAT;.CMD';
            USERPROFILE = $sb.Home; HOME = $sb.Home; APPDATA = $sb.AppData; LOCALAPPDATA = $sb.Local; TEMP = $sb.Tmp; TMP = $sb.Tmp;
            DISABLE_TELEMETRY = '1'; NO_COLOR = '1'; GIT_TERMINAL_PROMPT = '0'; GIT_CONFIG_NOSYSTEM = '1'; GCM_INTERACTIVE = 'never' }
    foreach ($k in $extraEnv.Keys) { $e[$k] = $extraEnv[$k] }
    foreach ($k in $e.Keys) { $psi.Environment[$k] = $e[$k] }
    $sw = [Diagnostics.Stopwatch]::StartNew()
    $p = [Diagnostics.Process]::Start($psi)
    $o = $p.StandardOutput.ReadToEndAsync(); $er = $p.StandardError.ReadToEndAsync()
    if (-not $p.WaitForExit($timeoutSec * 1000)) { & taskkill /PID $p.Id /T /F | Out-Null; $code = -999 } else { $code = $p.ExitCode }
    [pscustomobject]@{ Code = $code; Out = $o.Result; Err = $er.Result; Ms = $sw.ElapsedMilliseconds }
}

# Redacts the sandbox root so results carry no absolute local path.
function Redact($sb, [string]$text) {
    if (-not $text) { return '' }
    $t = $text.Replace($sb.Root.Replace('\','\\'), '%SANDBOX%').Replace($sb.Root, '%SANDBOX%').Replace($sb.Root.Replace('\','/'), '%SANDBOX%')
    $t = $t.Replace($script:RealTemp, '%TEMP%').Replace($env:TEMP, '%TEMP%')
    $t
}

function Show($sb, $r, [string]$label) {
    Write-Output ("--- {0}: exit {1}, {2} ms" -f $label, $r.Code, $r.Ms)
    if ($r.Out.Trim()) { Write-Output (Redact $sb $r.Out).TrimEnd() }
    if ($r.Err.Trim()) { Write-Output '[stderr]'; Write-Output (Redact $sb $r.Err).TrimEnd() }
}

function GitC([string]$dir, [string[]]$a) {
    & git -c user.name=t -c user.email=t@example.invalid -c commit.gpgsign=false -c core.autocrlf=false -C $dir @a 2>&1 | Out-Null
}

function WriteSkill([string]$dir, [string]$name, [string]$body = 'Use this skill to summarize notes.') {
    New-Item -ItemType Directory -Force $dir | Out-Null
    [IO.File]::WriteAllText("$dir\SKILL.md", "---`nname: $name`ndescription: Synthetic skill $name.`n---`n$body`n")
}

# Lists every file under a root as relative path + length, sorted (a stable tree listing).
function Tree($sb, [string]$root) {
    if (-not (Test-Path $root)) { return @('(missing)') }
    Get-ChildItem $root -Recurse -Force | Sort-Object FullName | ForEach-Object {
        $rel = $_.FullName.Substring($root.Length).TrimStart('\')
        $kind = if ($_.Attributes -band [IO.FileAttributes]::ReparsePoint) { 'LINK' } elseif ($_.PSIsContainer) { 'dir' } else { "file $($_.Length)" }
        "$rel [$kind]"
    }
}

function RemoveSandbox($sb) {
    if ($sb.Root.StartsWith($script:RealTemp) -and (Test-Path $sb.Root)) {
        # remove links first so a junction/symlink cannot lead the delete outside
        Get-ChildItem $sb.Root -Recurse -Force -ErrorAction SilentlyContinue | Where-Object { $_.Attributes -band [IO.FileAttributes]::ReparsePoint } | ForEach-Object { cmd /c rmdir "`"$($_.FullName)`"" 2>$null; if (Test-Path $_.FullName) { Remove-Item $_.FullName -Force -ErrorAction SilentlyContinue } }
        Remove-Item $sb.Root -Recurse -Force -ErrorAction SilentlyContinue
    }
}
