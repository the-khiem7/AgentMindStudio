# SPK-11 - Packaging, signing and update feasibility, uninstall behaviour

Status: desk research complete and proofs P1 to P8 run on 2026-12-15 on the reference host where they needed no system install (results in section 11, recommendation status in section 12). Recommendations are advice.

Source tags [R1] and so on are listed in section 10. Every source was read on 2026-12-15 unless a line says it was seen only in a search snippet.

## 1. Questions answered

| Id | Question | Section |
|---|---|---|
| AMS-Q52 | Private-MVP artifact form and build pipeline | 3, 4 |
| AMS-Q53 | Code signing approach for public release | 5 |
| AMS-Q54 | Auto-update mechanism and policy | 6 |
| AMS-Q55 | Uninstall behaviour and data retention | 7 |

Fixed by the pack: AMS-D17 says the private MVP ships as a portable or simple manual Windows build, and signing and auto-update are deferred until public distribution; auto-update ships only after update rollback and schema-upgrade behaviour are tested. Requirement from the roadmap: upgrade and uninstall preserve user-owned configuration (Phase 5, Phase 8), and the release-form build runs without elevation (GT-10, TST-49).

Versions found on 2026-12-15: `cargo-wix` 0.3.9 (2025-03-13), `cargo-dist` 0.34.0 (2026-11-02), WiX Toolset 7.0.1 (2026-10-26), `velopack` crate 1.2.161 (2026-10-17, MIT), `self_update` 1.4.0 (2026-12-12, MIT), `cargo-about` 0.9.3, `cargo-packager` 0.11.8 (2025-11-27), `winresource` 0.1.34 [R1][R2].

## 2. What the product needs from a package

1. A user-level program that reads and writes files in other applications' folders under the user profile (client configuration). It must run non-elevated.
2. Its own data: metadata database, snapshots (copies of client configuration, which can contain secrets), logs, settings.
3. A Slint binary with the Royalty-free attribution (an About screen, SPK-1) and third-party licence notices.
4. Clean uninstall that never touches client configuration.

## 3. Artifact forms (AMS-Q52)

| Form | Fits private MVP | Fits public release | Key facts |
|---|---|---|---|
| Portable zip of the executable (built by `cargo xtask package`) | yes: no installer, no elevation, trivial removal | acceptable as a second download | Needs the Visual C++ runtime on a fresh Windows unless the CRT is linked statically (see 4.2). A zip downloaded from the internet carries Mark-of-the-Web, so an unsigned exe shows the "Windows protected your PC" prompt [R3]. A locally built exe has none. |
| MSI via `cargo-wix` + WiX | possible, adds tooling | yes: familiar installer, per-user scope possible, silent install for IT | `cargo-wix` builds an MSI from `wix\main.wxs`, can sign with SignTool; supports WiX v3.14.1 and the v4+ line; the v3 line is no longer supported by the WiX developers and is the cargo-wix default; `windows-latest` GitHub images carried only v3 on 2026-04-03 [R4]. `cargo-wix` 0.3.9 was last released 2025-03-13 [R2]. WiX 7 requires accepting an EULA before building, and an Open Source Maintenance Fee applies to revenue-generating use at or above US$10,000 annual gross revenue; the source code is under the Microsoft Reciprocal License [R5]. |
| MSIX | no | doubtful, see below | Package identity, clean uninstall, Store re-signing. Slint documents a full-trust MSIX recipe (`runFullTrust`, `makeappx`, `makepri`, VC runtime framework dependency) [R6]. |
| `cargo-dist` 0.34.0 | no | maybe | Release automation for GitHub-hosted releases; installers via its own mechanisms; depends on CI and a remote repository, which do not exist yet [R2]. Not researched in depth. |
| Inno Setup, NSIS | possible | possible | Mentioned by Slint's guide as alternatives [R6]; not researched here. |
| Velopack (`vpk pack`) | no | yes if in-place update is wanted | One command builds an installer and update packages; needs the .NET SDK 8 for the `vpk` tool; Rust crate for the update client [R7]. |

### 3.1 Why MSIX is a risk for AMS

Windows documents that for virtualized packaged desktop apps, new files and folders created under the user's `AppData` (Local, Local\Microsoft, Roaming, Roaming\Microsoft and the Start Menu programs folder) are redirected to a private per-user, per-package location, merged only into the packaged app's own view, and removed when the package is uninstalled; modifications of existing files under `AppData` are allowed [R8]. AMS's purpose is to create and edit configuration files that other programs read from those same folders. A new client file created by AMS could therefore be invisible to the client and deleted on uninstall, which contradicts the requirement that uninstall preserves user-owned configuration. The manifest switch that turns file-system virtualization off requires the restricted capability `unvirtualizedResources` and is documented as intended only for certain desktop games published by Microsoft and partners [R9]. Whether a manifest with `uap10:RuntimeBehavior="win32App"` and `uap10:TrustLevel="mediumIL"` avoids virtualization is not established by the pages read [R8]; it needs a proof (P6) before MSIX can be considered. Until then MSIX is not recommended. MSIX also needs a certificate whose subject matches the manifest publisher, or a Store submission that re-signs [R6].

### 3.2 Recommendation (AMS-Q52)

- Private MVP: portable zip built by a script (`cargo xtask package`): `ams.exe`, `THIRD-PARTY-NOTICES.txt` from `cargo-about`, a short README with the data folder and how to delete it, and a SHA-256 file. No installer. Confidence: high.
- Public release (Phase 8): MSI via `cargo-wix` with a per-user scope, built from WiX v3.14.1 or v4+ after the owner checks the WiX 7 fee and EULA terms against the owner's situation; compare with Velopack if in-place updates are wanted (section 6). Confidence: medium (neither tool has been run).
- MSIX: do not use unless P6 shows that new files under `AppData` are not redirected for AMS's manifest.

## 4. Build pipeline

### 4.1 Release profile and metadata

Proposed release settings (to be applied in the SPK-2 skeleton): `opt-level = 3`, `lto = "thin"`, `codegen-units = 1`, `strip = "symbols"` (or debug info in a separate PDB kept for crash analysis), `panic = "abort"` is not recommended without a decision because the clean-exit rule (TST-49) and cancellation depend on unwinding behaviour in worker threads. `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` so no console window opens; stdout is then unavailable, so logs go to a file [R10]. Version resource and icon through `winresource` 0.1.34 (MIT) [R2]; file version must match the package version so SmartScreen and Add/Remove Programs show the same publisher, product and version.

### 4.2 Visual C++ runtime

Rust MSVC binaries link the C runtime dynamically; Slint documents that the Visual C++ redistributable must be present on a fresh Windows, and that the Skia renderer adds the C++ standard library [R6]. Options: list the redistributable as a prerequisite, bundle it in the MSI, or link the CRT statically with `-C target-feature=+crt-static` for `x86_64-pc-windows-msvc`. The static option is the common Rust practice but has not been verified with Slint's FemtoVG or Skia builds here; verify with `dumpbin /dependents` (P1). If Skia is chosen, a static CRT may conflict with prebuilt Skia libraries (unknown).

### 4.3 Reproducible package command

`cargo xtask package` (proposed): runs `cargo xtask check`, `cargo build --release --locked`, `cargo about generate` for notices, copies the files into a staging folder, writes `SHA256SUMS`, zips with a fixed file order. Signing is a separate step (section 5) so unsigned and signed builds share the same staging output.

## 5. Code signing (AMS-Q53)

Facts:

- Microsoft's guidance for non-Store distribution lists: Azure Artifact Signing (formerly Trusted Signing), about US$9.99 per month; available to organizations in the USA, Canada, the European Union and the United Kingdom and to individuals in the USA and Canada [R11]; the quickstart (updated 2026-11-20) lists a wider set for organizations (United States, Canada, European Union, United Kingdom, Australia, New Zealand, Japan, South Korea, Singapore, Switzerland, Norway, Israel) and keeps individuals to the United States and Canada [R12]. The two pages disagree on the organization list; the quickstart is the newer and more specific page. Identity validation takes 1 to 30 business days [R12]. The pricing page lists Basic (5,000 signatures per month) and Premium (100,000) accounts; the price amounts did not render in the page text read [R13].
- OV certificates from a CA cost roughly US$150 to 300 per year; private keys must be on an HSM or hardware token since June 2023 [R11]. Public code-signing certificates issued on or after 2026-03-01 have a maximum validity of 460 days (CA/Browser Forum ballot CSC-31) according to a CA's notice, seen in a search snippet only [R14].
- EV certificates no longer bypass SmartScreen (since 2024); paying the EV premium for that reason is "no longer justified" [R3][R11].
- SmartScreen weighs publisher reputation and file-hash reputation; a signed new binary may still warn until reputation builds, which "can take several weeks and hundreds of clean installs"; unsigned files start from zero reputation with every new version; signing consecutive releases with the same publisher identity lets reputation carry [R3].
- Self-signed certificates block installation for public users [R11].
- Open-source project option: SignPath Foundation offers free signing to qualifying open-source projects through a managed pipeline; eligibility not checked here [R11].
- SignTool with Artifact Signing needs: Windows SDK `signtool.exe` 10.0.2261.755 or newer (the 20348 SDK is not supported), the .NET 8 Runtime, the Visual C++ redistributable, and the Artifact Signing client dlib; a JSON metadata file names the account and certificate profile; the winget package id is `Microsoft.Azure.ArtifactSigningClientTools` [R15].

Options compared:

| Option | Cost | Eligibility | Reputation | Pipeline effort | Verdict |
|---|---|---|---|---|---|
| Unsigned | none | any | warning on every download and every new version | none | private MVP only |
| Artifact Signing | about US$9.99 per month (to confirm) | by country and legal form (above) | builds over time | SignTool plus dlib; no hardware token | first choice if eligible |
| OV certificate | US$150 to 300 per year | worldwide | builds over time | token or cloud HSM, renew within 460 days | fallback when not eligible |
| EV certificate | US$400 or more per year | worldwide | same as OV | token | not justified |
| SignPath Foundation | free for qualifying open source | open-source projects | per certificate | managed pipeline | candidate if the public repository is open source |
| MSIX Store submission | free signing | Store rules | no warnings | Store certification | blocked by the MSIX risk in 3.1 |

What to sign: `ams.exe`, then build the installer with the signed exe inside, then sign the installer last. Use an RFC 3161 timestamp with SHA-256 so signatures outlive the certificate. Verify with `signtool verify /pa /v`.

Recommendation (AMS-Q53): decide before Phase 8. Private MVP unsigned. For public release, use Artifact Signing if the publisher can pass identity validation (the owner's country and whether the publisher is an individual or an organization decide this; those facts are not in the pack), otherwise an OV certificate on a cloud HSM or token; consider SignPath if the repository is open source. Do not buy EV for SmartScreen. Plan for the first public downloads to show SmartScreen warnings and document that in the release notes. Confidence: medium.

## 6. Update options (AMS-Q54)

| Option | What it is | Notes |
|---|---|---|
| None, notify only | an opt-in "check for updates" that downloads a small signed manifest and opens the release page | no in-place replace, no rollback problem; one network call, only after the user opts in |
| `self_update` 1.4.0 (MIT, MSRV 1.88) | crate that downloads a release archive and replaces the running executable | reads GitHub or similar release backends; signature verification support not checked here [R2] |
| Velopack | installer plus delta updates; `vpk` tool needs .NET SDK 8; Rust update client crate 1.2.161 (MIT) | quick start shows `check_for_updates`, `download_updates`, `apply_updates_and_restart` [R7]; the project's README is the source of its "no UAC prompt" claim only as user testimonials, so the per-user, no-elevation behaviour must be verified (P5) |
| WinSparkle | native Windows update framework fed by an appcast | not researched; no Rust crate checked |
| MSIX App Installer updates | update through the MSIX mechanism | depends on MSIX, see 3.1 |
| Custom signed feed | own manifest + signature check + installer launch | most work, most control |

Constraints from the pack that any option must satisfy: opt-in only; downgrade behaviour for the metadata database (AMS-Q54 text); update rollback tested before auto-update ships (AMS-D17); privacy rule that read-only mode makes no network call (Phase 1 exit criteria), so the update check must be separate from scanning and off by default.

Database rule proposed for the update design: the application stores a schema version and refuses to open a database written by a newer version (shows a message, offers read-only or exit); it copies the database before applying a schema step. No automatic downgrade of data.

Recommendation (AMS-Q54): first public release ships notify-only with an opt-in check; evaluate Velopack for in-place updates after P5 and after the schema-upgrade rollback tests exist; do not adopt `self_update` or a custom feed unless Velopack fails P5. Confidence: medium.

## 7. Uninstall behaviour and user data (AMS-Q55)

Data AMS owns (layout proposed here; the final app-data layout is SPK-4's decision):

| Item | Proposed location | Contents | Uninstall default |
|---|---|---|---|
| Binary and notices | install folder (per-user, for example under the user's local programs folder) or the unzipped folder | `ams.exe`, notices | removed |
| Shortcuts, Add/Remove Programs entry | Start Menu, current-user uninstall key | | removed |
| Metadata database, settings | `%LOCALAPPDATA%\AgentMindStudio\` | observations, operation journal, settings | kept |
| Snapshots | `%LOCALAPPDATA%\AgentMindStudio\snapshots\` | copies of client files, may contain secrets, restricted ACL (AMS-Q29) | kept |
| Logs | `%LOCALAPPDATA%\AgentMindStudio\logs\` | redacted logs | kept |
| Client configuration (all clients) | owned by the clients | never touched by AMS install, upgrade or uninstall | untouched |

Rules proposed:

1. The uninstaller removes only what the installer created. It never reads, writes or deletes anything in a client's folders.
2. User data stays by default, because snapshots are the recovery path for files AMS changed. Removal is explicit: an in-app "Delete all AMS data" action in Settings (shows what will be removed, snapshot count and size), and a documented manual path. An MSI can offer a "remove my data" option through a property and a custom action; this adds complexity and is optional.
3. Snapshots may hold secrets. Document that keeping them keeps those copies on disk under the user's profile with restricted permissions, and that the in-app purge deletes them.
4. Upgrade (MSI major upgrade, Velopack update, or replacing the portable folder) replaces binaries only; data stays; schema steps run at first start after a database copy.
5. A recovery guide states: where data lives, how to restore a client file from a snapshot without AMS, how to remove everything.
6. Portable zip: delete the folder; data stays in `%LOCALAPPDATA%` until purged; the README says so.
7. MSI per-user scope avoids elevation and a UAC prompt; this is the WiX capability to confirm in P3 (the cargo-wix template's default scope is not established here).

Uninstall test (GT-10, Phase 5 and 8 exit): hash every client fixture file and folder before install, after first scan, after a write plus rollback, after upgrade, and after uninstall; fixtures outside AMS's own data must be byte-identical except for operations the test performed; AMS data folder present after uninstall by default and absent after the explicit purge.

Recommendation (AMS-Q55): adopt rules 1 to 7. Confidence: high for the principle, medium for the MSI details.

## 8. Overall recommendation

| Question | Recommendation | Confidence |
|---|---|---|
| AMS-Q52 | private MVP: portable zip by `cargo xtask package`; public: per-user MSI via cargo-wix (or Velopack); not MSIX unless P6 passes | high (MVP), medium (public) |
| AMS-Q53 | unsigned for MVP; Artifact Signing if eligible, else OV on HSM; no EV; SignPath if open source | medium |
| AMS-Q54 | no auto-update in MVP; notify-only opt-in at first public release; Velopack evaluated later | medium |
| AMS-Q55 | uninstall removes binaries only; data kept by default; in-app purge; never touch client config | high |

## 9. Proof procedure (run on 2026-12-15; results in section 11) and gate evidence

Run in a non-elevated PowerShell on a machine with the SPK-2 toolchain. Record Windows build, tool versions and hashes.

P1 Portable zip: after `cargo build --release --locked`, run `dumpbin /dependents target\release\ams.exe`; list non-system DLLs. Build once with the default CRT and once with `$env:RUSTFLAGS="-C target-feature=+crt-static"`; compare size and dependents; run each on a clean Windows VM without the Visual C++ redistributable. Zip with `Compress-Archive`; unzip into `C:\temp\ams test` (a path with a space); launch; exit cleanly (exit code 0); confirm no elevation (`whoami /groups` shows Medium integrity) and no files written outside the data folder (compare a before and after listing of `%LOCALAPPDATA%` and `%APPDATA%`).

P2 Mark-of-the-Web: copy the zip through a browser download or add the zone marker (`Set-Content -Stream Zone.Identifier`), unzip, launch the unsigned exe; record the SmartScreen prompt text and the steps to continue.

P3 MSI: `cargo install --locked cargo-wix`; install WiX 3.14.1 (or WiX 7 with `wix eula accept wix7` after the owner reviews the fee terms [R5]); `cargo wix init`; edit `wix\main.wxs` for per-user scope, product name, upgrade code (a fixed GUID), shortcut, no PATH change; `cargo wix --nocapture`; install with `msiexec /i target\wix\ams-<version>-x86_64.msi /qn /l*v install.log` as a standard user; verify the files, the Add/Remove Programs entry (current user), no UAC; `msiexec /x` to uninstall; verify the install folder is gone and `%LOCALAPPDATA%\AgentMindStudio` remains.

P4 Upgrade: build version N and N+1 with the same upgrade code; install N, run a scan fixture to create data, install N+1 over it; verify data intact, one Add/Remove entry, no duplicate shortcuts.

P5 Update client: build a Velopack package with `vpk pack` (needs .NET SDK 8) from a trivial release, host two versions on a local web server bound to `127.0.0.1`, install version 1 as a standard user, run an update to version 2; record elevation prompts, install location, data folder handling, rollback by removing the new version. Repeat with notify-only (a manifest check) for comparison.

P6 MSIX virtualization probe (only if MSIX stays on the table): use the Slint recipe [R6] to register a test layout with Developer Mode (`Add-AppxPackage -Register layout\AppxManifest.xml`) once with the Slint minimum manifest and once with `uap10:RuntimeBehavior="win32App"`; have the test program create a new file under a scratch folder inside `%APPDATA%` and report whether a second, unpackaged process sees it; then `Remove-AppxPackage` and check whether the file is gone.

P7 Signing dry run, no purchase: create a self-signed test certificate with `New-SelfSignedCertificate -Type CodeSigningCert -Subject "CN=AMS Test" -CertStoreLocation Cert:\CurrentUser\My`, sign the exe with `signtool sign /fd SHA256 /sha1 <thumbprint> /tr <RFC3161 timestamp URL> /td SHA256 ams.exe`, then `signtool verify /pa /v ams.exe` (expected to fail trust on a machine without the test root; the point is the command chain and the signed-exe-then-MSI-then-sign-MSI order). The Artifact Signing chain (dlib, `metadata.json`, role assignment, `signtool sign ... /dlib ... /dmdf metadata.json`) is run only after the owner has an account and passes identity validation [R15]. Never place a certificate, a private key or a metadata file with credentials in the repository.

P8 Uninstall preservation: the hash test of section 7 against fixtures for all five surfaces, on both artifact forms.

Proposed gate exit evidence:

- GT-10: release-form portable zip and (at Phase 8) MSI pass P1, P3, P8 with TST-49 and TST-29 to TST-35; versions and hashes recorded.
- AMS-Q52 closure: owner picks the form; P1 evidence recorded.
- AMS-Q53 closure (before Phase 8): owner's eligibility facts, chosen provider, P7 evidence for the command chain, and one signed release candidate verified.
- AMS-Q54 closure (before Phase 8): P5 result plus the rollback and schema-upgrade tests required by AMS-D17.
- AMS-Q55 closure: P8 passing and the recovery guide drafted.

## 10. Sources

| Tag | URL |
|---|---|
| R1 | https://crates.io/api/v1/crates/<name> for cargo-wix, cargo-dist, velopack, self_update, cargo-about, cargo-packager, winresource; https://api.github.com/repos/wixtoolset/wix/releases/latest |
| R2 | same as R1 (version and release dates); https://raw.githubusercontent.com/volks73/cargo-wix/main/README.md |
| R3 | https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation |
| R4 | https://raw.githubusercontent.com/volks73/cargo-wix/main/README.md |
| R5 | https://docs.firegiant.com/wix/osmf/ |
| R6 | https://raw.githubusercontent.com/slint-ui/slint/v1.19.1/docs/astro/src/content/docs/guide/platforms/desktop/packaging/windows.mdx |
| R7 | https://docs.velopack.io/getting-started/rust and https://raw.githubusercontent.com/velopack/velopack/master/README.md |
| R8 | https://learn.microsoft.com/en-us/windows/msix/desktop/desktop-to-uwp-behind-the-scenes |
| R9 | https://learn.microsoft.com/en-us/uwp/schemas/appxpackage/uapmanifestschema/element-desktop6-filesystemwritevirtualization |
| R10 | https://raw.githubusercontent.com/slint-ui/slint/v1.19.1/docs/astro/src/content/docs/guide/platforms/desktop/windows/general.mdx |
| R11 | https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options |
| R12 | https://learn.microsoft.com/en-us/azure/artifact-signing/quickstart |
| R13 | https://azure.microsoft.com/en-us/pricing/details/artifact-signing/ |
| R14 | https://knowledge.digicert.com/alerts/code-signing-certificates-459-day-validity (search snippet only) |
| R15 | https://learn.microsoft.com/en-us/azure/artifact-signing/how-to-signing-integrations |

Not sourced and flagged in the text: the cargo-wix template's default install scope, `crt-static` behaviour with Slint renderers, `self_update` signature support, WinSparkle, cargo-dist installer details, Inno Setup and NSIS details, the timestamp URL for Artifact Signing, and the exact dlib file name.

## 11. Proof results (2026-12-15)

Host: the reference host, Windows 11 Pro 23H2 (build 22631) x64, 8-core AMD Ryzen 7 6800H laptop CPU, integrated AMD Radeon GPU, 24 GB RAM, one display at 115 percent scale. The shell was not elevated (Medium integrity) but the account belongs to the Administrators group; a non-administrator account was not available, which matters for P3 (see below). Toolchain: rustc 1.100.1, Slint 1.19.1, MSVC 14.44.35207, Windows SDK 10.0.26100 `signtool`, cargo-about 0.9.3, cargo-wix 0.3.9, WiX Toolset 3.14.1.8722 (official binaries zip unpacked into a scratch folder; no installer run, no system change), Velopack `vpk` 1.2.161 (`dotnet tool install --tool-path <scratch folder>` with the .NET SDK 8.0.418 already on the host).

The probe product is `spikes/hello-window/` (a Slint window with the About dialog) renamed `ams.exe` in the packages. The notify-only check is `spikes/update-check/`.

| Proof | Command | Outcome | Observed |
|---|---|---|---|
| P1 portable zip | `spikes/hello-window/packaging/make-portable.ps1` (static-CRT build), `Expand-Archive` into a folder named with a space, launch | pass | zip 7,408,512 bytes: `ams.exe` (15,568,896 bytes), `THIRD-PARTY-NOTICES.txt` (from cargo-about), `LICENSES/LicenseRef-Slint-Royalty-free-2.0.md` (copied from the vendored crate), `README.txt` (data folder and how to delete it), `SHA256SUMS`. Launch from the unzipped folder: exit code 0, first frame 858 ms, no process left, no new top-level folder under `%APPDATA%` or `%LOCALAPPDATA%` |
| P1 CRT | `dumpbin /dependents` on both builds | pass | default CRT build (15,389,696 bytes) imports `VCRUNTIME140.dll` and the `api-ms-win-crt-*` forwarders; `-C target-feature=+crt-static` build (15,568,896 bytes, +179 KB) imports neither and builds and runs with the FemtoVG renderer. Skia with a static CRT was not built |
| P1 clean Windows | run on a machine without the Visual C++ redistributable | blocked | needs a clean Windows VM. Unblock: a VM image without the redistributable |
| P2 Mark-of-the-Web | `Set-Content -Stream Zone.Identifier` (ZoneId=3) on the unzipped exe, `Start-Process` | pass | a dialog titled "Open File - Security Warning" blocks the start: "The publisher could not be verified. Are you sure you want to run this software?", fields Name, Publisher "Unknown Publisher", Type "Application", From, buttons Run and Cancel. Cancelled; no process started. Starting the same file with `CreateProcess` (no shell) runs without a prompt, so the gate is the shell launch. The blue "Windows protected your PC" SmartScreen page was not observed; it appears for reputation checks on a browser download opened from Explorer, which was not run. No screenshot is kept because the desktop was in the capture |
| P3 MSI build | `cargo wix init`, then `cargo wix --no-build --nocapture -b <WiX bin> --target-bin-dir target\release -i 0.0.0` | pass after corrections | `cargo wix init` needs an `authors` field and generates a per-machine package with a PATH feature, which AMS must not have; replaced by a hand-written per-user source `spikes/hello-window/wix/main.wxs` (`InstallScope='perUser'`, folder under `%LOCALAPPDATA%\Programs`, one Start Menu shortcut, no PATH change, no data folder). Errors fixed: `CNDL0230` (a component with a file and a registry key cannot use `Guid='*'`; fixed GUIDs given) and `ICE64` (a `RemoveFolder` for `Programs` is required). `ICE91` warnings remain. MSI 7,340,032 bytes |
| P3 MSI install | `msiexec /i <msi> /qn` from the non-elevated shell, then `/x` | partial | install exit 0 with no elevation prompt; files `ams.exe` and `THIRD-PARTY-NOTICES.txt` in the per-user folder; Start Menu shortcut present; user `PATH` unchanged; uninstall exit 0 removes the folder, the shortcut and the entry, leaves the `Programs` folder. Finding: the Add/Remove Programs entry is written under `HKLM\...\Uninstall`, not `HKCU`, although the package is `perUser` and no `ALLUSERS` property is set. The run used an administrator-group account; whether a standard user can install, and whether the HKLM write then fails, was not tested. Unblock: a standard (non-administrator) account |
| P4 upgrade | install 0.0.0, create a marker file in a data folder, install 0.0.1 with the same upgrade code, uninstall | pass | one entry afterwards, version 0.0.1; the data folder marker survived the upgrade and the uninstall |
| P5 Velopack | `vpk pack` 1.0.0, 1.0.1, 1.0.2; `AmsProbe-win-Setup.exe --silent`; `Update.exe apply --norestart -s -p <1.0.2 full package>`; `Update.exe uninstall -s` | partial | pack 3.6 s; outputs: full package 9,568,907 bytes, delta 2,508 bytes (identical exe), setup 17,083,020 bytes, portable zip. Install: exit 0, no elevation prompt, files under `%LOCALAPPDATA%\AmsProbe` (`current`, `packages`, `Update.exe`, `AmsProbe.exe`), entry under `HKCU\...\Uninstall`. Apply took 31.6 s, exit 0, `current` switched from 1.0.1 to 1.0.2, a file added in 1.0.2 present, one entry, the marker data folder untouched. Uninstall: entry removed at once, the updater process was still running after 60 s and the folder was gone shortly after. Not run: the HTTP feed (the apply step used a local package file), the `velopack` Rust crate inside an app, rollback by removing a version |
| P5 notify-only | `spikes/update-check/target/release/update-check.exe <version> slint-ui/slint` | pass | see section 11.1 |
| P6 MSIX virtualization | none | blocked | needs Developer Mode and `Add-AppxPackage -Register` (system settings and a registered package). Unblock: a throwaway VM with Developer Mode. MSIX stays not recommended |
| P7 signing dry run | `New-SelfSignedCertificate -Type CodeSigningCert`, `signtool sign /fd SHA256 /sha1 <thumbprint> /tr http://timestamp.digicert.com /td SHA256 ams.exe`, `signtool verify /pa /v` | partial | signing succeeded ("Successfully signed"), the RFC 3161 timestamp from the public time-stamp service was accepted (certificate `DigiCert SHA256 RSA4096 Timestamp Responder 2026 1`), the exe grew 7,392 bytes (15,568,896 to 15,576,288); `verify /pa` reports "A certificate chain processed, but terminated in a root certificate which is not trusted by the trust provider", as expected for a test root; `Get-AuthenticodeSignature` status UnknownError. The test certificate was created in the current user store and removed afterwards. Not run: signing the MSI after the exe, the Artifact Signing chain (needs an account and identity validation) |
| P8 uninstall preservation | marker folder next to the user data location, MSI, Velopack, portable | partial | the marker data folder survived MSI upgrade and uninstall, Velopack update and uninstall, and deleting the portable folder (the portable build writes nothing). The hash test of client fixtures before and after was not run: AMS does not write client files yet |

### 11.1 Notify-only update check (AMS-Q54 design)

Design proved in `spikes/update-check/`: the program runs only when the user starts it (in the product, when the user presses "Check for updates"); it makes one HTTPS GET to `https://api.github.com/repos/<owner>/<repo>/releases/latest` (placeholder repository `slint-ui/slint`), with `Accept: application/vnd.github+json`, a `User-Agent`, a 10-second timeout and a 1 MiB body limit; it ignores drafts and prereleases, strips a leading `v`, compares with the `semver` crate, and returns the release page URL, accepted only when it starts with `https://github.com/<owner>/<repo>/releases/` (otherwise rebuilt from the tag). No timer, no thread and no start-up call exist in the code; `--file` runs the same evaluation on a saved response with no network.

| Case | Result |
|---|---|
| current 1.18.0 | `update_available`, latest 1.19.1, page `https://github.com/slint-ui/slint/releases/tag/v1.19.1`, 649 ms including connection set-up |
| current 1.19.1 | `up_to_date`, 201 ms |
| current 2.0.0 | `ahead`, 215 ms |
| current `nope` | `error`, exit code 2, 10 ms, no request made |
| repository that does not exist | `error`, `request failed: http status: 404` |
| unit tests (`cargo test`) | 6 pass: newer gives page URL, 1.10.0 beats 1.9.0, equal and ahead, release candidate older than release, draft or prerelease or non-semver tag or empty object ignored, foreign page URL rebuilt |

Binary size 2,351,616 bytes with `opt-level = "z"`, thin LTO, TLS through `ureq` 3.6.0 (rustls). The unauthenticated API returned `X-RateLimit-Remaining: 54` before the runs; the limit is a constraint for repeated checks, not for a user-triggered one. The page was opened by nothing: the product must open it only after the user confirms.

## 12. Recommendation status

| Question | Recommendation | Status |
|---|---|---|
| AMS-Q52 | private MVP: portable zip by `cargo xtask package`; public: per-user MSI via cargo-wix (or Velopack); not MSIX unless P6 passes | portable zip confirmed by P1 (builds, runs from a path with a space, exit 0, no files written outside its folder); the static-CRT variant removes the redistributable dependency but a clean-VM run (blocked) is needed before it replaces the prerequisite. MSI: changed in detail: the cargo-wix generated source is per-machine with a PATH feature, so AMS needs its own per-user `main.wxs`; build, install, upgrade and uninstall pass (P3, P4) but the entry lands in `HKLM` and a standard-user run is open. Velopack is confirmed workable per-user without elevation (P5, partial); the choice between MSI and Velopack remains a product decision. MSIX: unconfirmed (P6 blocked), stays not recommended |
| AMS-Q53 | unsigned MVP; Artifact Signing if eligible, else OV on a HSM; no EV | the command chain is confirmed with a test certificate (P7: sign, timestamp, verify, expected untrusted root). Provider choice and the Artifact Signing chain are unconfirmed (need an account) |
| AMS-Q54 | notify-only opt-in at first public release; Velopack evaluated later | notify-only confirmed by the update-check proof (section 11.1). Velopack evaluation partly done: local apply works without elevation; feed over HTTP, the Rust client crate and rollback are unconfirmed |
| AMS-Q55 | uninstall removes binaries only, data kept, in-app purge, never touch client config | rules 1, 4 and 6 confirmed on MSI, Velopack and the portable build with a marker data folder (P4, P5, P8). Unconfirmed: the in-app purge (not built), the fixture hash test, the recovery guide |

## 13. Gate exit evidence

- GT-10: does not hold yet. Present: portable zip with notices and checksums, run from a path with a space, exit 0, no elevation (P1); per-user MSI install, upgrade and uninstall without a prompt (P3, P4). Missing: a clean-VM run for the redistributable, the standard-user MSI run and the `HKLM` entry question, the hash test of client fixtures before and after (P8, needs the write path to exist), TST-29 to TST-35.
- AMS-Q54 closure (before Phase 8): the notify-only half holds; the update rollback and schema-upgrade tests of AMS-D17 do not exist yet.
