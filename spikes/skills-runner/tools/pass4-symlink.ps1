# Item 3: symlink mode of skills 1.11.0 on a host where links cannot be created.
# The reference host has Developer Mode on, so real denial is not available; tools/symlink-shim.cjs (node --require) makes
# fs.symlink fail with the EPERM libuv returns. Modes: off (no shim), file (symbolic links denied, junctions allowed),
# all (every link denied).
. "$PSScriptRoot\pass4-lib.ps1"
$shim = (Join-Path $PSScriptRoot 'symlink-shim.cjs').Replace('\','/')

Write-Output "Host: Developer Mode flag = $((Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock' -ErrorAction SilentlyContinue).AllowDevelopmentWithoutDevLicense)"
$probe = New-Sandbox 'probe'
Set-Content "$($probe.Work)\t.txt" 'x'
try { New-Item -ItemType SymbolicLink -Path "$($probe.Work)\file-link.txt" -Target "$($probe.Work)\t.txt" -ErrorAction Stop | Out-Null; Write-Output 'file symbolic link by this user: created' } catch { Write-Output "file symbolic link by this user: failed ($($_.Exception.Message))" }
try { New-Item -ItemType Junction -Path "$($probe.Work)\dir-junction" -Target $probe.Src -ErrorAction Stop | Out-Null; Write-Output 'directory junction by this user: created' } catch { Write-Output "directory junction: failed ($($_.Exception.Message))" }
RemoveSandbox $probe

function LinkInfo($sb, $root) {
    Get-ChildItem $root -Recurse -Force -ErrorAction SilentlyContinue | Where-Object { $_.Attributes -band [IO.FileAttributes]::ReparsePoint } | ForEach-Object {
        "{0}  type={1}  target={2}" -f $_.FullName.Substring($root.Length).TrimStart('\'), $_.LinkType, (Redact $sb (($_.Target | ForEach-Object { $_ }) -join ','))
    }
}

function Case($label, $shimMode, [string[]]$extra, [string]$scope = '-g') {
    $sb = New-Sandbox 'sl'
    $pkg = "$($sb.Src)\pkg"; WriteSkill $pkg 'link-demo'; New-Item -ItemType Directory "$pkg\references" | Out-Null; Set-Content "$pkg\references\a.md" '# ref'
    $proj = "$($sb.Work)\proj"; New-Item -ItemType Directory $proj | Out-Null
    $slog = "$($sb.Root)\shim.log"
    $e = @{ NODE_OPTIONS = "--require=$shim"; AMS_SYMLINK_SHIM = $shimMode; AMS_SYMLINK_SHIM_LOG = $slog }
    $args1 = @('add', $pkg, $scope, '-y', '--json') + $extra
    Write-Output "##### $label (shim=$shimMode)"
    $r = Sk $sb $proj $args1 $e
    Show $sb $r "add $($extra -join ' ')"
    $base = if ($scope -eq '-g') { $sb.Home } else { $proj }
    Write-Output 'tree (L = reparse point):'; Tree $sb $base
    Write-Output 'links:'; LinkInfo $sb $base
    $lockFile = if ($scope -eq '-g') { "$($sb.Home)\.agents\.skill-lock.json" } else { "$proj\skills-lock.json" }
    if (Test-Path $lockFile) { Write-Output 'lock installMode:'; ((Get-Content $lockFile -Raw | ConvertFrom-Json).skills.PSObject.Properties | ForEach-Object { "$($_.Name): $($_.Value.installMode)" }) }
    if (Test-Path $slog) { Write-Output 'shim log:'; Get-Content $slog }
    Show $sb (Sk $sb $proj @('ls', $scope, '--json') $e) 'ls --json'
    $rm = Sk $sb $proj @('remove', 'link-demo', $scope, '-y') $e
    Show $sb $rm 'remove link-demo'
    Write-Output 'after remove:'; Tree $sb $base
    RemoveSandbox $sb
}

Case 'A. two agents, symlink mode, no shim' 'off' @('--symlink','--agent','claude-code','codex')
Case 'B. two agents, symlink mode, symbolic links denied (junctions allowed)' 'file' @('--symlink','--agent','claude-code','codex')
Case 'C. two agents, symlink mode, every link denied' 'all' @('--symlink','--agent','claude-code','codex')
Case 'D. default mode (no flag), two agents, every link denied' 'all' @('--agent','claude-code','codex')
Case 'E. project scope, symlink mode, every link denied' 'all' @('--symlink','--agent','claude-code','codex') '-p'
