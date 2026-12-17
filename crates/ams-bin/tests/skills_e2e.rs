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

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use ams_app::app::{SkillsOptions, WriteHooks};
use ams_platform::skills::runner;
use ams_ui::Appearance;
use ams_ui::headless::{Headless, Page};
use common::Profile;
use common::write::World;
use sha2::{Digest, Sha256};

const SECRET: &str = "sk-planted-4f9c1d7ab2e84";
const USER_PATH: &str = r"C:\Users\planted-user\project";

// ------------------------------------------------------------------------------------------ fakes

struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A search endpoint on 127.0.0.1 that a test starts and stops.
struct Search {
    port: u16,
    stop: Arc<AtomicBool>,
    th: Option<std::thread::JoinHandle<()>>,
}

impl Search {
    fn start() -> Self {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        l.set_nonblocking(true).unwrap();
        let port = l.local_addr().unwrap().port();
        let stop = Arc::new(AtomicBool::new(false));
        let s2 = stop.clone();
        let th = std::thread::spawn(move || {
            while !s2.load(Ordering::SeqCst) {
                match l.accept() {
                    Ok((mut c, _)) => {
                        let _ = c.set_nonblocking(false);
                        let _ = c.set_read_timeout(Some(Duration::from_secs(5)));
                        let mut buf = [0u8; 2048];
                        let _ = c.read(&mut buf);
                        let body = br#"{"skills":[{"id":"o/r/notes","source":"o/r","skillId":"notes","name":"notes","installs":1500}]}"#;
                        let head = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        );
                        let _ = c.write_all(head.as_bytes());
                        let _ = c.write_all(body);
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(10)),
                }
            }
        });
        Search {
            port,
            stop,
            th: Some(th),
        }
    }
}

impl Drop for Search {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.th.take() {
            let _ = t.join();
        }
    }
}

fn node() -> PathBuf {
    runner::find_node().expect("node on PATH")
}

/// The local git server of the platform tests: bare repositories below `repos`, served over HTTP on 127.0.0.1.
fn start_git_server(repos: &Path, dir: &Path) -> (Guard, u16) {
    let tool = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("ams-platform")
        .join("tests")
        .join("tools")
        .join("gitsrv.mjs");
    let port_file = dir.join("gitsrv.port");
    let log = dir.join("gitsrv.log");
    let child = Command::new(node())
        .args([
            tool.display().to_string(),
            repos.display().to_string(),
            port_file.display().to_string(),
            log.display().to_string(),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("start the git server");
    let g = Guard(child);
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(30) {
        if let Ok(s) = std::fs::read_to_string(&port_file)
            && let Ok(p) = s.trim().parse::<u16>()
        {
            return (g, p);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("the git server did not start");
}

/// A git command with a clean environment: no user or system configuration is read.
fn git(cwd: &Path, home: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args([
            "-c",
            "user.name=ams-test",
            "-c",
            "user.email=ams-test@127.0.0.1",
            "-c",
            "init.defaultBranch=main",
            "-c",
            "core.autocrlf=false",
        ])
        .args(args)
        .current_dir(cwd)
        .env_clear()
        .env("SystemRoot", std::env::var("SystemRoot").unwrap())
        .env("PATH", std::env::var("PATH").unwrap())
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "NUL")
        .stdin(Stdio::null())
        .output()
        .expect("git");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Makes the bare repository `<repos>/<name>.git` from the files of `work`; a second call commits the
/// changes and replaces the repository.
fn make_bare_repo(work: &Path, repos: &Path, name: &str) {
    let home = repos.join("githome");
    std::fs::create_dir_all(&home).unwrap();
    git(work, &home, &["init", "-q"]);
    git(work, &home, &["add", "-A"]);
    git(
        work,
        &home,
        &["commit", "-q", "--allow-empty", "-m", "change"],
    );
    let bare = repos.join(format!("{name}.git"));
    if bare.exists() {
        std::fs::remove_dir_all(&bare).unwrap();
    }
    git(
        repos,
        &home,
        &[
            "clone",
            "-q",
            "--bare",
            &work.display().to_string(),
            &format!("{name}.git"),
        ],
    );
}

fn write(p: &Path, text: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

/// Relative path to the sha256 of every file below a folder.
fn on_disk(folder: &Path) -> BTreeMap<String, String> {
    fn walk(dir: &Path, prefix: &str, out: &mut BTreeMap<String, String>) {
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
            if e.file_type().unwrap().is_dir() {
                out.insert(format!("{rel}/"), String::new());
                walk(&e.path(), &rel, out);
            } else {
                let b = std::fs::read(e.path()).unwrap();
                let hex: String = Sha256::digest(&b)
                    .iter()
                    .map(|x| format!("{x:02x}"))
                    .collect();
                out.insert(rel, hex);
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(folder, "", &mut out);
    out
}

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

/// Installs one throwaway skill into the REAL Codex skill root through the Skills screen and removes it
/// again. It needs the owner's yes per run: the folder `%USERPROFILE%\.agents\skills\ams-owner-check` is
/// created for a few seconds, and on a machine where `.kiro\skills` entries are junctions into
/// `.agents\skills` a running Kiro agent can see it while it exists.
///
/// Run: `cargo test -p agentmindstudio --test skills_e2e -- --ignored --nocapture real_install`
///
/// Environment: the real profile for the skill root and the client versions; every other folder (the
/// runner, the AMS data folder, the snapshots, the package source) is a sandbox under `%TEMP%`. The runner
/// is installed from the local package cache with `--offline`, the source is the local git server on
/// 127.0.0.1, and the runner runs with its telemetry off and a staged home. No client program is started.
///
/// May change: only `%USERPROFILE%\.agents\skills\ams-owner-check`, created by the install and removed by the
/// last step. Rollback if the run is interrupted: delete that one folder.
#[test]
#[ignore = "needs the owner's yes per run"]
fn real_install_into_the_codex_root_through_the_skills_screen_and_remove_again() {
    use ams_app::app::{AppConfig, AppService, real_ports};
    use ams_service_api::Service;

    let sb = ams_platform::sandbox::Sandbox::new("skills-real");
    let host = ams_platform::hostenv::HostEnv::capture(&[]).expect("the host environment");
    let root = Path::new(&host.home).join(".agents").join("skills");
    let folder = root.join("ams-owner-check");
    assert!(
        !folder.exists(),
        "the throwaway folder exists already: remove it first"
    );
    let before = std::fs::read_dir(&root)
        .map(|r| r.flatten().count())
        .unwrap_or(0);

    let repos = sb.p("repos");
    let work = sb.p("gitwork");
    write(
        &work.join("SKILL.md"),
        "---\nname: ams-owner-check\ndescription: Throwaway skill of an owner-run check.\n---\nRemoved again by the same run.\n",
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
        version: "0.1.0".into(),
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
    std::thread::scope(|s| {
        s.spawn(|| {
            let ui = Headless::open_with_skills(
                svc.clone(),
                svc.write_service(),
                svc.skills_service(),
                Appearance::default(),
            );
            ui.resize(1280.0, 9000.0);
            ui.scan();
            ui.go(Page::Settings);
            ui.set_mode(1);
            ui.go(Page::Skills);
            assert!(ui.press("Install the skills runner"));
            assert!(ui.press("Install runner"));
            ui.skills_pick("Codex CLI");
            ui.skills_ask_preview(&url, true);
            ui.skills_confirm_run();
            ui.skills_review();
            if !has(&ui, "Install skill ams-owner-check") {
                println!("the Codex CLI row is not verified on this host: nothing was written");
                return;
            }
            acknowledge_and_apply(&ui, 1, &["Warnings"]);
            assert!(
                folder.join("SKILL.md").is_file(),
                "installed in the real root"
            );
            assert!(ui.press("Close"));
            ui.skills_view(1);
            assert!(ui.press("Remove ams-owner-check from Codex CLI"));
            acknowledge_and_apply(&ui, 1, &["Warnings"]);
            assert!(!folder.exists(), "removed again");
            assert!(ui.press("Close"));
            drop(ui);
        })
        .join()
        .unwrap();
    });
    let after = std::fs::read_dir(&root)
        .map(|r| r.flatten().count())
        .unwrap_or(0);
    assert_eq!(after, before, "the real skill root is as it was");
    let _ = svc.set_mode(ams_view::Mode::ReadOnly);
}
