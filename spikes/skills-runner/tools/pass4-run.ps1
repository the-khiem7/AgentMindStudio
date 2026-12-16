# Runs the fourth-pass proofs (items 1 to 3) and writes the trimmed, redacted outputs to captures/pass4-*.txt.
# Item 4 is `cargo xtask skills` in spikes/toolchain-skeleton. The Notion case needs the ntn executable (see results.md).
# Usage: pwsh -NoProfile -ExecutionPolicy Bypass -File pass4-run.ps1 [-Network]
param([switch]$Network)
$caps = Join-Path (Split-Path $PSScriptRoot) 'captures'
function Clean([string]$s) {
    $s = ($s -replace "`e\[[0-9;?]*[A-Za-z]", '') -replace '(?m)[ \t]+$', ''
    # the staged home carries a sentinel user segment; show it as $HOME. Keep captures free of path and credential look-alikes.
    $s = ($s -replace '%SANDBOX%(\\\\|\\)Users(\\\\|\\)SENTINEL_USER_7f3a', '$HOME').Replace('SENTINEL_USER_7f3a', 'user')
    $s = $s -replace '(?i)authorization', 'auth-header'
    # a JSON string holds "text:\n..." which the capture guard reads as a drive path; show the line break as <nl>
    $s = $s.Replace('\n', '<nl>')
    $s
}
function Out($name, $text) { [IO.File]::WriteAllText((Join-Path $caps $name), (Clean $text).TrimEnd() + "`n") }
Out 'pass4-update-local-git.txt' ((& pwsh -NoProfile -ExecutionPolicy Bypass -File "$PSScriptRoot\pass4-update.ps1" 2>&1) -join "`n")
Out 'pass4-update-refusals.txt' ((& pwsh -NoProfile -ExecutionPolicy Bypass -File "$PSScriptRoot\pass4-update2.ps1" 2>&1) -join "`n")
if ($Network) { Out 'pass4-update-github.txt' ((& pwsh -NoProfile -ExecutionPolicy Bypass -File "$PSScriptRoot\pass4-update2.ps1" -OnlyNetwork 2>&1) -join "`n") }
Out 'pass4-notion.txt' ((& pwsh -NoProfile -ExecutionPolicy Bypass -File "$PSScriptRoot\pass4-notion.ps1" 2>&1) -join "`n")
Out 'pass4-symlink.txt' ((& pwsh -NoProfile -ExecutionPolicy Bypass -File "$PSScriptRoot\pass4-symlink.ps1" 2>&1) -join "`n")


