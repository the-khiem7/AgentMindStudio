//! H6 app-data layout. Run: cargo test --release --test h6_layout -- --nocapture
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, PartialEq)]
pub enum PathsError {
    PortableDirNotWritable,
}

pub struct AppPaths {
    pub root: PathBuf,
    pub portable: bool,
}

impl AppPaths {
    /// Read by `main` only: portable when the marker sits beside the executable.
    pub fn resolve(exe_dir: &Path, local_app_data_root: &Path) -> Result<AppPaths, PathsError> {
        if exe_dir.join("ams.portable").exists() {
            let probe = exe_dir.join(".ams-write-probe");
            return match std::fs::write(&probe, b"x") {
                Ok(()) => {
                    let _ = std::fs::remove_file(&probe);
                    Ok(AppPaths { root: exe_dir.join("data"), portable: true })
                }
                Err(_) => Err(PathsError::PortableDirNotWritable),
            };
        }
        Ok(AppPaths { root: local_app_data_root.to_path_buf(), portable: false })
    }
    pub fn db(&self) -> PathBuf { self.root.join("data").join("ams.db") }
    pub fn snapshots(&self) -> PathBuf { self.root.join("data").join("snapshots") }
    pub fn logs(&self) -> PathBuf { self.root.join("logs") }
}

fn scrub(p: &Path) -> String {
    let s = p.to_string_lossy().into_owned();
    let mut out = s;
    for (var, ph) in [("LOCALAPPDATA", "%LOCALAPPDATA%"), ("APPDATA", "%APPDATA%")] {
        if let Ok(v) = std::env::var(var) {
            out = out.replacen(&v, ph, 1);
        }
    }
    out
}

#[test]
fn h6_project_dirs() {
    let pd = directories::ProjectDirs::from("", "", "AgentMindStudio").unwrap();
    println!("RESULT H6.1 data_local_dir() = {}", scrub(pd.data_local_dir()));
    println!("RESULT H6.1 data_dir()       = {}", scrub(pd.data_dir()));
    println!("RESULT H6.1 config_local_dir() = {}", scrub(pd.config_local_dir()));
    println!("RESULT H6.1 config_dir()       = {}", scrub(pd.config_dir()));
    println!("RESULT H6.1 cache_dir() = {}; state_dir() = {:?}; runtime_dir() = {:?}", scrub(pd.cache_dir()), pd.state_dir(), pd.runtime_dir());
    let local = std::env::var("LOCALAPPDATA").unwrap();
    let roaming = std::env::var("APPDATA").unwrap();
    assert!(pd.data_local_dir().starts_with(&local));
    assert!(pd.data_dir().starts_with(&roaming));
    assert!(!pd.data_local_dir().starts_with(&roaming));
    println!("RESULT H6.2 data_local_dir() starts with %LOCALAPPDATA%: true; data_dir() starts with %APPDATA% (roaming): true");
}

#[test]
fn h6_portable_marker_and_isolation() {
    let td = tempfile::tempdir().unwrap();
    let exe_dir = td.path().join("portable");
    std::fs::create_dir(&exe_dir).unwrap();
    // no marker: installed layout
    let r = AppPaths::resolve(&exe_dir, &td.path().join("local")).unwrap();
    println!("RESULT H6.3a no marker -> portable={}", r.portable);
    assert!(!r.portable);
    // marker, writable
    std::fs::write(exe_dir.join("ams.portable"), "").unwrap();
    let r = AppPaths::resolve(&exe_dir, &td.path().join("local")).unwrap();
    println!("RESULT H6.3b marker + writable folder -> portable={} root is below the executable folder={}", r.portable, r.root.starts_with(&exe_dir));
    assert!(r.portable);
    // marker, folder not writable (deny add-file on the scratch directory only)
    let user = std::env::var("USERNAME").unwrap();
    let o = Command::new("icacls").arg(&exe_dir).args(["/deny", &format!("{user}:(WD,AD)")]).output().unwrap();
    assert!(o.status.success());
    let r = AppPaths::resolve(&exe_dir, &td.path().join("local"));
    let _ = Command::new("icacls").arg(&exe_dir).args(["/remove:d", &user]).output();
    println!("RESULT H6.3c marker + folder denied for writes (icacls deny on the scratch directory, then removed) -> {:?}", r.as_ref().map(|p| p.portable));
    assert_eq!(r.err(), Some(PathsError::PortableDirNotWritable));
    // guard: nothing resolves outside the test TempDir
    let paths = AppPaths::resolve(&td.path().join("nomarker"), &td.path().join("local")).unwrap();
    for p in [paths.db(), paths.snapshots(), paths.logs()] {
        assert!(p.starts_with(td.path()), "{p:?} escapes the test TempDir");
    }
    println!("RESULT H6.4 guard: db, snapshots and logs paths built from an injected root all start with the test TempDir: true");
}
