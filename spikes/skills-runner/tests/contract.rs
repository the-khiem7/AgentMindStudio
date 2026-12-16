//! Runner contract test (GT-08, AMS-D53): pins the behaviour of `skills` 1.11.0 that AMS relies on.
//! It fails when a pin change alters the version string, a JSON key, an exit code, the staging layout or the
//! agent-to-folder mapping. Offline: it uses a local folder source only. Run on every pin change:
//! `cargo test --release --test contract`.
mod support;
use ams_skills_gateway::runner::PIN;
use serde_json::Value;
use std::collections::BTreeSet;
use support::*;

fn keys(v: &Value) -> BTreeSet<String> {
    v.as_object().expect("object").keys().cloned().collect()
}

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn json(text: &str) -> Value {
    serde_json::from_str(text.trim()).unwrap_or_else(|e| panic!("not JSON ({e}): {text}"))
}

#[test]
fn pin_is_1_11_0_in_package_and_in_version_output() {
    assert_eq!(PIN, "1.11.0");
    let st = Staging::new("contract-version", &ensure_runner()).unwrap();
    let pkg = std::fs::read_to_string(st.runner.join("node_modules/skills/package.json")).unwrap();
    assert!(pkg.contains("\"version\": \"1.11.0\""), "package version drifted");
    let r = Gateway::new(&st).skills(&["--version"], 30);
    assert_eq!(r.exit(), Some(0));
    assert_eq!(r.out.trim(), "1.11.0");
    st.remove();
}

#[test]
fn add_ls_and_lock_shapes_and_staging_layout() {
    let st = Staging::new("contract-add", &ensure_runner()).unwrap();
    let gw = Gateway::new(&st);
    let src = st.p("src").join("pkg");
    benign(&src.join("demo-skill"), "demo-skill");
    let s = src.display().to_string();

    // add --json: one array entry per skill, with exactly these keys
    let r = gw.skills(&["add", &s, "-g", "-y", "--json", "--copy", "--agent", "codex"], 60);
    assert_eq!(r.exit(), Some(0), "{}", r.err);
    let v = json(&r.out);
    let first = &v.as_array().expect("array")[0];
    assert_eq!(keys(first), set(&["name", "status", "source", "ref", "hash", "path", "scope", "agents", "mode", "security"]));
    assert_eq!(first["status"], "installed");
    assert_eq!(first["mode"], "copy");
    assert_eq!(first["scope"], "global");
    assert_eq!(first["name"], "demo-skill");
    assert!(first["security"].is_null(), "local sources carry no security audit");
    assert_eq!(first["hash"].as_str().map(str::len), Some(64));

    // staging layout: the lock and the skill folder under the shared agents root, and nothing else
    let files: Vec<String> = list_rel(&st.home()).into_iter().filter(|p| !p.contains("[link]")).map(|p| p.replace('\\', "/")).collect();
    let expect = [".agents", ".agents/.skill-lock.json", ".agents/skills", ".agents/skills/demo-skill", ".agents/skills/demo-skill/SKILL.md", ".agents/skills/demo-skill/notes.txt", ".agents/skills/demo-skill/references", ".agents/skills/demo-skill/references/style.md"];
    assert_eq!(files, expect, "staging layout drifted");

    // lock file: version 3, `dismissed` and `skills`, entry keys
    let lock = lock_of(&st);
    assert_eq!(keys(&lock), set(&["dismissed", "skills", "version"]));
    assert_eq!(lock["version"], 3);
    assert_eq!(keys(&lock["skills"]["demo-skill"]), set(&["installMode", "installedAt", "skillFolderHash", "source", "sourceType", "sourceUrl", "updatedAt"]));
    assert_eq!(lock["skills"]["demo-skill"]["sourceType"], "local");

    // ls -g --json: keys of every entry; our entry is tracked
    let r = gw.skills(&["ls", "-g", "--json"], 60);
    assert_eq!(r.exit(), Some(0), "{}", r.err);
    let v = json(&r.out);
    let ours = v.as_array().unwrap().iter().find(|e| e["name"] == "demo-skill").expect("installed skill listed");
    assert_eq!(keys(ours), set(&["name", "path", "scope", "agents", "source", "sourceUrl", "sourceType", "renamedFrom", "status"]));
    assert_eq!(ours["status"], "tracked");
    for e in v.as_array().unwrap() {
        assert_eq!(keys(e), keys(ours), "every ls entry has the same keys");
    }

    // exit codes: missing source 1 with a JSON failure entry, unknown command 1 with a coded line, remove of a missing name 0
    let r = gw.skills(&["add", &st.p("src").join("nope").display().to_string(), "-g", "-y", "--json"], 60);
    assert_eq!(r.exit(), Some(1));
    let v = json(&r.out);
    assert_eq!(v[0]["status"], "failed");
    assert!(v[0]["error"].as_str().unwrap().starts_with("Local path does not exist"));
    assert!(r.err.contains("[SKILLS_LOCAL_PATH_NOT_FOUND]"), "{}", r.err);
    let r = gw.skills(&["bogus"], 30);
    assert_eq!(r.exit(), Some(1));
    assert!(r.err.contains("[SKILLS_UNKNOWN_COMMAND]") || r.out.contains("[SKILLS_UNKNOWN_COMMAND]"));
    let r = gw.skills(&["remove", "no-such-skill", "-g", "-y"], 30);
    assert_eq!(r.exit(), Some(0), "remove of an unknown name exits 0");
    let r = gw.skills(&["use", "no-such-skill", "-g"], 30);
    assert_eq!(r.exit(), Some(1));
    st.remove();
}

#[test]
fn agent_to_folder_mapping_is_pinned() {
    // The shared agents root serves its readers; Kiro and Claude have their own roots (AMS-D52).
    let rd = ensure_runner();
    for (agent, rel) in [("codex", ".agents/skills"), ("kilo", ".agents/skills"), ("github-copilot", ".agents/skills"), ("kiro-cli", ".kiro/skills"), ("claude-code", ".claude/skills")] {
        let st = Staging::new("contract-agent", &rd).unwrap();
        let src = st.p("src").join("pkg");
        benign(&src, "demo-skill");
        for d in [".kilo", ".kilocode", ".copilot", ".kiro", ".claude", ".codex"] {
            std::fs::create_dir_all(st.home().join(d)).unwrap();
        }
        let r = Gateway::new(&st).skills(&["add", &src.display().to_string(), "-g", "-y", "--json", "--copy", "--agent", agent], 60);
        assert_eq!(r.exit(), Some(0), "{agent}: {}", r.err);
        assert!(st.home().join(rel).join("demo-skill/SKILL.md").is_file(), "{agent} did not write {rel}");
        let other: Vec<&str> = [".agents/skills", ".kiro/skills", ".claude/skills", ".kilo/skills", ".copilot/skills"].into_iter().filter(|p| *p != rel).collect();
        for o in other {
            assert!(!st.home().join(o).join("demo-skill").exists(), "{agent} also wrote {o}");
        }
        st.remove();
    }
}

#[test]
fn text_output_anchors_hold() {
    // Anchors the text parsers depend on; the parsers themselves are tested on captures in tests/captures.rs.
    let st = Staging::new("contract-text", &ensure_runner()).unwrap();
    let gw = Gateway::new(&st);
    let src = st.p("src").join("pkg");
    benign(&src, "demo-skill");
    let s = src.display().to_string();
    assert_eq!(gw.skills(&["add", &s, "-g", "-y", "--copy", "--agent", "codex"], 60).exit(), Some(0));
    let r = gw.skills(&["check"], 60);
    assert_eq!(r.exit(), Some(0));
    assert!(r.out.contains("cannot be checked automatically"), "{}", r.out);
    let r = gw.skills(&["remove", "demo-skill", "-g", "-y"], 60);
    assert_eq!(r.exit(), Some(0));
    assert!(r.out.contains("Successfully removed 1 skill"), "{}", r.out);
    assert!(!st.home().join(".agents/skills/demo-skill").exists());
    st.remove();
}
