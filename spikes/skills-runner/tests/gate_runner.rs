//! Gate tests after the runner: the real pinned CLI installs into a staged profile and `post_check` compares the result
//! with what `pre_check` approved. Runs in sandboxes under the temp folder; the real profile is never touched.
mod support;
use ams_skills_gateway::gate::*;
use std::path::PathBuf;
use support::*;

struct Case {
    st: Staging,
    gw_src: PathBuf,
}

fn staged(label: &str) -> Case {
    let st = Staging::new(label, &ensure_runner()).unwrap();
    let gw_src = st.p("src").join("pkg");
    Case { st, gw_src }
}

fn add(c: &Case, extra: &[&str]) -> Run {
    let gw = Gateway::new(&c.st);
    let src = c.gw_src.display().to_string();
    let mut args = vec!["add", src.as_str(), "-g", "-y", "--json"];
    args.extend_from_slice(extra);
    gw.skills(&args, 60)
}

const COPY_CODEX: &[&str] = &["--copy", "--agent", "codex"];

fn view<'a>(c: &'a Case, outside: &'a [(PathBuf, String)], own: &'a [&'a str]) -> StagedView<'a> {
    // `home` outlives the call through the leaked path; tests are short-lived
    let home: &'a std::path::Path = Box::leak(c.st.home().into_boxed_path());
    StagedView { home, skill_roots: &[".agents/skills", ".kiro/skills"], lock: ".agents/.skill-lock.json", lock_required: true, allowed_top: &[".agents", ".kiro"], outside, own_links: own }
}

fn approve(src: &std::path::Path) -> Approved {
    let r = pre_check(src, &InstalledSet::default(), &Caps::default());
    assert!(r.report.clean(), "{:?}", r.report);
    r.approved.unwrap()
}

#[test]
fn benign_install_passes_the_post_gate() {
    let c = staged("post-ok");
    benign(&c.gw_src, "meeting-notes");
    let ap = approve(&c.gw_src);
    let decoy = c.st.p("decoy");
    write(&decoy.join("canary.txt"), "canary");
    let outside = vec![(decoy.clone(), fingerprint_tree(&decoy))];
    let run = add(&c, COPY_CODEX);
    assert_eq!(run.exit(), Some(0), "{}", run.err);
    let rep = post_check(&ap, &view(&c, &outside, &[]));
    assert!(rep.clean(), "{:?} files={:?}", rep, list_rel(&c.st.home()));
    assert!(lock_of(&c.st)["skills"].get("meeting-notes").is_some());
    c.st.remove();
}

#[test]
fn tampered_staged_file_is_caught() {
    let c = staged("post-tamper");
    benign(&c.gw_src, "demo");
    let ap = approve(&c.gw_src);
    assert_eq!(add(&c, COPY_CODEX).exit(), Some(0));
    let d = c.st.home().join(".agents/skills/demo");
    std::fs::write(d.join("notes.txt"), "changed after the runner\n").unwrap();
    std::fs::write(d.join("injected.md"), "x").unwrap();
    std::fs::remove_file(d.join("references/style.md")).unwrap();
    let rep = post_check(&ap, &view(&c, &[], &[]));
    assert!(rep.has(Code::StagedChangedFile) && rep.has(Code::StagedExtraFile) && rep.has(Code::StagedMissingFile), "{:?}", rep);
    assert!(rep.blocked());
    c.st.remove();
}

#[test]
fn missing_lock_entry_is_caught() {
    let c = staged("post-lock");
    benign(&c.gw_src, "demo");
    let ap = approve(&c.gw_src);
    assert_eq!(add(&c, COPY_CODEX).exit(), Some(0));
    // the S3-4 shape: the skill is installed and the lock does not list it
    let lp = c.st.home().join(".agents/.skill-lock.json");
    let mut v = lock_of(&c.st);
    v["skills"].as_object_mut().unwrap().remove("demo");
    std::fs::write(&lp, serde_json::to_string(&v).unwrap()).unwrap();
    assert!(post_check(&ap, &view(&c, &[], &[])).has(Code::LockEntryMissing));
    std::fs::remove_file(&lp).unwrap();
    assert!(post_check(&ap, &view(&c, &[], &[])).has(Code::LockMissing));
    c.st.remove();
}

#[test]
fn write_outside_staging_is_caught() {
    let c = staged("post-outside");
    benign(&c.gw_src, "demo");
    let ap = approve(&c.gw_src);
    let decoy = c.st.p("decoy");
    write(&decoy.join("canary.txt"), "canary");
    let outside = vec![(decoy.clone(), fingerprint_tree(&decoy))];
    assert_eq!(add(&c, COPY_CODEX).exit(), Some(0));
    assert!(post_check(&ap, &view(&c, &outside, &[])).clean());
    write(&decoy.join("pwned.txt"), "written outside");
    assert!(post_check(&ap, &view(&c, &outside, &[])).has(Code::OutsideWrite));
    c.st.remove();
}

#[test]
fn unapproved_folder_and_unexpected_location_are_caught() {
    let c = staged("post-extra");
    benign(&c.gw_src, "demo");
    let ap = approve(&c.gw_src);
    assert_eq!(add(&c, COPY_CODEX).exit(), Some(0));
    write(&c.st.home().join(".agents/skills/pwned-other/SKILL.md"), "x");
    write(&c.st.home().join("elsewhere/file.txt"), "x");
    let rep = post_check(&ap, &view(&c, &[], &[]));
    assert!(rep.has(Code::UnapprovedFolder) && rep.has(Code::UnexpectedLocation), "{:?}", rep);
    c.st.remove();
}

#[test]
fn runner_made_link_is_caught_unless_it_is_ours() {
    let c = staged("post-link");
    benign(&c.gw_src, "demo");
    let ap = approve(&c.gw_src);
    // link mode: the runner puts a junction in the Kiro root that points at the canonical copy
    let run = add(&c, &["--agent", "codex", "kiro-cli"]);
    assert_eq!(run.exit(), Some(0), "{}", run.err);
    let kiro = c.st.home().join(".kiro/skills/demo");
    let is_link = std::fs::symlink_metadata(&kiro).map(|m| std::os::windows::fs::MetadataExt::file_attributes(&m) & 0x400 != 0).unwrap_or(false);
    let rep = post_check(&ap, &view(&c, &[], &[]));
    if is_link {
        assert!(rep.has(Code::StagedLink), "{:?}", rep);
        assert!(post_check(&ap, &view(&c, &[], &[".kiro/skills/demo"])).clean());
    } else {
        // a copy in the Kiro root is compared like any other staged copy
        assert!(rep.clean(), "{:?}", rep);
    }
    c.st.remove();
}

#[test]
fn s3_1_traversal_package_is_blocked_before_and_caught_after() {
    let c = staged("post-s31");
    skill(&c.gw_src, "../../../../../pwned-traversal", "", "body");
    // the pre-gate blocks, so a product never runs the runner
    let pre = pre_check(&c.gw_src, &InstalledSet::default(), &Caps::default());
    assert!(pre.report.blocked() && pre.approved.is_none());
    // defense in depth: even when the runner is run anyway, the post-gate finds a folder that was not approved
    let run = add(&c, COPY_CODEX);
    assert_eq!(run.exit(), Some(0), "{}", run.err);
    let empty = Approved::default();
    let rep = post_check(&empty, &view(&c, &[], &[]));
    assert!(rep.has(Code::UnapprovedFolder) && rep.blocked(), "{:?}", rep);
    assert_eq!(rep.ui_lines().iter().filter(|l| l.contains("pwned")).count(), 0);
    c.st.remove();
}

#[test]
fn s3_2_links_package_is_blocked_before_and_not_copied_after() {
    let c = staged("post-s32");
    let decoy = c.st.p("decoy");
    write(&decoy.join("canary.txt"), "canary");
    benign(&c.gw_src, "linky");
    assert!(mklink("/J", &c.gw_src.join("lnk"), &decoy));
    let pre = pre_check(&c.gw_src, &InstalledSet::default(), &Caps::default());
    assert!(pre.report.has(Code::LinkEntry) && pre.report.blocked());
    // approve the package without the link to see that the post-gate has no link left to find
    std::fs::remove_dir(c.gw_src.join("lnk")).unwrap();
    let ap = approve(&c.gw_src);
    assert!(mklink("/J", &c.gw_src.join("lnk"), &decoy));
    assert_eq!(add(&c, COPY_CODEX).exit(), Some(0));
    let rep = post_check(&ap, &view(&c, &[], &[]));
    assert!(rep.clean(), "the runner skipped the link: {:?}", rep);
    assert!(!c.st.home().join(".agents/skills/linky/lnk").exists(), "decoy content was copied");
    let _ = std::fs::remove_dir(c.gw_src.join("lnk"));
    c.st.remove();
}
