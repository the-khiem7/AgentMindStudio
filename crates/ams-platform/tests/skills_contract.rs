//! The pinned runner contract test (GT-08, AMS-D53, AMS-D60): it pins the behaviour of `skills` 1.11.0 that
//! AMS relies on. It fails when a pin change alters the version string, a JSON key, an exit code, the staging
//! layout or the agent-to-folder mapping. Offline: the runner is installed from the local package cache into
//! a sandbox and every source is a local folder. It runs in `cargo xtask check` and on every pin change.
//! The text parsers are pinned by the captures of `ams-core` (`tests/skills_parse.rs`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod skills_common;

use std::collections::BTreeSet;
use std::path::Path;

use ams_core::skills::command::PIN;
use ams_core::skills::port::{SkillsRunnerPort, Telemetry};
use serde_json::Value;
use skills_common::*;

fn keys(v: &Value) -> BTreeSet<String> {
    v.as_object().expect("object").keys().cloned().collect()
}

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

fn json(text: &str) -> Value {
    serde_json::from_str(text.trim()).unwrap_or_else(|e| panic!("not JSON ({e}): {text}"))
}

/// Entries below a root, relative, sorted, without links.
fn list_rel(root: &Path) -> Vec<String> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) {
        if let Ok(rd) = std::fs::read_dir(dir) {
            for e in rd.flatten() {
                let p = e.path();
                let rel = p
                    .strip_prefix(base)
                    .unwrap()
                    .display()
                    .to_string()
                    .replace('\\', "/");
                out.push(rel);
                if p.is_dir() {
                    walk(base, &p, out);
                }
            }
        }
    }
    let mut v = Vec::new();
    walk(root, root, &mut v);
    v.sort();
    v
}

struct Stage {
    sb: ams_platform::sandbox::Sandbox,
    gw: ams_platform::skills::SkillsGateway,
    id: ams_core::skills::port::StageId,
    _r: std::sync::Arc<SharedRunner>,
}

fn stage(label: &str) -> Stage {
    let r = shared_runner();
    let sb = ams_platform::sandbox::Sandbox::new(label);
    let gw = gateway(&r.dir, &sb.p("scratch"), &[]);
    std::fs::create_dir_all(sb.p("scratch")).unwrap();
    let id = gw.begin(label, Telemetry::Off).unwrap();
    Stage { sb, gw, id, _r: r }
}

impl Stage {
    fn run(&self, args: &[&str]) -> (Option<i32>, String, String) {
        let o = raw_run(&self.gw, self.id, args, 60);
        (
            o.code,
            self.gw.redact(&text(&o.stdout)),
            self.gw.redact(&text(&o.stderr)),
        )
    }
    fn home(&self) -> std::path::PathBuf {
        self.gw.staged_home(self.id).unwrap()
    }
    fn src(&self) -> std::path::PathBuf {
        self.gw
            .staged_root(self.id)
            .unwrap()
            .join("src")
            .join("pkg")
    }
}

#[test]
fn pin_is_1_11_0_in_package_and_in_version_output() {
    assert_eq!(PIN, "1.11.0");
    let s = stage("contract-version");
    let pkg = std::fs::read_to_string(
        s.gw.config()
            .runner_dir
            .join("node_modules/skills/package.json"),
    )
    .unwrap();
    assert!(
        pkg.contains("\"version\": \"1.11.0\""),
        "package version drifted"
    );
    let (code, out, _) = s.run(&["--version"]);
    assert_eq!(code, Some(0));
    assert_eq!(out.trim(), "1.11.0");
    let _ = &s.sb;
}

#[test]
fn add_ls_and_lock_shapes_and_staging_layout() {
    let s = stage("contract-add");
    benign(&s.src().join("demo-skill"), "demo-skill");
    let src = s.src().display().to_string();

    // add --json: one array entry per skill, with exactly these keys
    let (code, out, err) = s.run(&[
        "add", &src, "-g", "-y", "--json", "--copy", "--agent", "codex",
    ]);
    assert_eq!(code, Some(0), "{err}");
    let v = json(&out);
    let first = &v.as_array().expect("array")[0];
    assert_eq!(
        keys(first),
        set(&[
            "name", "status", "source", "ref", "hash", "path", "scope", "agents", "mode",
            "security"
        ])
    );
    assert_eq!(first["status"], "installed");
    assert_eq!(first["mode"], "copy");
    assert_eq!(first["scope"], "global");
    assert_eq!(first["name"], "demo-skill");
    assert!(
        first["security"].is_null(),
        "local sources carry no security audit"
    );
    assert_eq!(first["hash"].as_str().map(str::len), Some(64));

    // staging layout: the lock and the skill folder under the shared agents root, and nothing else
    let files = list_rel(&s.home());
    let expect = [
        ".agents",
        ".agents/.skill-lock.json",
        ".agents/skills",
        ".agents/skills/demo-skill",
        ".agents/skills/demo-skill/SKILL.md",
        ".agents/skills/demo-skill/notes.txt",
        ".agents/skills/demo-skill/references",
        ".agents/skills/demo-skill/references/style.md",
    ];
    assert_eq!(files, expect, "staging layout drifted");

    // lock file: version 3, `dismissed` and `skills`, entry keys
    let lock = json(&std::fs::read_to_string(s.home().join(".agents/.skill-lock.json")).unwrap());
    assert_eq!(keys(&lock), set(&["dismissed", "skills", "version"]));
    assert_eq!(lock["version"], 3);
    assert_eq!(
        keys(&lock["skills"]["demo-skill"]),
        set(&[
            "installMode",
            "installedAt",
            "skillFolderHash",
            "source",
            "sourceType",
            "sourceUrl",
            "updatedAt"
        ])
    );
    assert_eq!(lock["skills"]["demo-skill"]["sourceType"], "local");

    // ls -g --json: keys of every entry; our entry is tracked
    let (code, out, err) = s.run(&["ls", "-g", "--json"]);
    assert_eq!(code, Some(0), "{err}");
    let v = json(&out);
    let ours = v
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["name"] == "demo-skill")
        .expect("installed skill listed");
    assert_eq!(
        keys(ours),
        set(&[
            "name",
            "path",
            "scope",
            "agents",
            "source",
            "sourceUrl",
            "sourceType",
            "renamedFrom",
            "status"
        ])
    );
    assert_eq!(ours["status"], "tracked");
    for e in v.as_array().unwrap() {
        assert_eq!(keys(e), keys(ours), "every ls entry has the same keys");
    }

    // exit codes: a missing source 1 with a JSON failure entry, an unknown command 1 with a coded line, remove of a missing name 0
    let missing =
        s.gw.staged_root(s.id)
            .unwrap()
            .join("src")
            .join("nope")
            .display()
            .to_string();
    let (code, out, err) = s.run(&["add", &missing, "-g", "-y", "--json"]);
    assert_eq!(code, Some(1));
    let v = json(&out);
    assert_eq!(v[0]["status"], "failed");
    assert!(
        v[0]["error"]
            .as_str()
            .unwrap()
            .starts_with("Local path does not exist")
    );
    assert!(err.contains("[SKILLS_LOCAL_PATH_NOT_FOUND]"), "{err}");
    let (code, out, err) = s.run(&["bogus"]);
    assert_eq!(code, Some(1));
    assert!(err.contains("[SKILLS_UNKNOWN_COMMAND]") || out.contains("[SKILLS_UNKNOWN_COMMAND]"));
    let (code, _, _) = s.run(&["remove", "no-such-skill", "-g", "-y"]);
    assert_eq!(code, Some(0), "remove of an unknown name exits 0");
    let (code, _, _) = s.run(&["use", "no-such-skill", "-g"]);
    assert_eq!(code, Some(1));
}

#[test]
fn agent_to_folder_mapping_is_pinned() {
    // The shared agents root serves its readers; Kiro and Claude have their own roots (AMS-D52).
    for (agent, rel) in [
        ("codex", ".agents/skills"),
        ("kilo", ".agents/skills"),
        ("github-copilot", ".agents/skills"),
        ("kiro-cli", ".kiro/skills"),
        ("claude-code", ".claude/skills"),
    ] {
        let s = stage("contract-agent");
        benign(&s.src(), "demo-skill");
        for d in [
            ".kilo",
            ".kilocode",
            ".copilot",
            ".kiro",
            ".claude",
            ".codex",
        ] {
            std::fs::create_dir_all(s.home().join(d)).unwrap();
        }
        let (code, _, err) = s.run(&[
            "add",
            &s.src().display().to_string(),
            "-g",
            "-y",
            "--json",
            "--copy",
            "--agent",
            agent,
        ]);
        assert_eq!(code, Some(0), "{agent}: {err}");
        assert!(
            s.home().join(rel).join("demo-skill/SKILL.md").is_file(),
            "{agent} did not write {rel}"
        );
        for o in [
            ".agents/skills",
            ".kiro/skills",
            ".claude/skills",
            ".kilo/skills",
            ".copilot/skills",
        ]
        .into_iter()
        .filter(|p| *p != rel)
        {
            assert!(
                !s.home().join(o).join("demo-skill").exists(),
                "{agent} also wrote {o}"
            );
        }
    }
}

#[test]
fn text_output_anchors_hold() {
    // Anchors the text parsers depend on; the parsers themselves are tested on captures in `ams-core`.
    let s = stage("contract-text");
    benign(&s.src(), "demo-skill");
    let src = s.src().display().to_string();
    assert_eq!(
        s.run(&["add", &src, "-g", "-y", "--copy", "--agent", "codex"])
            .0,
        Some(0)
    );
    let (code, out, _) = s.run(&["check"]);
    assert_eq!(code, Some(0));
    assert!(out.contains("cannot be checked automatically"), "{out}");
    let (code, out, _) = s.run(&["remove", "demo-skill", "-g", "-y"]);
    assert_eq!(code, Some(0));
    assert!(out.contains("Successfully removed 1 skill"), "{out}");
    assert!(!s.home().join(".agents/skills/demo-skill").exists());
}

#[test]
fn the_telemetry_opt_out_variables_are_the_ones_the_source_reads() {
    // The 1.11.0 source reads these two variables; a runner update that reads another is caught here.
    let r = shared_runner();
    let dist = r.dir.join("node_modules/skills/dist");
    let mut all = String::new();
    for d in [dist.clone(), dist.join("_chunks")] {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            if e.path().extension().is_some_and(|x| x == "mjs") {
                all.push_str(&std::fs::read_to_string(e.path()).unwrap());
            }
        }
    }
    for (var, _) in ams_core::skills::command::TELEMETRY_OFF_ENV {
        assert!(
            all.contains(&format!("process.env.{var}")),
            "{var} is not read by the pinned runner"
        );
    }
    assert!(all.contains("--no-telemetry"));
}
