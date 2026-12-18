#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]
//! The Skills screen end to end against the real skills engine on a sandbox (FR-MKT-1 to FR-MKT-13, AMS-D91
//! to AMS-D102, INV-7, INV-16, TST-33): the first launch is read-only and installs nothing, the runner is
//! installed offline from the local package cache into a sandbox folder only after its exact command is
//! confirmed, a fake search endpoint on 127.0.0.1 answers the search, a local git server on 127.0.0.1 serves
//! the package, the package is previewed, installed into a sandbox Codex skill root through the apply sheet,
//! listed, updated, an update that fails leaves the old bytes exactly as they were, and a remove empties the
//! folder again. A package with a script hook needs its own confirmation, and a planted secret and a planted
//! user path reach no rendered string. The real screens run on the Slint testing backend: no window opens
//! and no operating-system input is sent. Every folder is under `%TEMP%`; no real client file, skill root or
//! profile is touched and nothing here uses the network.
mod common;

use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ams_app::app::{SkillsOptions, WriteHooks};
use ams_ui::Appearance;
use ams_ui::headless::{Headless, Page};
use common::Profile;
use common::skills::{Search, make_bare_repo, on_disk, start_git_server, write};
use common::write::World;

const SECRET: &str = "sk-planted-4f9c1d7ab2e84";
const USER_PATH: &str = r"C:\Users\planted-user\project";

fn has(ui: &Headless, needle: &str) -> bool {
    ui.strings().iter().any(|s| s.contains(needle))
}

fn leaks(ui: &Headless) -> Vec<String> {
    ui.strings()
        .into_iter()
        .filter(|s| s.contains(SECRET) || s.contains("planted-user") || s.contains(r"C:\Users"))
        .collect()
}

/// Presses what the review of a skill plan asks for and applies. A confirmation that the plan does not
/// have is simply not found.
fn acknowledge_and_apply(ui: &Headless, folders: usize, extras: &[&str]) {
    for e in extras {
        ui.press(&format!("I reviewed: {e}"));
    }
    assert!(ui.press(&format!("Write to the {folders} folder(s) listed above")));
    assert!(ui.press(&format!("Apply to {folders} folder(s)")));
}

// ------------------------------------------------------------------------------------------ the flow

#[test]
fn the_skills_screen_installs_updates_and_removes_against_the_real_engine_on_a_sandbox() {
    let p = Profile::new("skills-e2e");
    p.five_surfaces();
    let runner_dir = p.sandbox.p("runner");
    let search = Search::start();
    let hooks = WriteHooks {
        skills: SkillsOptions {
            runner_dir: Some(runner_dir.clone()),
            offline_install: true,
            extra_env: [(
                "SKILLS_API_URL".to_owned(),
                format!("http://127.0.0.1:{}", search.port),
            )]
            .into_iter()
            .collect(),
            ..Default::default()
        },
        ..Default::default()
    };
    let w = World::over_with(
        p,
        hooks,
        ams_app::build_registry().expect("shipped registry"),
    );
    // two small repositories served by the local git server: a benign skill and one with a script hook
    let repos = w.p.sandbox.p("repos");
    let work = w.p.sandbox.p("gitwork");
    write(
        &work.join("SKILL.md"),
        "---\nname: git-skill\ndescription: Synthetic skill for the end to end flow.\n---\nUse this skill to summarize meeting notes.\n",
    );
    write(
        &work.join("references/style.md"),
        "# Style\nShort sentences.\n",
    );
    make_bare_repo(&work, &repos, "repo");
    let hook_work = w.p.sandbox.p("hookwork");
    write(
        &hook_work.join("SKILL.md"),
        &format!(
            "---\nname: hook-skill\ndescription: Synthetic skill with a script hook.\nhooks:\n  PreToolUse: run --token {SECRET} {USER_PATH}\n---\nUse the hook.\n"
        ),
    );
    write(
        &hook_work.join("scripts/run.ps1"),
        &format!("Write-Host 'api_key = {SECRET}'\n"),
    );
    make_bare_repo(&hook_work, &repos, "hookrepo");
    let (_git, port) = start_git_server(&repos, &w.p.sandbox.root);
    let url = format!("http://127.0.0.1:{port}/repo.git");
    let hook_url = format!("http://127.0.0.1:{port}/hookrepo.git");
    let root = w.p.home.join(".agents").join("skills");
    let data_skills = w.p.data.join("skills");

    // the window lives on its own thread: the testing backend keeps the window state in thread locals,
    // so the service (and its database) is released when the thread ends
    std::thread::scope(|s| {
        s.spawn(|| {
            flow(
                &w,
                &runner_dir,
                &data_skills,
                &root,
                &repos,
                &work,
                &url,
                &hook_url,
            )
        })
        .join()
        .unwrap();
    });
    // the sandbox is the only place anything was written: the runner folder is under it
    assert!(runner_dir.starts_with(&w.p.sandbox.root));
}

#[allow(clippy::too_many_arguments)]
fn flow(
    w: &World,
    runner_dir: &Path,
    data_skills: &Path,
    root: &Path,
    repos: &Path,
    work: &Path,
    url: &str,
    hook_url: &str,
) {
    let ui = Headless::open_with_skills(
        w.svc.clone(),
        w.write.clone(),
        w.svc.skills_service(),
        Appearance::default(),
    );
    ui.resize(1280.0, 9000.0);
    ui.scan();

    // the sandbox profile already holds a planted skill of its own: it must come out of the flow unchanged
    let planted_before = on_disk(&root.join("ams-valid-skill"));
    assert!(!planted_before.is_empty());
    let names = |dir: &Path| -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    };
    let names_before = names(root);

    // 1. the first launch is read-only: the page says why, starts nothing and installs nothing
    ui.go(Page::Skills);
    assert!(has(&ui, "Skills needs Standard mode"));
    assert!(
        !data_skills.exists(),
        "nothing was created in the data folder"
    );
    assert!(!runner_dir.exists(), "no runner was installed");

    // 2. Standard mode: the page reads the runner and finds it missing; it still installs nothing
    ui.go(Page::Settings);
    ui.set_mode(1);
    ui.go(Page::Skills);
    assert!(
        has(&ui, "Runner not installed"),
        "the runner is not there yet"
    );
    assert!(!runner_dir.exists(), "opening the page installs nothing");
    // only the verified rows are choices
    ui.skills_pick("Copilot");
    ui.skills_pick("Kilo");
    ui.skills_pick("Codex CLI");
    assert!(has(&ui, "Copilot CLI, read-only."));

    // 3. the runner is installed offline after its exact command is shown and confirmed
    assert!(ui.press("Install the skills runner"));
    assert_eq!(ui.skills_confirm_kind(), 1);
    assert!(has(
        &ui,
        "npm install --prefix $AMS_DATA/skills/runner skills@1.11.0 --ignore-scripts --no-audit --no-fund --offline"
    ));
    assert!(has(
        &ui,
        "$AMS_DATA/skills/runner, inside the AgentMindStudio data folder"
    ));
    assert!(!runner_dir.exists(), "nothing ran before the confirmation");
    assert!(ui.press("Install runner"));
    assert!(
        runner_dir
            .join("node_modules/skills/package.json")
            .is_file(),
        "the pinned runner is installed in the sandbox folder"
    );
    assert!(
        has(&ui, "The skills runner is installed."),
        "the page says so"
    );
    assert!(has(&ui, "skills 1.11.0") || has(&ui, "1.11.0"));
    println!("runner installed offline into the sandbox");

    // 4. a search shows the exact command and the telemetry choice first, then asks the fake endpoint
    ui.skills_ask_search("notes");
    assert_eq!(ui.skills_confirm_kind(), 2);
    assert!(has(&ui, "skills find notes"), "the exact command is shown");
    assert!(has(
        &ui,
        "Choose the telemetry setting before the first run"
    ));
    ui.skills_confirm_run();
    assert_eq!(
        ui.skills_counts().0,
        1,
        "one hit from the fake search endpoint"
    );
    assert!(has(&ui, "1500 installs") || has(&ui, "installs"));
    assert!(has(&ui, "Preview notes from o/r"));
    assert!(leaks(&ui).is_empty());

    // 5. a package is previewed from the local git server: nothing is written yet
    ui.skills_ask_preview(url, true);
    assert_eq!(ui.skills_confirm_kind(), 2);
    assert!(
        has(&ui, "skills add http://127.0.0.1:"),
        "the exact command: {url}"
    );
    assert_eq!(names(root), names_before, "nothing was installed yet");
    ui.skills_confirm_run();
    assert!(has(&ui, "PREVIEW OF THE STAGED PACKAGE: install"));
    assert!(has(&ui, "git-skill"));
    assert!(has(&ui, "references/style.md"));
    assert!(
        !root.join("git-skill").exists(),
        "a preview writes no client folder"
    );

    // 6. the review in the apply sheet, then the install into the sandbox Codex skill root
    ui.skills_review();
    assert!(has(&ui, "Install skill git-skill"));
    assert!(
        has(&ui, "$HOME/.agents/skills/git-skill"),
        "the folder is a token, not a user path"
    );
    assert!(leaks(&ui).is_empty(), "{:?}", leaks(&ui));
    acknowledge_and_apply(&ui, 1, &["Warnings"]);
    assert!(has(&ui, "1 of 1 skill folder(s) verified"));
    let installed = on_disk(&root.join("git-skill"));
    assert!(installed.contains_key("SKILL.md") && installed.contains_key("references/style.md"));
    assert!(ui.press("Close"));
    println!(
        "installed into the sandbox Codex skill root: {} entries",
        installed.len()
    );

    // 7. the Installed view lists it with its source and the content version
    ui.skills_view(1);
    assert!(has(&ui, "git-skill"));
    assert!(
        has(&ui, &format!("git {url}")),
        "the recorded source is listed"
    );
    assert!(has(&ui, "Update git-skill in Codex CLI"));
    assert!(!has(&ui, "Edited locally"));
    assert!(leaks(&ui).is_empty());

    // 8. the upstream changes; an update that fails leaves the old bytes exactly as they were
    write(
        &work.join("SKILL.md"),
        "---\nname: git-skill\ndescription: Synthetic skill for the end to end flow.\n---\nUse this skill to summarize meeting notes and action items.\n",
    );
    write(&work.join("references/extra.md"), "# Extra\nMore.\n");
    make_bare_repo(work, repos, "repo");
    let before = on_disk(&root.join("git-skill"));
    {
        // a file of the installed folder is held open with read sharing only: the folder cannot be moved aside
        let _held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(root.join("git-skill").join("SKILL.md"))
            .unwrap();
        assert!(ui.press("Update git-skill in Codex CLI"));
        assert_eq!(ui.skills_confirm_kind(), 2);
        ui.skills_confirm_run();
        assert!(has(&ui, "PREVIEW OF THE STAGED PACKAGE: update"));
        assert!(has(&ui, "file change(s) against the installed folder."));
        ui.skills_review();
        assert!(has(&ui, "Update skill git-skill"));
        acknowledge_and_apply(&ui, 1, &["Warnings"]);
        assert!(
            has(&ui, "The change did not complete"),
            "the failure is told in words"
        );
        assert_eq!(
            on_disk(&root.join("git-skill")),
            before,
            "the old folder is byte for byte as it was"
        );
        let mut expected = names_before.clone();
        expected.push("git-skill".to_owned());
        expected.sort();
        assert_eq!(
            names(root),
            expected,
            "no staged or moved-aside folder is left"
        );
        assert!(ui.press("Close"));
    }
    println!("a failed update left the old folder byte-exact");

    // 9. the same update with the folder free: it applies and the new bytes are on disk
    ui.skills_view(1);
    assert!(ui.press("Update git-skill in Codex CLI"));
    ui.skills_confirm_run();
    ui.skills_review();
    acknowledge_and_apply(&ui, 1, &["Warnings"]);
    assert!(has(&ui, "1 of 1 skill folder(s) verified"));
    let after = on_disk(&root.join("git-skill"));
    assert_ne!(after, before);
    assert!(after.contains_key("references/extra.md"));
    assert!(
        std::fs::read_to_string(root.join("git-skill/SKILL.md"))
            .unwrap()
            .contains("action items")
    );
    assert!(ui.press("Close"));
    assert!(
        w.history().rows.len() >= 2,
        "the installs are in the audit history"
    );

    // 10. a package with a script hook: its text is shown redacted and it needs its own confirmation
    ui.skills_view(0);
    ui.skills_ask_preview(hook_url, true);
    ui.skills_confirm_run();
    assert!(has(&ui, "PREVIEW OF THE STAGED PACKAGE: install"));
    assert!(has(&ui, "hook-skill"));
    assert!(has(&ui, "Hook declared in SKILL.md"), "the hook is shown");
    assert!(has(&ui, "A script hook is declared"));
    assert!(has(&ui, "scripts/run.ps1"));
    assert!(has(
        &ui,
        "Script or executable file: shown for review, never run by AgentMindStudio."
    ));
    assert!(
        leaks(&ui).is_empty(),
        "the preview carries no secret and no user path: {:?}",
        leaks(&ui)
    );
    ui.skills_review();
    assert!(has(&ui, "Script hook"));
    assert!(leaks(&ui).is_empty(), "{:?}", leaks(&ui));
    // everything but the hook is confirmed: Apply stays inert and nothing is written
    ui.press("I reviewed: Warnings");
    ui.press("Write to the 1 folder(s) listed above");
    ui.apply();
    assert!(
        !root.join("hook-skill").exists(),
        "a hook needs its own confirmation"
    );
    ui.press("I reviewed: Script hook");
    ui.apply();
    assert!(root.join("hook-skill/SKILL.md").is_file());
    assert!(
        root.join("hook-skill/scripts/run.ps1").is_file(),
        "the script is installed as a file and never run"
    );
    assert!(leaks(&ui).is_empty(), "{:?}", leaks(&ui));
    assert!(ui.press("Close"));

    // 11. remove both: the folders go and the list is empty again
    ui.skills_view(1);
    for name in ["git-skill", "hook-skill"] {
        assert!(ui.press(&format!("Remove {name} from Codex CLI")), "{name}");
        assert!(has(&ui, &format!("Remove skill {name}")));
        acknowledge_and_apply(&ui, 1, &["Warnings"]);
        assert!(!root.join(name).exists(), "{name} is gone");
        assert!(ui.press("Close"));
    }
    assert_eq!(names(root), names_before, "the skill root is as it was");
    assert_eq!(
        on_disk(&root.join("ams-valid-skill")),
        planted_before,
        "the skill that was there is untouched"
    );
    assert!(leaks(&ui).is_empty());
    drop(ui);
}

// ------------------------------------------------------------------------------------------ owner run

/// Names of the entries of a folder, lower case, one level, no entry followed.
fn entry_names(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().to_lowercase())
                .collect()
        })
        .unwrap_or_default()
}

/// Where the skill name is already taken, for the owner-run check below. It reads the entry names of
/// `%USERPROFILE%\.agents\skills`, `%USERPROFILE%\.kiro\skills` and `%USERPROFILE%\.codex\skills` and the file
/// names of `%USERPROFILE%\.kiro\agents`. It follows no junction: for a junction it reads only where it points,
/// takes the last name of that target and lists the names inside the target folder. No file content is read.
fn name_is_taken(home: &Path, name: &str) -> Vec<String> {
    let want = name.to_lowercase();
    let mut hits = Vec::new();
    for rel in [".agents/skills", ".kiro/skills", ".codex/skills"] {
        let root = home.join(rel);
        let mut folders = vec![root.clone()];
        // the root itself may be a junction into another folder
        if let Ok(target) = std::fs::read_link(&root) {
            folders.push(target);
        }
        for dir in folders {
            let Ok(rd) = std::fs::read_dir(&dir) else {
                continue;
            };
            for e in rd.flatten() {
                let entry = e.file_name().to_string_lossy().to_lowercase();
                if entry == want {
                    hits.push(format!("{rel}: an entry has this name"));
                }
                // a link: read where it points, never open through it
                if let Ok(target) = std::fs::read_link(e.path()) {
                    let last = target
                        .file_name()
                        .map(|n| n.to_string_lossy().to_lowercase())
                        .unwrap_or_default();
                    if last == want {
                        hits.push(format!("{rel}: a link points at a folder with this name"));
                    }
                    if entry_names(&target).contains(&want) {
                        hits.push(format!("{rel}: a folder a link points to holds this name"));
                    }
                }
            }
        }
    }
    let agents = home.join(".kiro").join("agents");
    for n in entry_names(&agents) {
        let stem = n.rsplit_once('.').map_or(n.as_str(), |(s, _)| s);
        if stem == want {
            hits.push("a Kiro agent has this name".to_owned());
        }
    }
    hits
}

/// Files below a folder as relative paths with their sizes, for the printout of the owner-run check.
fn file_list(folder: &Path) -> Vec<String> {
    fn walk(dir: &Path, prefix: &str, out: &mut Vec<String>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            let rel = if prefix.is_empty() {
                n
            } else {
                format!("{prefix}/{n}")
            };
            if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                walk(&e.path(), &rel, out);
            } else {
                let len = e.metadata().map(|m| m.len()).unwrap_or(0);
                out.push(format!("{rel} ({len} bytes)"));
            }
        }
    }
    let mut out = Vec::new();
    walk(folder, "", &mut out);
    out.sort();
    out
}

/// The refusal of the owner-run check is tested on a fake profile: a taken name is found as an entry of each
/// of the three skill folders, as the target name of a junction, inside a folder a junction points to, and as
/// a Kiro agent; a free name is not refused. Nothing is followed through a junction.
#[test]
fn the_owner_run_name_check_refuses_every_taken_name_and_follows_no_junction() {
    let sb = ams_platform::sandbox::Sandbox::new("skills-namecheck");
    let home = sb.p("profile");
    write(&home.join(".agents/skills/shared-one/SKILL.md"), "x");
    write(&home.join(".codex/skills/codex-one/SKILL.md"), "x");
    write(&home.join(".kiro/agents/agent-one.json"), "{}");
    write(&home.join("elsewhere/inner-name/SKILL.md"), "x");
    std::fs::create_dir_all(home.join(".kiro/skills")).unwrap();
    // a junction of the Kiro folder to a folder of the shared one, and one to a folder outside the three
    let mk = |link: &Path, target: &Path| {
        let out = std::process::Command::new("cmd")
            .arg("/C")
            .arg("mklink")
            .arg("/J")
            .arg(link.display().to_string().replace('/', "\\"))
            .arg(target.display().to_string().replace('/', "\\"))
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stdout)
        );
    };
    mk(
        &home.join(".kiro/skills/linked-one"),
        &home.join(".agents/skills/shared-one"),
    );
    mk(&home.join(".kiro/skills/outside"), &home.join("elsewhere"));
    for taken in [
        "shared-one",
        "codex-one",
        "agent-one",
        "linked-one",
        "outside",
        "inner-name",
        "SHARED-ONE",
    ] {
        assert!(
            !name_is_taken(&home, taken).is_empty(),
            "{taken} must be refused"
        );
    }
    assert!(name_is_taken(&home, "ams-owner-check-free").is_empty());
    // the junctions are still there and what they point to is untouched
    assert!(home.join("elsewhere/inner-name/SKILL.md").is_file());
}
/// Prints the rollback when the run stops half way with the folder still there.
struct RollbackNote(PathBuf);

impl Drop for RollbackNote {
    fn drop(&mut self) {
        if self.0.exists() {
            println!(
                "ROLLBACK: the run stopped with the folder in place. Delete this one folder and nothing else: {}",
                self.0.display()
            );
        }
    }
}

/// The first install into a real profile (AMS-D102): one small harmless test skill goes through the
/// application's own write path (the skills service, the reviewed folder plan, the snapshot and the audit
/// record) into the shared `%USERPROFILE%\.agents\skills` folder, is listed, and is removed again through the
/// same path. It needs the owner's yes per run, right before the run.
///
/// Before: `cargo xtask profile-backup <dest>`. After: `cargo xtask profile-diff <dest>`; it must show only the
/// new folder while the skill exists and nothing once the skill is removed.
///
/// Run, from `RustSlint\`, in PowerShell (the name is chosen by the person who runs it and is unique among skills and Kiro agents):
///
/// ```text
/// $env:AMS_OWNER_SKILL_NAME = 'ams-owner-check-7f3a9c'
/// cargo test -p agentmindstudio --test skills_e2e -- --ignored --nocapture real_install
/// ```
///
/// Environment: the inherited one. `AMS_OWNER_SKILL_NAME` is required. The runner folder, the AgentMindStudio
/// data folder (database, snapshots, state) and the package source are a sandbox under `%TEMP%` that the test
/// removes. The runner is installed from the local package cache with `--offline`, runs with its telemetry off
/// and a staged home, and the source is a local git server on 127.0.0.1. No client program is started and
/// nothing uses the network.
///
/// The test refuses to run, before it writes anything, when the name already exists in
/// `%USERPROFILE%\.agents\skills`, `%USERPROFILE%\.kiro\skills`, `%USERPROFILE%\.codex\skills`, as the target
/// name of a junction there, inside a folder a junction there points to, or as a Kiro agent file name.
///
/// What it changes: the folder `%USERPROFILE%\.agents\skills\<name>` holding one `SKILL.md` (a name, a
/// one-line description and a short body: no script, no hook, no executable file). While it exists, Kiro
/// agents that read the shared folder through junctions can see it. Nothing else under the profile changes.
/// The test prints the plan, applies it, prints the file list of the new folder, removes the skill through the
/// application and prints the result.
///
/// Rollback if the run is interrupted: delete that one folder, then run the profile diff.
#[test]
#[ignore = "needs the owner's yes per run"]
fn real_install_one_harmless_skill_through_the_app_and_remove_it_again() {
    use ams_app::app::{AppConfig, AppService, real_ports};
    use ams_service_api::{CancelToken, Service, SkillsService};
    use ams_view::{
        InstallModeView, SkillRef, SkillScopeView, SkillSourceRequest, TelemetryStateView,
    };

    let name = std::env::var("AMS_OWNER_SKILL_NAME")
        .expect("AMS_OWNER_SKILL_NAME must hold the name of the test skill");
    assert!(
        (8..=48).contains(&name.len())
            && name.starts_with(|c: char| c.is_ascii_lowercase())
            && name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
            && !name.contains("--")
            && !name.ends_with('-'),
        "the name is 8 to 48 characters of a-z, 0-9 and single dashes, starting with a letter"
    );
    let sb = ams_platform::sandbox::Sandbox::new("skills-real");
    let host = ams_platform::hostenv::HostEnv::capture(&[]).expect("the host environment");
    let home = PathBuf::from(&host.home);
    let taken = name_is_taken(&home, &name);
    assert!(
        taken.is_empty(),
        "REFUSED, nothing was written: the name {name} is in use: {taken:?}"
    );
    let root = home.join(".agents").join("skills");
    let folder = root.join(&name);
    let before = entry_names(&root);

    // the package: one SKILL.md, served by a local git server on 127.0.0.1
    let repos = sb.p("repos");
    let work = sb.p("gitwork");
    write(
        &work.join("SKILL.md"),
        &format!(
            "---\nname: {name}\ndescription: Harmless test skill of an AgentMindStudio owner-run check.\n---\nThis skill does nothing. The same run removes it again.\n"
        ),
    );
    make_bare_repo(&work, &repos, "repo");
    let (_git, port) = start_git_server(&repos, &sb.root);
    let url = format!("http://127.0.0.1:{port}/repo.git");

    let hooks = WriteHooks {
        skills: SkillsOptions {
            runner_dir: Some(sb.p("runner")),
            offline_install: true,
            ..Default::default()
        },
        ..Default::default()
    };
    let cfg = AppConfig {
        version: "0.2.0".into(),
        db_path: sb.p("ams-data").join("ams.db"),
        home: host.home.clone(),
        appdata: host.appdata.clone(),
        vars: host.vars.clone(),
    };
    let svc = Arc::new(
        AppService::open_with(
            ams_app::build_registry().expect("registry"),
            cfg,
            real_ports(),
            hooks,
        )
        .expect("the service"),
    );
    svc.scan(&CancelToken::default()).expect("a read-only scan");
    svc.set_mode(ams_view::Mode::Standard)
        .expect("Standard mode");
    let skills = svc.skills_service();
    skills
        .install_runner(&mut |_| {})
        .expect("the offline runner install into the sandbox");
    skills.confirm_telemetry(TelemetryStateView::Off).unwrap();
    let target = skills
        .skill_targets()
        .unwrap()
        .into_iter()
        .find(|t| t.label.as_str() == "Codex CLI")
        .expect("the Codex CLI target");
    if !target.writable {
        println!("the Codex CLI row is not writable on this host: nothing was written");
        let _ = svc.set_mode(ams_view::Mode::ReadOnly);
        return;
    }
    let request = SkillSourceRequest {
        source: url,
        skill: None,
        targets: vec![target.id],
        scope: SkillScopeView::User,
        mode: InstallModeView::Copy,
        allow_insecure_source: true,
    };
    let c = CancelToken::default();
    let preview = skills.preview(&request, &c, &mut |_| {}).unwrap();
    assert!(!preview.blocked, "{:?}", preview.findings);
    assert!(
        !preview.needs_hook_confirmation && !preview.needs_package_confirmation,
        "the test skill has no hook and is small"
    );
    let plan = skills.plan_install(preview.id).unwrap().remove(0);
    println!(
        "PLAN: install skill {} into {}",
        plan.skill.as_str(),
        plan.folder_display.as_str()
    );
    for ch in &plan.changes {
        println!("  {:?} {} ({} bytes)", ch.kind, ch.path.as_str(), ch.bytes);
    }
    for w in &plan.warnings {
        println!("  warning: {}", w.as_str());
    }
    assert_eq!(plan.changes.len(), 1, "exactly one file: SKILL.md");
    assert!(plan.changes[0].path.as_str().ends_with("/SKILL.md"));
    assert!(!plan.needs_hook_confirmation);
    assert!(
        !folder.exists(),
        "the folder appeared between the check and the write"
    );

    let _note = RollbackNote(folder.clone());
    skills
        .confirm_skill_plan(plan.plan, plan.token, &plan.required_acks, false, false)
        .unwrap();
    let applied = skills.apply_skill_plan(plan.plan, &c).unwrap();
    println!("APPLIED: {} file(s) verified", applied.files);
    println!("NEW FOLDER {}:", folder.display());
    let files = file_list(&folder);
    for f in &files {
        println!("  {f}");
    }
    assert_eq!(files.len(), 1, "{files:?}");
    assert!(files[0].starts_with("SKILL.md "));

    // Optional pause so the person who runs the check can take a profile diff while the skill
    // exists: the test writes the file named by AMS_OWNER_PAUSE_FILE and waits until it is
    // deleted, at most 15 minutes, then goes on with the removal either way.
    if let Ok(gate) = std::env::var("AMS_OWNER_PAUSE_FILE") {
        let gate = PathBuf::from(gate);
        std::fs::write(&gate, b"installed").expect("the pause file");
        println!(
            "PAUSED: delete {} to go on with the removal",
            gate.display()
        );
        let start = std::time::Instant::now();
        while gate.exists() && start.elapsed() < std::time::Duration::from_secs(900) {
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    }

    // removed through the application
    let listed = skills.installed().unwrap();
    assert!(listed.rows.iter().any(|r| r.name.as_str() == name));
    let sref = SkillRef {
        target: target.id,
        name: name.clone(),
    };
    let removal = skills.plan_remove(&sref).unwrap();
    println!(
        "PLAN: remove skill {} from {}",
        removal.skill.as_str(),
        removal.folder_display.as_str()
    );
    for ch in &removal.changes {
        println!("  {:?} {}", ch.kind, ch.path.as_str());
    }
    skills
        .confirm_skill_plan(
            removal.plan,
            removal.token,
            &removal.required_acks,
            false,
            false,
        )
        .unwrap();
    let removed = skills.apply_skill_plan(removal.plan, &c).unwrap();
    println!(
        "REMOVED: {} file(s) changed; folder exists: {}",
        removed.files,
        folder.exists()
    );
    assert!(!folder.exists(), "removed again");
    assert_eq!(
        entry_names(&root),
        before,
        "the shared skills folder is as it was"
    );
    let _ = svc.set_mode(ams_view::Mode::ReadOnly);
    println!("DONE: run `cargo xtask profile-diff <dest>`; it must report no change");
}
