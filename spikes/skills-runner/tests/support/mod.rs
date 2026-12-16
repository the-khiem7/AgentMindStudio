#![allow(dead_code)]
//! Shared helpers for the gate and contract tests: sandbox folders under the temp folder, package builders,
//! and the pinned runner folder (installed once with `--ignore-scripts`, reused).

use std::path::{Path, PathBuf};
use std::process::Command;

pub use ams_skills_gateway::runner::*;

/// A sandbox folder under the temp folder, removed on drop.
pub struct Tmp(pub PathBuf);

impl Tmp {
    pub fn new(label: &str) -> Self {
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let p = std::env::temp_dir().join(format!("ams-gt08t-{label}-{stamp}"));
        std::fs::create_dir_all(&p).unwrap();
        Tmp(p)
    }
    pub fn p(&self, s: &str) -> PathBuf {
        self.0.join(s)
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        if self.0.starts_with(std::env::temp_dir()) {
            remove_tree(&self.0);
        }
    }
}

pub fn write(p: &Path, text: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

pub fn skill(dir: &Path, name: &str, extra_fm: &str, body: &str) {
    write(&dir.join("SKILL.md"), &format!("---\nname: {name}\ndescription: Synthetic skill for gate checks.\n{extra_fm}---\n{body}\n"));
}

/// A benign package: one skill, a reference file and a nested folder.
pub fn benign(dir: &Path, name: &str) {
    skill(dir, name, "", "Use this skill to summarize meeting notes.");
    write(&dir.join("references/style.md"), "# Style\nShort sentences.\n");
    write(&dir.join("notes.txt"), "plain notes\n");
}

pub fn mklink(kind: &str, link: &Path, target: &Path) -> bool {
    Command::new("cmd").args(["/C", "mklink", kind, &link.display().to_string().replace('/', "\\"), &target.display().to_string().replace('/', "\\")]).output().map(|o| o.status.success()).unwrap_or(false)
}

pub fn runner_dir() -> PathBuf {
    std::env::var_os("GT08_RUNNER").map(PathBuf::from).unwrap_or_else(|| std::env::temp_dir().join("ams-gt08-runner"))
}

/// The pinned runner folder; installs `skills@1.11.0` with `--ignore-scripts` when it is missing.
pub fn ensure_runner() -> PathBuf {
    let rd = runner_dir();
    let pj = rd.join("node_modules/skills/package.json");
    let ok = std::fs::read_to_string(&pj).map(|t| t.contains(&format!("\"version\": \"{PIN}\""))).unwrap_or(false);
    if !ok && std::env::var_os("GT08_RUNNER").is_none() {
        std::fs::create_dir_all(&rd).unwrap();
        std::fs::write(rd.join("package.json"), "{\n  \"dependencies\": { \"skills\": \"1.11.0\" }\n}\n").unwrap();
        let st = Command::new("cmd").args(["/C", "npm", "install", "--ignore-scripts", "--no-audit", "--no-fund"]).current_dir(&rd).status().expect("npm");
        assert!(st.success(), "npm install of the pinned runner failed");
    }
    rd
}

pub fn lock_of(st: &Staging) -> serde_json::Value {
    std::fs::read_to_string(st.home().join(".agents/.skill-lock.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}
