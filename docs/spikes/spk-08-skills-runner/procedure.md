# SPK-8 isolated procedure for the skills runner

Purpose: repeat the compatibility checks for a pinned `skills` version without touching the real profile. Every step ran on the reference host on 2026-12-15 against version 1.11.0 (PowerShell, Node 24.13.1). The Rust version of the child launch ran on 2026-12-15 (section 7 below).

Rules: never run an install, update, remove, init or sync command outside the staging environment below. `--help` and `--version` are safe in 1.11.0 but do not rely on that for another version: run them in staging too. Never print or keep real paths from runner output.

## 1. Create the staging folder

```powershell
$sb = Join-Path $env:TEMP ("ams-spk8-" + (Get-Date -Format yyyyMMddHHmmss))
foreach ($d in 'home','appdata','localappdata','tmp','work','cache','runner','src') { New-Item -ItemType Directory "$sb\$d" -Force | Out-Null }
```

## 2. Launch helper (argument array, cleared environment)

```powershell
function Invoke-Skills {
  param([string[]]$CliArgs, [int]$TimeoutSec = 90)
  $node = 'C:\Program Files\nodejs\node.exe'
  $cli  = "$sb\runner\node_modules\skills\bin\cli.mjs"
  $psi = New-Object Diagnostics.ProcessStartInfo
  $psi.FileName = $node
  [void]$psi.ArgumentList.Add($cli); foreach ($a in $CliArgs) { [void]$psi.ArgumentList.Add($a) }
  $psi.WorkingDirectory = "$sb\work"
  $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true; $psi.UseShellExecute = $false
  $e = $psi.Environment; $e.Clear()
  $e['SystemRoot'] = $env:SystemRoot
  $e['PATH'] = "C:\Program Files\nodejs;C:\Program Files\Git\cmd;$env:SystemRoot\System32"
  $e['PATHEXT'] = '.COM;.EXE;.BAT;.CMD'
  $e['USERPROFILE'] = "$sb\home"; $e['HOME'] = "$sb\home"
  $e['APPDATA'] = "$sb\appdata"; $e['LOCALAPPDATA'] = "$sb\localappdata"
  $e['TEMP'] = "$sb\tmp"; $e['TMP'] = "$sb\tmp"
  $e['npm_config_cache'] = "$sb\cache"
  $e['DISABLE_TELEMETRY'] = '1'; $e['NO_COLOR'] = '1'; $e['GIT_TERMINAL_PROMPT'] = '0'
  $sw = [Diagnostics.Stopwatch]::StartNew()
  $p = [Diagnostics.Process]::Start($psi)
  $so = $p.StandardOutput.ReadToEndAsync(); $se = $p.StandardError.ReadToEndAsync()
  if (-not $p.WaitForExit($TimeoutSec * 1000)) { $p.Kill($true); $code = 'TIMEOUT' } else { $code = $p.ExitCode }
  $sw.Stop()
  [pscustomobject]@{ Exit = $code; Ms = $sw.ElapsedMilliseconds; Out = $so.Result; Err = $se.Result }
}
```

## 3. Install the pinned package into the staging runner folder (not into the real npm cache)

```powershell
$env:npm_config_cache = "$sb\cache"; $env:USERPROFILE = "$sb\home"; $env:APPDATA = "$sb\appdata"; $env:LOCALAPPDATA = "$sb\localappdata"
& 'C:\Program Files\nodejs\node.exe' 'C:\Program Files\nodejs\node_modules\npm\bin\npm-cli.js' install --prefix "$sb\runner" skills@1.11.0 --ignore-scripts --no-audit --no-fund
```

Run this in a throwaway shell (it changes environment variables of that shell). Expected: "added 4 packages". Then check the installed version string equals the pin.

## 4. Checks (record exit code, milliseconds, output shape for each)

```powershell
Invoke-Skills @('--version')                         # expect exit 0, stdout 1.11.0
Invoke-Skills @('update','--help')                   # expect exit 0, global help, and no file under $sb\home
Invoke-Skills @('init','--help')                     # expect exit 0, global help, and no file under $sb\work
Invoke-Skills @('frobnicate')                        # expect exit 1, text with SKILLS_UNKNOWN_COMMAND
Invoke-Skills @('ls','-g','--json')                  # expect exit 0, stdout []
```

Local source (create a synthetic skill first):

```powershell
New-Item -ItemType Directory "$sb\src\demo-skill" -Force | Out-Null
"---`nname: demo-skill`ndescription: Synthetic skill for runner checks.`n---`nDo nothing.`n" | Set-Content "$sb\src\demo-skill\SKILL.md"
Invoke-Skills @('add',"$sb\src",'--list')                                                    # exit 0, text
Invoke-Skills @('add',"$sb\src",'-g','-y','--json','--copy','--agent','codex','--skill','demo-skill')  # exit 0, JSON array, status installed
Invoke-Skills @('ls','-g','--json')                                                          # status tracked
Invoke-Skills @('use',"$sb\src",'--skill','demo-skill')                                      # exit 0, prompt text only
Invoke-Skills @('check')                                                                     # exit 0, "cannot be checked" for the local source
Invoke-Skills @('remove','demo-skill','-g','-y')                                             # exit 0
Invoke-Skills @('ls','-g','--json')                                                          # []
Invoke-Skills @('add',"$sb\nope",'-g','-y','--json')                                         # exit 1, JSON failure plus code on stderr
Invoke-Skills @('add',"$sb\src",'--json')                                                    # exit 1, JSON failure: --json needs --yes
```

Network source (public repository, staging profile only; needs git and network):

```powershell
Invoke-Skills @('add','vercel-labs/agent-skills','--skill','web-design-guidelines','-g','-y','--json','--copy','--agent','codex','kiro-cli')
Invoke-Skills @('ls','-g','--json')
Invoke-Skills @('update','-g','-y')
Invoke-Skills @('remove','--all','-g')
Invoke-Skills @('find','agent-browser')
```

## 5. Evidence to keep

- A table of command, exit code, milliseconds, stdout shape (JSON keys or first text line), stderr code line.
- A listing of `$sb\home` after each mutation (relative paths only) to confirm the write locations.
- A before and after read-only listing of the real client roots to confirm nothing outside staging changed (names and counts only).

## 6. Clean up

Delete only the verified child of the system temp folder:

```powershell
if ($sb -like "$env:TEMP\ams-spk8-*" -and (Test-Path $sb)) { Remove-Item $sb -Recurse -Force }
```

## 7. Rust equivalent (run on 2026-12-15)

Source: `spikes/skills-runner/` (`cargo run --release -- [--network]`). It performs sections 1 to 6 above, with the same checks and expectations, and prints one PASS or FAIL line per check.

```text
cmd = Command::new(node_exe).arg(cli_mjs).args(args)   // argument array only, node.exe found by PATH search, never a .cmd shim
cmd.current_dir(staging/work).env_clear()
cmd.envs(allowlist)                                    // keys listed in step 2
cmd.stdin(null).stdout(piped).stderr(piped)
spawn, assign the child to a job object with KILL_ON_JOB_CLOSE; read both pipes with a byte limit on separate threads;
TerminateJobObject on timeout or cancel; verify the staging folder is a child of the temp folder before delete
```

Results are in `README.md` section 11. Known gap: the child runs for a few milliseconds before the job assignment (a production launcher should start it suspended or use a process-thread attribute for the job list).