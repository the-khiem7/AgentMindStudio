//! `cargo xtask package` builds the release binary and the portable zip (AMS-D41, AMS-D24), and
//! `cargo xtask package-verify <zip>` checks a zip in its release form without opening a window.
//!
//! * The binary is `cargo build --release` into the shared `target\` folder with the C runtime
//!   linked statically (AMS-Q62) and the repository's `/STACK` link argument kept. The flags are set
//!   for this one build through `CARGO_ENCODED_RUSTFLAGS`, so every other build of the workspace is
//!   unchanged.
//! * The zip holds `ams.exe`, `LICENSE`, the Slint Royalty-free License text, a generated
//!   `THIRD-PARTY-NOTICES.txt` (from `cargo metadata` and the licence files of each crate), a short
//!   `README.txt` and the `RELEASE-NOTES.txt`. No checksum file is written.
//! * The verification unzips into a sandbox path with a space under the temp folder, runs
//!   `--version` and a no-window start (`AMS_NO_WINDOW=1`, sandbox `AMS_DATA_DIR`, own instance key),
//!   checks the exit code, that nothing was written beside the exe, outside the data folder or into
//!   the AMS data folders of the user, that the manifest asks for no elevation, and that the exe
//!   imports no DLL that is not a Windows system DLL (`dumpbin /dependents`).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use cargo_metadata::{DependencyKind, MetadataCommand, Package, PackageId};

const TARGET: &str = "x86_64-pc-windows-msvc";
const PKG: &str = "agentmindstudio";
const SLINT_LICENCE: &str = "LicenseRef-Slint-Royalty-free-2.0";
/// The most a child of the verification may run.
const CHILD_LIMIT: Duration = Duration::from_secs(30);

/// A running child that is killed when it goes out of scope.
struct Guard(Child);
impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn workspace_root() -> Result<PathBuf, String> {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| "the workspace root was not found".to_owned())
}

fn io(what: &str, e: &std::io::Error) -> String {
    format!("{what}: {e}")
}

// ---------------------------------------------------------------------------------- the package

/// Builds the release binary, assembles the folder and the zip, and verifies the zip.
pub fn package(skip_build: bool) -> Result<(), String> {
    let root = workspace_root()?;
    let meta = MetadataCommand::new()
        .manifest_path(root.join("Cargo.toml"))
        .other_options(vec![
            "--locked".to_owned(),
            "--filter-platform".to_owned(),
            TARGET.to_owned(),
        ])
        .exec()
        .map_err(|e| format!("cargo metadata failed: {e}"))?;
    let app = meta
        .packages
        .iter()
        .find(|p| p.name.as_str() == PKG)
        .ok_or("the application package was not found")?;
    let version = app.version.to_string();

    if !skip_build {
        build_release(&root)?;
    }
    let exe = meta
        .target_directory
        .as_std_path()
        .join("release")
        .join("ams.exe");
    if !exe.is_file() {
        return Err(format!("{} was not built", exe.display()));
    }

    let name = format!("ams-{version}-windows-x64");
    let out = meta.target_directory.as_std_path().join("package");
    let stage = out.join(&name);
    if stage.exists() {
        std::fs::remove_dir_all(&stage).map_err(|e| io("clearing the staging folder", &e))?;
    }
    std::fs::create_dir_all(stage.join("LICENSES"))
        .map_err(|e| io("creating the staging folder", &e))?;
    let copy = |from: &Path, to: &Path| -> Result<(), String> {
        std::fs::copy(from, to)
            .map(|_| ())
            .map_err(|e| format!("copying {}: {e}", from.display()))
    };
    copy(&exe, &stage.join("ams.exe"))?;
    copy(&root.join("LICENSE"), &stage.join("LICENSE"))?;
    let slint = meta
        .packages
        .iter()
        .find(|p| p.name.as_str() == "slint")
        .ok_or("the slint package was not found")?;
    let slint_dir = slint
        .manifest_path
        .as_std_path()
        .parent()
        .ok_or("the slint folder was not found")?;
    let licence_file = format!("{SLINT_LICENCE}.md");
    copy(
        &slint_dir.join("LICENSES").join(&licence_file),
        &stage.join("LICENSES").join(&licence_file),
    )?;
    let notices = third_party_notices(&meta, &version)?;
    std::fs::write(stage.join("THIRD-PARTY-NOTICES.txt"), notices)
        .map_err(|e| io("writing THIRD-PARTY-NOTICES.txt", &e))?;
    for f in ["README.txt", "RELEASE-NOTES.txt"] {
        let text = std::fs::read_to_string(root.join("xtask").join("package").join(f))
            .map_err(|e| io(f, &e))?
            .replace("{version}", &version)
            .replace("\r\n", "\n")
            .replace('\n', "\r\n");
        std::fs::write(stage.join(f), text).map_err(|e| io(f, &e))?;
    }

    let zip = out.join(format!("{name}.zip"));
    if zip.exists() {
        std::fs::remove_file(&zip).map_err(|e| io("removing the old zip", &e))?;
    }
    // bsdtar (System32\tar.exe) writes a zip with forward-slash entry names
    run_status(
        Command::new("tar")
            .arg("-a")
            .arg("-c")
            .arg("-f")
            .arg(&zip)
            .arg("-C")
            .arg(&out)
            .arg(&name),
        "tar",
    )?;
    println!("== package contents ({name}.zip)");
    let mut files = Vec::new();
    list_files(&stage, &stage, &mut files)?;
    for (rel, len) in &files {
        println!("{len:>12}  {rel}");
    }
    let zip_len = std::fs::metadata(&zip)
        .map_err(|e| io("zip size", &e))?
        .len();
    let exe_len = std::fs::metadata(&exe)
        .map_err(|e| io("exe size", &e))?
        .len();
    println!("zip size: {zip_len} bytes ({:.2} MiB)", mib(zip_len));
    println!("exe size: {exe_len} bytes ({:.2} MiB)", mib(exe_len));
    println!("zip: {}", zip.display());
    verify(&zip)
}

#[allow(clippy::cast_precision_loss)]
fn mib(n: u64) -> f64 {
    n as f64 / (1024.0 * 1024.0)
}

/// The environment of a release-form build: the static C runtime, the stack reserve, a neutral PDB
/// path and every local root remapped to a neutral prefix, for rustc and for the MSVC C compiler.
/// `cargo xtask package` builds the exe with it and `cargo xtask release-tests` builds the
/// release-profile tests with it, so both share one set of release dependencies.
fn release_env(root: &Path) -> Vec<(&'static str, String)> {
    let mut flags: Vec<String> = [
        "-C",
        "target-feature=+crt-static",
        "-C",
        "link-arg=/STACK:8000000",
        // the debug path of the program database is neutral: the exe records no folder of this host
        "-C",
        "link-arg=/PDBALTPATH:%_PDB%",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    // C sources compiled by build scripts (aws-lc) put their `__FILE__` paths in the binary; the MSVC
    // compiler trims a prefix from them
    let mut c_flags = std::env::var("CFLAGS").unwrap_or_default();
    for (from, to) in remap_pairs(root) {
        flags.push(format!("--remap-path-prefix={from}={to}"));
        if !from.contains(char::is_whitespace) {
            c_flags.push_str(&format!(" /d1trimfile:{from}"));
        }
    }
    vec![
        // the environment variable replaces the flags of .cargo/config.toml, so the stack reserve is
        // repeated above
        ("CARGO_ENCODED_RUSTFLAGS", flags.join("\u{1f}")),
        ("CFLAGS", c_flags.trim().to_owned()),
    ]
}

fn build_release(root: &Path) -> Result<(), String> {
    println!(
        "== build: cargo build --release --locked -p {PKG} (static C runtime, local paths remapped)"
    );
    let mut c = Command::new("cargo");
    c.args(["build", "--release", "--locked", "-p", PKG])
        .current_dir(root)
        .env_remove("RUSTFLAGS");
    for (k, v) in release_env(root) {
        c.env(k, v);
    }
    c.env_remove("AMS_UI_DEBUG_INFO");
    run_status(&mut c, "cargo build --release")
}

/// The journeys, the update check, the upgrade check and the headless accessibility tests in the
/// release profile with the flags of the package build (GT-09, GT-10). `extra` goes to the test
/// binaries (for example `--ignored perf_` for the large-inventory measurement).
pub fn release_tests(extra: &[String]) -> Result<(), String> {
    let root = workspace_root()?;
    let steps: [&[&str]; 3] = [
        &[
            "-p",
            PKG,
            "--test",
            "service_read",
            "--test",
            "vertical_slice",
            "--test",
            "phase3_exit",
            "--test",
            "skills_exit",
            "--test",
            "skills_e2e",
            "--test",
            "release_form",
        ],
        &["-p", "ams-ui", "--lib"],
        // TST-60 at the platform layer: the version order, the ignored release shapes, the page address
        &["-p", "ams-platform", "--lib", "update::"],
    ];
    for s in steps {
        if !extra.is_empty() && !s.contains(&PKG) {
            continue;
        }
        println!(
            "== release-tests: cargo test --release --locked {}",
            s.join(" ")
        );
        let mut c = Command::new("cargo");
        c.args(["test", "--release", "--locked"])
            .args(s)
            .current_dir(&root)
            .env("INSTA_UPDATE", "no")
            // the element debug info the headless tests query; the package build never sets it
            .env("AMS_UI_DEBUG_INFO", "1")
            .env_remove("RUSTFLAGS");
        if !extra.is_empty() {
            c.arg("--").args(extra);
        }
        for (k, v) in release_env(&root) {
            c.env(k, v);
        }
        run_status(&mut c, "cargo test --release")?;
    }
    Ok(())
}
// ------------------------------------------------------------------------- local paths (AMS-D41)

/// The short (8.3) form of an existing path, or `None` when the volume has no short names.
fn short_path(p: &str) -> Option<String> {
    use std::os::windows::process::CommandExt;
    let out = Command::new("cmd")
        .arg("/D")
        .arg("/C")
        .raw_arg(format!("for %I in (\"{p}\") do @echo %~sI"))
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (!s.is_empty() && !s.eq_ignore_ascii_case(p) && Path::new(&s).exists()).then_some(s)
}

fn toolchain_root() -> Option<String> {
    let out = Command::new("rustc")
        .args(["--print", "sysroot"])
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (!s.is_empty()).then_some(s)
}

/// The local roots a release binary must not carry, as `(label, path)`, read from the environment
/// at run time: the user profile, the Cargo home, the rustup home, the toolchain folder and the
/// workspace root. Nothing here is written to the repository.
fn local_roots(root: &Path) -> Vec<(&'static str, String)> {
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let profile = env("USERPROFILE");
    let cargo_home = env("CARGO_HOME").or_else(|| profile.as_ref().map(|p| format!("{p}\\.cargo")));
    let rustup_home =
        env("RUSTUP_HOME").or_else(|| profile.as_ref().map(|p| format!("{p}\\.rustup")));
    let mut v = Vec::new();
    // broad roots first: rustc applies the last matching remap, so the narrower ones win
    if let Some(p) = profile {
        v.push(("the user profile", p));
    }
    if let Some(p) = rustup_home {
        v.push(("the rustup home", p));
    }
    if let Some(p) = cargo_home {
        v.push(("the Cargo home", p));
    }
    if let Some(p) = toolchain_root() {
        v.push(("the toolchain folder", p));
    }
    v.push(("the workspace root", root.display().to_string()));
    v
}

/// `--remap-path-prefix` pairs for every local root and its short form, with the neutral prefix.
fn remap_pairs(root: &Path) -> Vec<(String, String)> {
    let neutral = |label: &str| match label {
        "the user profile" => "/user",
        "the rustup home" => "/rustup",
        "the Cargo home" => "/cargo",
        "the toolchain folder" => "/toolchain",
        _ => "/ams-src",
    };
    let mut out: Vec<(String, String)> = Vec::new();
    for (label, p) in local_roots(root) {
        let mut forms = vec![p.clone()];
        forms.extend(short_path(&p));
        for f in forms {
            let f = f.trim_end_matches(['\\', '/']).to_owned();
            if !out.iter().any(|(a, _)| a.eq_ignore_ascii_case(&f)) {
                out.push((f, neutral(label).to_owned()));
            }
        }
    }
    out
}

/// Every string that must not appear in a published file, as `(label, lowercase needle)`: the user
/// name, each local root, its short form, and the same with `/` separators.
fn forbidden_strings(root: &Path) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut add = |label: String, s: String| {
        let s = s.trim_end_matches(['\\', '/']).to_lowercase();
        if s.len() >= 3 && !out.iter().any(|(_, o)| *o == s) {
            out.push((label, s));
        }
    };
    if let Some(u) = std::env::var("USERNAME").ok().filter(|u| !u.is_empty()) {
        add("the user name".to_owned(), u);
    }
    for (label, p) in local_roots(root) {
        add(label.to_owned(), p.clone());
        add(format!("{label}, / form"), p.replace('\\', "/"));
        if let Some(s) = short_path(&p) {
            add(format!("{label}, short form"), s.clone());
            add(format!("{label}, short form, / form"), s.replace('\\', "/"));
        }
    }
    out
}

/// The number of case-insensitive hits of each needle in `bytes`, as ASCII and as UTF-16 text.
/// Zero bytes are dropped first, so a UTF-16 string reads as ASCII.
fn count_hits(bytes: &[u8], needles: &[(String, String)]) -> Vec<(String, usize)> {
    let hay: String = bytes
        .iter()
        .filter(|b| **b != 0)
        .map(|b| {
            if b.is_ascii() {
                char::from(b.to_ascii_lowercase())
            } else {
                '\u{1}'
            }
        })
        .collect();
    needles
        .iter()
        .map(|(label, n)| (label.clone(), hay.matches(n.as_str()).count()))
        .filter(|(_, c)| *c > 0)
        .collect()
}

/// Scans every file of the unzipped package for local paths. Prints counts per label, never the
/// matched text.
fn scan_for_local_paths(folder: &Path, files: &[(String, u64)]) -> Result<(), String> {
    let needles = forbidden_strings(&workspace_root()?);
    println!(
        "local-path scan: {} files, {} patterns (user name, profile, workspace, Cargo home, toolchain, short and / forms)",
        files.len(),
        needles.len()
    );
    let mut failed = Vec::new();
    for (rel, _) in files {
        let bytes = std::fs::read(folder.join(rel)).map_err(|e| io(rel, &e))?;
        let hits = count_hits(&bytes, &needles);
        if hits.is_empty() {
            println!("  {rel}: 0 hits");
        } else {
            for (label, c) in &hits {
                println!("  {rel}: {c} hits for {label}");
            }
            failed.push(rel.clone());
        }
    }
    if failed.is_empty() {
        println!("local-path scan: pass");
        Ok(())
    } else {
        Err(format!("local paths found in: {}", failed.join(", ")))
    }
}
fn run_status(c: &mut Command, what: &str) -> Result<(), String> {
    match c.status() {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => Err(format!("{what} failed with {s}")),
        Err(e) => Err(format!("{what} could not start: {e}")),
    }
}

/// Files below `dir` as `(relative path with /, length)`, sorted.
fn list_files(base: &Path, dir: &Path, out: &mut Vec<(String, u64)>) -> Result<(), String> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| io(&dir.display().to_string(), &e))?
        .flatten()
        .collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for e in entries {
        let p = e.path();
        let meta = e.metadata().map_err(|e| io("metadata", &e))?;
        if meta.is_dir() {
            list_files(base, &p, out)?;
        } else if let Ok(rel) = p.strip_prefix(base) {
            out.push((rel.to_string_lossy().replace('\\', "/"), meta.len()));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------- third-party notices

/// The packages that end up in the binary: the normal dependencies of the application package for
/// the Windows target, never a build-only or test-only crate, and never a crate of this workspace.
fn shipped_packages(meta: &cargo_metadata::Metadata) -> Result<Vec<&Package>, String> {
    let resolve = meta
        .resolve
        .as_ref()
        .ok_or("cargo metadata has no resolve graph")?;
    let by_id: BTreeMap<&PackageId, &cargo_metadata::Node> =
        resolve.nodes.iter().map(|n| (&n.id, n)).collect();
    let root = meta
        .packages
        .iter()
        .find(|p| p.name.as_str() == PKG)
        .ok_or("the application package was not found")?;
    let mut seen: BTreeSet<&PackageId> = BTreeSet::new();
    let mut stack = vec![&root.id];
    while let Some(id) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        let Some(node) = by_id.get(id) else { continue };
        for d in &node.deps {
            if d.dep_kinds.iter().any(|k| k.kind == DependencyKind::Normal) {
                stack.push(&d.pkg);
            }
        }
    }
    let mut out: Vec<&Package> = meta
        .packages
        .iter()
        .filter(|p| seen.contains(&p.id) && p.source.is_some())
        .collect();
    out.sort_by(|a, b| (a.name.as_str(), &a.version).cmp(&(b.name.as_str(), &b.version)));
    Ok(out)
}

/// The licence files at the top of a package folder: `LICENSE*`, `LICENCE*`, `COPYING*`, `UNLICENSE*`.
fn licence_texts(p: &Package) -> Vec<String> {
    let Some(dir) = p.manifest_path.as_std_path().parent() else {
        return Vec::new();
    };
    let mut names: Vec<_> = std::fs::read_dir(dir)
        .map(|rd| rd.flatten().collect::<Vec<_>>())
        .unwrap_or_default();
    names.sort_by_key(std::fs::DirEntry::file_name);
    let mut out = Vec::new();
    for e in names {
        let n = e.file_name().to_string_lossy().to_lowercase();
        let wanted = ["license", "licence", "copying", "unlicense"]
            .iter()
            .any(|w| n.starts_with(w));
        if wanted
            && e.path().is_file()
            && let Ok(t) = std::fs::read_to_string(e.path())
        {
            let t = t.replace("\r\n", "\n").trim().to_owned();
            if !t.is_empty() {
                out.push(t);
            }
        }
    }
    out
}

fn third_party_notices(meta: &cargo_metadata::Metadata, version: &str) -> Result<String, String> {
    let pkgs = shipped_packages(meta)?;
    let mut s = String::new();
    let _ = writeln!(s, "AgentMindStudio {version} - third-party notices");
    let _ = writeln!(s, "{}", "=".repeat(60));
    let _ = writeln!(
        s,
        "\nAgentMindStudio is licensed under the Apache License 2.0 (see LICENSE).\n\
         The user interface toolkit Slint is used under the Slint Royalty-free License 2.0\n\
         (see LICENSES\\{SLINT_LICENCE}.md).\n\
         The binary also contains the components below. Each is listed with its licence\n\
         expression, and the licence texts that its package ships follow the list."
    );
    let _ = writeln!(s, "\nPart 1. Components ({})\n", pkgs.len());
    let mut texts: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for p in &pkgs {
        let expr = p
            .license
            .clone()
            .unwrap_or_else(|| "(none declared)".to_owned());
        let slint = expr.contains(SLINT_LICENCE);
        let shown = if slint {
            format!("Slint Royalty-free License 2.0 (from \"{expr}\")")
        } else {
            expr
        };
        let repo = p.repository.clone().unwrap_or_default();
        let _ = writeln!(
            s,
            "{} {} - {shown}{}",
            p.name,
            p.version,
            if repo.is_empty() {
                String::new()
            } else {
                format!(" - {repo}")
            }
        );
        if !slint {
            for t in licence_texts(p) {
                texts
                    .entry(t)
                    .or_default()
                    .push(format!("{} {}", p.name, p.version));
            }
        }
    }
    let _ = writeln!(s, "\nPart 2. Licence texts ({})", texts.len());
    for (i, (t, users)) in texts.iter().enumerate() {
        let _ = writeln!(
            s,
            "\n{}\nText {} - shipped by: {}\n{}\n",
            "-".repeat(60),
            i + 1,
            users.join(", "),
            "-".repeat(60)
        );
        let _ = writeln!(s, "{t}");
    }
    Ok(s.replace('\n', "\r\n"))
}

// ------------------------------------------------------------------------------------ the checks

/// The path of `dumpbin.exe` of the Visual Studio Build Tools, or the one on `PATH`.
fn find_dumpbin() -> Result<PathBuf, String> {
    let pf = std::env::var_os("ProgramFiles(x86)")
        .map(PathBuf::from)
        .unwrap_or_default();
    let vswhere = pf
        .join("Microsoft Visual Studio")
        .join("Installer")
        .join("vswhere.exe");
    let out = Command::new(&vswhere)
        .args(["-products", "*", "-latest", "-property", "installationPath"])
        .output()
        .map_err(|e| format!("vswhere could not start: {e}"))?;
    let install = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
    let msvc = install.join("VC").join("Tools").join("MSVC");
    let mut versions: Vec<_> = std::fs::read_dir(&msvc)
        .map_err(|e| io("the MSVC tools folder", &e))?
        .flatten()
        .map(|e| e.path())
        .collect();
    versions.sort();
    versions
        .iter()
        .rev()
        .map(|v| {
            v.join("bin")
                .join("Hostx64")
                .join("x64")
                .join("dumpbin.exe")
        })
        .find(|p| p.is_file())
        .ok_or_else(|| "dumpbin.exe was not found in the Build Tools".to_owned())
}

/// The DLLs the exe imports, as `dumpbin /dependents` lists them.
fn imports(exe: &Path) -> Result<Vec<String>, String> {
    let dumpbin = find_dumpbin()?;
    let out = Command::new(&dumpbin)
        .arg("/dependents")
        .arg(exe)
        .output()
        .map_err(|e| format!("dumpbin could not start: {e}"))?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let mut dlls = Vec::new();
    let mut on = false;
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with("Image has the following dependencies") {
            on = true;
        } else if l.starts_with("Summary") {
            break;
        } else if on && l.to_lowercase().ends_with(".dll") {
            dlls.push(l.to_owned());
        }
    }
    if dlls.is_empty() {
        return Err(format!("dumpbin listed no dependency:\n{text}"));
    }
    Ok(dlls)
}

/// A system DLL: a Windows API set (`api-ms-win-*`, except the C runtime forwarders) or a file of
/// `System32`. The C runtime (`vcruntime*`, `msvcp*`, `concrt*`, `api-ms-win-crt-*`, `ucrtbase`) is
/// not accepted: the build links it statically.
fn is_allowed_import(dll: &str) -> bool {
    let n = dll.to_lowercase();
    let runtime = [
        "vcruntime",
        "msvcp",
        "concrt",
        "vccorlib",
        "ucrtbase",
        "api-ms-win-crt-",
    ];
    if runtime.iter().any(|p| n.starts_with(p)) {
        return false;
    }
    if n.starts_with("api-ms-win-") {
        return true;
    }
    let root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_default();
    root.join("System32").join(&n).is_file()
}

fn wait_limited(child: &mut Guard, what: &str) -> Result<std::process::ExitStatus, String> {
    let end = Instant::now() + CHILD_LIMIT;
    loop {
        match child.0.try_wait() {
            Ok(Some(s)) => return Ok(s),
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(20)),
            Ok(None) => {
                return Err(format!(
                    "{what} did not end within {} s",
                    CHILD_LIMIT.as_secs()
                ));
            }
            Err(e) => return Err(io(what, &e)),
        }
    }
}

/// One start of the exe, always without a window. Returns `(exit code, stdout, stderr)`.
fn start_no_window(
    exe: &Path,
    args: &[&str],
    data: &Path,
    key: &str,
    temp: &Path,
) -> Result<(i32, String, String), String> {
    start_no_window_env(exe, args, data, key, temp, &[])
}

/// [start_no_window] with more environment variables (a sandbox profile).
fn start_no_window_env(
    exe: &Path,
    args: &[&str],
    data: &Path,
    key: &str,
    temp: &Path,
    extra: &[(&str, &Path)],
) -> Result<(i32, String, String), String> {
    let mut cmd = Command::new(exe);
    for (k, v) in extra {
        cmd.env(k, v);
    }
    cmd.args(args)
        .env("AMS_NO_WINDOW", "1")
        .env("AMS_DATA_DIR", data)
        .env("AMS_INSTANCE_KEY", key)
        .env("TEMP", temp)
        .env("TMP", temp)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = Guard(cmd.spawn().map_err(|e| io("starting ams.exe", &e))?);
    let status = wait_limited(&mut child, "ams.exe")?;
    let read = |p: Option<&mut dyn std::io::Read>| {
        let mut t = String::new();
        if let Some(p) = p {
            let _ = p.read_to_string(&mut t);
        }
        t
    };
    let stdout = read(child.0.stdout.as_mut().map(|s| s as &mut dyn std::io::Read));
    let stderr = read(child.0.stderr.as_mut().map(|s| s as &mut dyn std::io::Read));
    Ok((status.code().unwrap_or(-1), stdout, stderr))
}

/// The AMS folders of the user, as `(path, files with length and modified time)`: they must not be
/// touched by a run that has its own data folder.
fn user_data_state() -> Vec<String> {
    let mut out = Vec::new();
    for var in ["LOCALAPPDATA", "APPDATA"] {
        let dir = std::env::var_os(var)
            .map(PathBuf::from)
            .unwrap_or_default()
            .join("AgentMindStudio");
        let mut files = Vec::new();
        if dir.is_dir() {
            walk_state(&dir, &mut files);
        }
        out.push(format!(
            "{var}\\AgentMindStudio exists={} files={files:?}",
            dir.is_dir()
        ));
    }
    out
}

fn walk_state(dir: &Path, out: &mut Vec<String>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .map(|r| r.flatten().collect())
        .unwrap_or_default();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for e in entries {
        let p = e.path();
        if let Ok(m) = e.metadata() {
            if m.is_dir() {
                walk_state(&p, out);
            } else {
                out.push(format!(
                    "{} {} {:?}",
                    p.display(),
                    m.len(),
                    m.modified().ok()
                ));
            }
        }
    }
}

/// Unzips `zip` into a sandbox path with a space and checks the release form. The sandbox is
/// deleted at the end, whatever the result.
pub fn verify(zip: &Path) -> Result<(), String> {
    let sandbox = std::env::temp_dir().join(format!("ams package check {}", std::process::id()));
    if sandbox.exists() {
        std::fs::remove_dir_all(&sandbox).map_err(|e| io("clearing the sandbox", &e))?;
    }
    let result = verify_in(zip, &sandbox);
    let _ = std::fs::remove_dir_all(&sandbox);
    println!("sandbox deleted: {}", !sandbox.exists());
    result
}

fn verify_in(zip: &Path, sandbox: &Path) -> Result<(), String> {
    println!(
        "== release-form checks of {}",
        zip.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    );
    let unzipped = sandbox.join("unzipped");
    let data = sandbox.join("data");
    let temp = sandbox.join("temp");
    for d in [&unzipped, &data, &temp] {
        std::fs::create_dir_all(d).map_err(|e| io("creating the sandbox", &e))?;
    }
    run_status(
        Command::new("tar")
            .arg("-x")
            .arg("-f")
            .arg(zip)
            .arg("-C")
            .arg(&unzipped),
        "tar -x",
    )?;
    let top: Vec<_> = std::fs::read_dir(&unzipped)
        .map_err(|e| io("unzipped folder", &e))?
        .flatten()
        .collect();
    let folder = match top.as_slice() {
        [one] if one.path().is_dir() => one.path(),
        _ => return Err("the zip must hold exactly one top folder".to_owned()),
    };
    let mut files = Vec::new();
    list_files(&folder, &folder, &mut files)?;
    let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
    for want in [
        "ams.exe",
        "LICENSE",
        "LICENSES/LicenseRef-Slint-Royalty-free-2.0.md",
        "THIRD-PARTY-NOTICES.txt",
        "README.txt",
        "RELEASE-NOTES.txt",
    ] {
        if !names.contains(&want) {
            return Err(format!("the zip lacks {want}"));
        }
    }
    if let Some(bad) = names.iter().find(|n| {
        let l = n.to_lowercase();
        ["sha256", "sha1", "md5", "checksum", ".sig", ".asc"]
            .iter()
            .any(|w| l.contains(w))
    }) {
        return Err(format!("the zip holds a checksum or signature file: {bad}"));
    }
    println!("zip entries: {} ({})", names.len(), names.join(", "));
    println!("sandbox path with a space: {}", sandbox.display());
    let exe = folder.join("ams.exe");

    // 0. no local path in any packaged file
    scan_for_local_paths(&folder, &files)?;

    // 1. the imports
    let dlls = imports(&exe)?;
    println!("imports ({}): {}", dlls.len(), dlls.join(", "));
    let bad: Vec<&String> = dlls.iter().filter(|d| !is_allowed_import(d)).collect();
    if !bad.is_empty() {
        return Err(format!(
            "the exe imports non-system or C runtime DLLs: {bad:?}"
        ));
    }

    // 2. no elevation: the manifest asks for the invoking user's rights
    let bytes = std::fs::read(&exe).map_err(|e| io("reading the exe", &e))?;
    let has = |needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
    if !has(b"asInvoker") || has(b"requireAdministrator") || has(b"highestAvailable") {
        return Err("the manifest of the exe does not ask for asInvoker".to_owned());
    }
    println!("manifest: asInvoker");

    // 3. the starts
    let tree_before = {
        let mut v = Vec::new();
        list_files(&folder, &folder, &mut v)?;
        v
    };
    let user_before = user_data_state();
    let key = format!("pkg{}", std::process::id());
    let (code, out, err) = start_no_window(&exe, &["--version"], &data, &key, &temp)?;
    println!(
        "ams.exe --version: exit {code}, stdout {:?}, stderr {:?}",
        out.trim(),
        err.trim()
    );
    if code != 0 || !out.trim().starts_with("ams ") {
        return Err("--version did not print the version and exit 0".to_owned());
    }
    let (code, out, err) = start_no_window(&exe, &[], &data, &key, &temp)?;
    println!(
        "ams.exe (AMS_NO_WINDOW=1): exit {code}, stdout {:?}, stderr {:?}",
        out.trim(),
        err.trim()
    );
    if code != 0 {
        return Err(format!(
            "the no-window start exited {code} (6 means it ran elevated)"
        ));
    }

    // cold start without a window: process start to exit, median of 5
    let mut times = Vec::new();
    for _ in 0..5 {
        let t = Instant::now();
        let (code, _, _) = start_no_window(&exe, &[], &data, &key, &temp)?;
        times.push(t.elapsed().as_millis());
        if code != 0 {
            return Err(format!("a timed no-window start exited {code}"));
        }
    }
    let mut sorted = times.clone();
    sorted.sort_unstable();
    println!(
        "cold start (AMS_NO_WINDOW=1, start to exit): median {} ms of 5 ({times:?} ms)",
        sorted[2]
    );

    // 4. what was written
    let mut tree_after = Vec::new();
    list_files(&folder, &folder, &mut tree_after)?;
    if tree_before != tree_after {
        return Err("a file appeared or changed beside ams.exe".to_owned());
    }
    println!("beside ams.exe: unchanged ({} files)", tree_after.len());
    let mut in_sandbox = Vec::new();
    list_files(sandbox, sandbox, &mut in_sandbox)?;
    let outside_data: Vec<&str> = in_sandbox
        .iter()
        .map(|(n, _)| n.as_str())
        .filter(|n| {
            !n.starts_with("unzipped/") && !n.starts_with("data/") && !n.starts_with("temp/")
        })
        .collect();
    if !outside_data.is_empty() {
        return Err(format!("files outside the data folder: {outside_data:?}"));
    }
    let data_files: Vec<&str> = in_sandbox
        .iter()
        .map(|(n, _)| n.as_str())
        .filter(|n| n.starts_with("data/"))
        .collect();
    println!(
        "data folder after the starts: {} files ({})",
        data_files.len(),
        data_files.join(", ")
    );
    println!(
        "temp folder after the starts: {} files",
        in_sandbox
            .iter()
            .filter(|(n, _)| n.starts_with("temp/"))
            .count()
    );
    if user_before != user_data_state() {
        return Err("the AMS data folders of the user changed during the run".to_owned());
    }
    println!("%LOCALAPPDATA%\\AgentMindStudio and %APPDATA%\\AgentMindStudio: unchanged");
    upgrade_and_uninstall(zip, &sandbox.join("upgrade"), &key, &temp)?;
    if user_before != user_data_state() {
        return Err("the AMS data folders of the user changed during the upgrade check".to_owned());
    }
    println!("release-form checks: pass");
    Ok(())
}

/// Files below `dir` with their length and a content hash (FNV-1a 64), sorted; `skip` drops a top
/// folder (the log folder, which every start appends to).
fn tree_state(dir: &Path, skip: &str) -> Result<Vec<(String, u64, u64)>, String> {
    let mut files = Vec::new();
    list_files(dir, dir, &mut files)?;
    let mut out = Vec::new();
    for (rel, len) in files {
        if !skip.is_empty() && rel.starts_with(&format!("{skip}/")) {
            continue;
        }
        let bytes = std::fs::read(dir.join(&rel)).map_err(|e| io(&rel, &e))?;
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        out.push((rel, len, h));
    }
    Ok(out)
}

/// Upgrade and uninstall on a sandbox profile (Phase 5): the zip is unzipped as version A into an
/// app folder and started without a window with the sandbox as its profile and data folder, then
/// unzipped again over it as version B (the same binary: an upgrade between two released versions
/// is first checked when a second version exists) and started again, then the app folder is
/// deleted. The client files of the profile and the AMS data folder (snapshots and database, the
/// log folder aside) must stay byte for byte, and the data folder stays for the user to remove.
fn upgrade_and_uninstall(zip: &Path, root: &Path, key: &str, temp: &Path) -> Result<(), String> {
    println!("== upgrade and uninstall on a sandbox profile");
    let profile = root.join("profile");
    let roaming = profile.join("AppData").join("Roaming");
    let local = profile.join("AppData").join("Local");
    let data = local.join("AgentMindStudio");
    let app = root.join("app folder");
    let client_files: [(&str, &str); 3] = [
        (
            ".codex/config.toml",
            "# kept by the user\n[mcp_servers.docs]\nurl = \"https://docs.example.invalid/mcp\"\n",
        ),
        (
            ".kiro/settings/mcp.json",
            "{\n  \"mcpServers\": { \"local\": { \"command\": \"uvx\", \"args\": [\"tool\"] } }\n}\n",
        ),
        (
            ".config/kilo/kilo.jsonc",
            "// kept by the user\n{ \"mcp\": {} }\n",
        ),
    ];
    for (rel, text) in client_files {
        let p = profile.join(rel);
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).map_err(|e| io("creating the sandbox profile", &e))?;
        }
        std::fs::write(&p, text).map_err(|e| io(rel, &e))?;
    }
    // what an earlier version left in the data folder: a database and a snapshot
    let snap = data.join("snapshots").join("op-0001");
    std::fs::create_dir_all(&snap).map_err(|e| io("creating the data folder", &e))?;
    std::fs::write(snap.join("manifest.json"), "{\"files\":1}\n")
        .map_err(|e| io("manifest", &e))?;
    std::fs::write(snap.join("0.bin"), "# kept by the user\n").map_err(|e| io("snapshot", &e))?;
    std::fs::write(data.join("ams.db"), b"database of an earlier start")
        .map_err(|e| io("database", &e))?;
    std::fs::create_dir_all(&roaming).map_err(|e| io("roaming", &e))?;
    std::fs::create_dir_all(&app).map_err(|e| io("app folder", &e))?;
    let env: [(&str, &Path); 4] = [
        ("USERPROFILE", &profile),
        ("HOME", &profile),
        ("APPDATA", &roaming),
        ("LOCALAPPDATA", &local),
    ];
    let profile_before = tree_state(&profile, "AppData")?;
    let data_before = tree_state(&data, "logs")?;
    let start = |label: &str| -> Result<(), String> {
        let exe = std::fs::read_dir(&app)
            .map_err(|e| io("app folder", &e))?
            .flatten()
            .map(|e| e.path().join("ams.exe"))
            .find(|p| p.is_file())
            .ok_or("the app folder holds no exe")?;
        let (code, _, err) = start_no_window_env(&exe, &[], &data, key, temp, &env)?;
        if code != 0 {
            return Err(format!(
                "{label}: the no-window start exited {code}: {}",
                err.trim()
            ));
        }
        Ok(())
    };
    let unzip = || {
        run_status(
            Command::new("tar")
                .arg("-x")
                .arg("-f")
                .arg(zip)
                .arg("-C")
                .arg(&app),
            "tar -x",
        )
    };
    let same = |label: &str| -> Result<(), String> {
        if tree_state(&profile, "AppData")? != profile_before {
            return Err(format!(
                "{label}: a client file of the sandbox profile changed"
            ));
        }
        if tree_state(&data, "logs")? != data_before {
            return Err(format!("{label}: the AMS data folder changed"));
        }
        Ok(())
    };
    unzip()?;
    start("version A")?;
    same("version A")?;
    println!(
        "version A: unzipped and started, {} client files and {} data files unchanged",
        profile_before.len(),
        data_before.len()
    );
    unzip()?;
    start("version B")?;
    same("version B")?;
    println!("version B (the same binary) unzipped over A and started: unchanged");
    std::fs::remove_dir_all(&app).map_err(|e| io("deleting the app folder", &e))?;
    same("after the app folder was deleted")?;
    if !data.join("ams.db").is_file() || !snap.join("manifest.json").is_file() {
        return Err("the data folder was removed with the app folder".to_owned());
    }
    println!(
        "uninstall: app folder deleted, client files unchanged, the data folder stays ({} files)",
        tree_state(&data, "")?.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scan_finds_ascii_utf16_and_mixed_case_hits_and_nothing_else() {
        let needles = vec![("root".to_owned(), "c:\\work\\ams".to_owned())];
        let mut data = b"xx C:\\Work\\AMS\\src\\a.rs yy".to_vec();
        data.extend("c:\\work\\ams".encode_utf16().flat_map(u16::to_le_bytes));
        let hits = count_hits(&data, &needles);
        assert_eq!(hits, vec![("root".to_owned(), 2)]);
        assert!(count_hits(b"/ams-src/a.rs", &needles).is_empty());
    }

    #[test]
    fn the_c_runtime_is_never_an_allowed_import() {
        for dll in [
            "VCRUNTIME140.dll",
            "VCRUNTIME140_1.dll",
            "MSVCP140.dll",
            "api-ms-win-crt-runtime-l1-1-0.dll",
            "ucrtbase.dll",
        ] {
            assert!(!is_allowed_import(dll), "{dll}");
        }
    }

    #[test]
    fn windows_api_sets_and_system_files_are_allowed() {
        assert!(is_allowed_import("api-ms-win-core-synch-l1-2-0.dll"));
        assert!(is_allowed_import("KERNEL32.dll"));
        assert!(!is_allowed_import("not-a-windows-file.dll"));
    }
}
