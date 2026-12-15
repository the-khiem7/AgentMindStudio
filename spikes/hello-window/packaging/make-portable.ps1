# SPK-11 portable zip: stage the release exe plus notices and checksums, zip with a fixed file order.
# Usage: .\packaging\make-portable.ps1 [-Exe .\target-crt\release\hello-window.exe] [-Out .\target\portable]
param([string]$Exe = ".\target-crt\release\hello-window.exe", [string]$Out = ".\target\portable", [string]$Version = "0.0.0")
$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory $Out -Force | Out-Null; $Out = (Resolve-Path $Out).Path
$stage = Join-Path $Out "ams-portable-$Version"; Remove-Item $stage -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory "$stage\LICENSES" -Force | Out-Null
Copy-Item $Exe "$stage\ams.exe"
Copy-Item .\target\THIRD-PARTY-NOTICES.txt "$stage\THIRD-PARTY-NOTICES.txt"
$slint = Get-ChildItem "$env:USERPROFILE\.cargo\registry\src\*\slint-1.19.1\LICENSES\LicenseRef-Slint-Royalty-free-2.0.md" | Select-Object -First 1
Copy-Item $slint.FullName "$stage\LICENSES\"
"AgentMindStudio portable build $Version`r`nRun ams.exe. No installer, no elevation.`r`nData folder: %LOCALAPPDATA%\AgentMindStudio (kept when you delete this folder; delete it yourself to remove all data).`r`nThis build is unsigned: Windows may show a protection prompt for a downloaded copy." | Set-Content "$stage\README.txt"
$files = Get-ChildItem $stage -Recurse -File | Sort-Object { $_.FullName.Substring($stage.Length) }
$files | Where-Object Name -ne 'SHA256SUMS' | ForEach-Object { "{0}  {1}" -f (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower(), $_.FullName.Substring($stage.Length + 1).Replace('\', '/') } | Set-Content "$stage\SHA256SUMS"
$zip = Join-Path $Out "ams-portable-$Version.zip"; Remove-Item $zip -ErrorAction SilentlyContinue
Compress-Archive -Path "$stage\*" -DestinationPath $zip
"{0}: {1} bytes" -f (Split-Path $zip -Leaf), (Get-Item $zip).Length
Get-Content "$stage\SHA256SUMS"
