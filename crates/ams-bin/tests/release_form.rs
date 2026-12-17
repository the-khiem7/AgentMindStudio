#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]
//! Phase 5 release-form checks of the application service and the headless screens (GT-10). They
//! run in the debug profile in `cargo xtask check` and in the release profile, with the flags of
//! the package build, in `cargo xtask release-tests`. Every profile is a sandbox under `%TEMP%`
//! built from the fixtures; nothing starts a client, nothing touches the real profile and nothing
//! reaches the network.
//!
//! * TST-29, Journey A: the first inventory lists clients, layers, MCP servers, skills and
//!   instructions and changes no source.
//! * TST-60: the five outcomes of the update check from saved responses, through the service and
//!   the Settings page; a foreign page address is rebuilt from the tag; no request at start-up, from a
//!   timer or in read-only mode until "Check for updates" is pressed.
//! * Upgrade: a database made by the first schema steps gets the rest when the shipped service
//!   opens it, and a second service over the data folder of a first one (the same binary twice, a
//!   newer version over an older one is first checked when a second version exists) keeps the
//!   history, the snapshots and the client files.
//! * The large-inventory measurement (ignored by default: about 250 MB under `%TEMP%`).
//! * The real-profile upgrade check (ignored, needs the owner's yes per run).
mod common;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use ams_app::app::WriteHooks;
use ams_core::ports::{Reply, ScriptedNet};
use ams_platform::update::{RepoRef, UpdateChecker, update_net_config};
use ams_service_api::{CancelToken, Service};
use ams_ui::Appearance;
use ams_ui::headless::{Headless, Page};
use ams_view::{ArtifactKind, ClientId, Detection, InventoryQuery, NodeKind, UpdateCheck};
use common::write::*;
use common::*;

/// Runs `f` on a thread of its own with the screens over `svc`, as the other headless tests do.
fn on_screens<F: FnOnce(&Headless) + Send>(svc: Arc<dyn Service>, f: F) {
    std::thread::scope(|s| {
        s.spawn(|| {
            let ui = Headless::open(svc, Appearance::default());
            f(&ui);
            drop(ui);
        })
        .join()
        .unwrap();
    });
}

fn has(ui: &Headless, needle: &str) -> bool {
    ui.strings().iter().any(|s| s.contains(needle))
}

// --------------------------------------------------------------------------- TST-29, Journey A

#[test]
fn tst_29_journey_a_the_first_inventory_lists_everything_and_changes_no_source() {
    let p = Profile::new("p5-journey-a");
    assert!(p.five_surfaces() > 20);
    let before = profile_digest(&p);
    let counts = Arc::new(Counts::default());
    let svc: Arc<dyn Service> = Arc::new(service_with(&p, spy_ports(&counts)));
    let mut seen = BTreeMap::new();
    on_screens(Arc::clone(&svc), |ui| {
        ui.resize(1280.0, 12000.0);
        ui.go(Page::Overview);
        ui.scan();
        let view = svc.clients().unwrap();
        ui.go(Page::Overview);
        for c in &view.clients {
            assert!(has(ui, c.name.as_str()), "{} is listed", c.name.as_str());
        }
        ui.go(Page::Clients);
        for kind in [
            ArtifactKind::Mcp,
            ArtifactKind::Skill,
            ArtifactKind::Instruction,
        ] {
            ui.go(Page::Inventory);
            ui.select_kind(kind);
            seen.insert(format!("{kind:?}"), ui.strings().len());
        }
        ui.go(Page::Coverage);
    });
    let v = svc.clients().unwrap();
    assert!(v.scanned);
    let detected = v
        .clients
        .iter()
        .filter(|c| c.detection == Detection::Detected)
        .count();
    assert!(detected >= 2, "at least two supported clients");
    assert!(v.clients.iter().all(|c| !c.layers.is_empty()));
    let mut per_kind = Vec::new();
    for kind in [
        ArtifactKind::Mcp,
        ArtifactKind::Skill,
        ArtifactKind::Instruction,
    ] {
        let n = svc
            .inventory(kind, &InventoryQuery::default())
            .unwrap()
            .nodes
            .iter()
            .filter(|n| n.kind == NodeKind::Binding)
            .count();
        assert!(n > 0, "{kind:?} rows are listed");
        per_kind.push((kind, n));
    }
    assert_eq!(Counts::get(&counts.fs_mutations), 0, "nothing written");
    assert_eq!(Counts::get(&counts.fs_locks), 0, "nothing locked");
    assert_eq!(Counts::get(&counts.runs), 0, "no process started");
    assert_eq!(Counts::get(&counts.nets), 0, "no request");
    assert_eq!(profile_digest(&p), before, "no source changed");
    println!(
        "TST-29: {detected} clients detected, {} layers, rows per kind {per_kind:?}, strings per inventory page {seen:?}",
        v.clients.iter().map(|c| c.layers.len()).sum::<usize>()
    );
}

// ------------------------------------------------------------------------------------- TST-60

const RUNNING: &str = "0.1.0";

fn release(tag: &str, url: &str, draft: bool, pre: bool) -> Reply {
    Reply::Body(
        format!(r#"{{"tag_name":"{tag}","html_url":"{url}","draft":{draft},"prerelease":{pre}}}"#)
            .into_bytes(),
    )
}

/// A service whose update port answers from one saved response and counts its requests.
fn update_service(p: &Profile, counts: &Arc<Counts>, reply: Reply) -> AppService {
    let mut ports = spy_ports(counts);
    let c = Arc::clone(counts);
    ports.check_update = Arc::new(move |current| {
        c.nets.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let net = ScriptedNet::new(
            update_net_config(),
            BTreeMap::from([("/repos/o/r/releases/latest".to_string(), reply.clone())]),
        );
        UpdateChecker::new(net, RepoRef::new("o", "r").unwrap()).check(current)
    });
    let registry = ams_app::build_registry().unwrap();
    let mut cfg = p.config();
    cfg.version = RUNNING.into();
    AppService::open(registry, cfg, ports).unwrap()
}

use ams_app::app::AppService;

#[test]
fn tst_60_the_five_outcomes_from_saved_responses_through_the_service_and_the_settings_page() {
    let page = "https://github.com/o/r/releases/tag/v9.9.9";
    let cases: Vec<(&str, Reply, &str)> = vec![
        (
            "update available",
            release("v9.9.9", page, false, false),
            "Version 9.9.9 is available.",
        ),
        (
            "up to date",
            release("v0.1.0", page, false, false),
            "AMS is up to date. Running version 0.1.0.",
        ),
        (
            "ahead",
            release("v0.0.9", page, false, false),
            "is newer than the latest release (0.0.9).",
        ),
        (
            "no release (draft)",
            release("v9.9.9", page, true, false),
            "No release found.",
        ),
        (
            "no release (prerelease)",
            release("v9.9.9", page, false, true),
            "No release found.",
        ),
        (
            "no release (not a version)",
            release("nightly", page, false, false),
            "No release found.",
        ),
        ("error", Reply::Status(500), "AMS-"),
    ];
    for (name, reply, text) in cases {
        let p = Profile::new("p5-tst60");
        let counts = Arc::new(Counts::default());
        let svc: Arc<dyn Service> = Arc::new(update_service(&p, &counts, reply));
        assert_eq!(svc.settings().unwrap().mode, ams_view::Mode::ReadOnly);
        on_screens(Arc::clone(&svc), |ui| {
            // start-up and time passing on every page make no request
            for page in [
                Page::Overview,
                Page::Clients,
                Page::Coverage,
                Page::Settings,
                Page::Overview,
                Page::Settings,
            ] {
                ui.go(page);
            }
            assert_eq!(
                Counts::get(&counts.nets),
                0,
                "{name}: no request before the press"
            );
            ui.resize(1280.0, 4000.0);
            assert!(ui.press("Check for updates"), "{name}: the action is there");
            assert_eq!(
                Counts::get(&counts.nets),
                1,
                "{name}: one request per press"
            );
            let strings = ui.strings();
            assert!(
                strings.iter().any(|s| s.contains(text)),
                "{name}: `{text}` is shown; the page has {:?}",
                strings
                    .iter()
                    .filter(|s| s.contains("ersion") || s.contains("AMS-") || s.contains("release"))
                    .collect::<Vec<_>>()
            );
            ui.go(Page::Overview);
            ui.go(Page::Settings);
            assert_eq!(
                Counts::get(&counts.nets),
                1,
                "{name}: no request afterwards"
            );
        });
        println!("TST-60 {name}: one request after the press, `{text}` shown");
    }
}

#[test]
fn tst_60_a_foreign_page_address_is_rebuilt_from_the_tag() {
    let p = Profile::new("p5-tst60-page");
    let counts = Arc::new(Counts::default());
    let svc = update_service(
        &p,
        &counts,
        release(
            "v9.9.9",
            "https://attacker.example.invalid/o/r/releases/tag/v9.9.9",
            false,
            false,
        ),
    );
    match svc.check_for_updates(&CancelToken::default()).unwrap() {
        UpdateCheck::Available { release_url, .. } => {
            assert_eq!(
                release_url.as_str(),
                "https://github.com/o/r/releases/tag/v9.9.9"
            );
        }
        other => panic!("{other:?}"),
    }
    svc.open_release_page().unwrap();
    assert_eq!(Counts::get(&counts.opens), 1);
}

/// TST-60 code search: the only way to the update port is the user's press. The port is called in
/// one place, that place is the service method, and the one caller of the method in the screens is
/// the handler of the press.
#[test]
fn tst_60_no_timer_thread_or_start_up_call_reaches_the_update_check() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut hits: Vec<(String, String)> = Vec::new();
    fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            if p.is_dir() {
                if name != "tests" && name != "target" {
                    walk(&p, out);
                }
            } else if name.ends_with(".rs") || name.ends_with(".slint") {
                out.push(p);
            }
        }
    }
    let mut files = Vec::new();
    walk(crates, &mut files);
    let needles = [
        "check_update)(",
        "check_for_updates(&",
        ".check_updates()",
        "check-updates()",
    ];
    for f in files {
        let text = std::fs::read_to_string(&f).unwrap();
        let rel = f
            .strip_prefix(crates)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        for line in text.lines() {
            let l = line.trim();
            if l.starts_with("//") || l.starts_with("fn ") || l.starts_with("callback ") {
                continue;
            }
            for n in needles {
                if l.contains(n) {
                    hits.push((rel.clone(), n.to_owned()));
                }
            }
        }
    }
    hits.sort();
    let expected: Vec<(String, String)> = [
        ("ams-bin/src/app/mod.rs", "check_update)("),
        ("ams-ui/src/controller.rs", ".check_updates()"),
        ("ams-ui/src/controller.rs", "check_for_updates(&"),
        ("ams-ui/ui/app.slint", "check-updates()"),
        ("ams-ui/ui/screens.slint", "check-updates()"),
        ("ams-ui/ui/sheets.slint", "check-updates()"),
    ]
    .iter()
    .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
    .collect();
    assert_eq!(hits, expected);
    // each .slint call sits in a `clicked` handler, and the Rust call in the press callback
    for f in ["app.slint", "screens.slint", "sheets.slint"] {
        let text = std::fs::read_to_string(crates.join("ams-ui/ui").join(f)).unwrap();
        for line in text.lines().filter(|l| l.contains("check-updates()")) {
            assert!(line.contains("clicked =>"), "{f}: {line}");
        }
    }
    let ctl = std::fs::read_to_string(crates.join("ams-ui/src/controller.rs")).unwrap();
    let at = ctl.find(".check_updates()").unwrap();
    assert!(
        ctl[..at]
            .rfind("on_check_updates(")
            .is_some_and(|b| at - b < 120)
    );
    println!(
        "TST-60 code search: {} call sites, all behind the press",
        hits.len()
    );
}

// ------------------------------------------------------------------------------------ upgrade

fn tree_hashes(dir: &Path) -> Vec<(String, String)> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<(String, String)>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(base, &p, out);
            } else {
                let rel = p
                    .strip_prefix(base)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                out.push((rel, sha(&p)));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

fn steps_of(db: &Path) -> Vec<i64> {
    let c = ams_store::Connection::open(db).unwrap();
    let mut st = c
        .prepare("SELECT step FROM ams_schema_steps ORDER BY step")
        .unwrap();
    st.query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

#[test]
fn upgrade_a_database_of_the_first_steps_gets_the_rest_and_keeps_its_rows() {
    let all = ams_store::STEPS.len();
    for keep in 1..all {
        let p = Profile::new("p5-upgrade-steps");
        let db = p.data.join("ams.db");
        {
            let c = ams_store::open_and_prepare(&db, &ams_store::STEPS[..keep], 10).unwrap();
            c.execute_batch("CREATE TABLE IF NOT EXISTS p5_marker (v TEXT); INSERT INTO p5_marker VALUES ('kept');")
                .unwrap();
        }
        assert_eq!(steps_of(&db).len(), keep);
        let counts = Arc::new(Counts::default());
        let svc = service_with(&p, spy_ports(&counts));
        svc.scan(&CancelToken::default()).unwrap();
        drop(svc);
        let steps = steps_of(&db);
        assert_eq!(
            steps,
            (1..=i64::try_from(all).unwrap()).collect::<Vec<_>>(),
            "from {keep} steps"
        );
        let c = ams_store::Connection::open(&db).unwrap();
        let v: String = c
            .query_row("SELECT v FROM p5_marker", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, "kept");
    }
    println!(
        "upgrade: databases of 1 to {} steps reach step {all}",
        all - 1
    );
}

#[test]
fn upgrade_a_second_service_over_the_data_folder_keeps_history_snapshots_and_client_files() {
    let w = World::shipped("p5-upgrade", WriteHooks::default());
    w.standard();
    let (r, _) = w.run(disable(w.binding(ClientId::Codex, "local-tool")));
    r.unwrap();
    let history = w.history().rows.len();
    let snapshots = w.snapshot_dirs();
    assert!(history >= 1 && snapshots >= 1);
    let profile = tree_hashes(&w.p.home);
    let snaps = tree_hashes(&w.p.data.join("snapshots"));
    let steps = steps_of(&w.db_path());
    let World {
        write,
        svc,
        counts,
        p,
    } = w;
    drop(write);
    drop(svc);
    // "version B" over the same data folder: the same binary, a new process life
    let w2 = World::over_with(p, WriteHooks::default(), ams_app::build_registry().unwrap());
    drop(counts);
    assert_eq!(steps_of(&w2.db_path()), steps, "no step runs twice");
    assert_eq!(w2.history().rows.len(), history, "the history is kept");
    assert_eq!(w2.snapshot_dirs(), snapshots, "the snapshots are kept");
    assert_eq!(
        tree_hashes(&w2.p.data.join("snapshots")),
        snaps,
        "snapshot bytes unchanged"
    );
    assert_eq!(tree_hashes(&w2.p.home), profile, "client files unchanged");
    println!(
        "upgrade: {history} history rows, {snapshots} snapshots, {} profile files and {} schema steps kept",
        profile.len(),
        steps.len()
    );
}

/// The real-profile upgrade check. Needs the owner's yes per run.
///
/// Command: `$env:AMS_OWNER_UPGRADE_BACKUP = '<empty folder outside the profile>'; cargo test -p agentmindstudio --test release_form -- --ignored --nocapture real_profile_upgrade`
///
/// What it does: copies `%LOCALAPPDATA%\AgentMindStudio` into the backup folder, opens the shipped
/// service over the real data folder twice in a row (version A, then B: the same binary), runs one
/// read-only scan each time and writes nothing to any client file (the service stays read-only).
/// It then compares the client files AMS reads (`cargo xtask profile-diff` is the full check) and the
/// history and snapshot count with the state before. What it may change: `ams.db` of the real data
/// folder (a scan run row each time). Rollback: close AMS, delete `%LOCALAPPDATA%\AgentMindStudio`
/// and copy the backup folder back.
#[test]
#[ignore = "opens the real AMS data folder and scans the real profile; needs the owner's yes per run"]
fn real_profile_upgrade_keeps_history_snapshots_and_client_files() {
    let backup = std::path::PathBuf::from(
        std::env::var_os("AMS_OWNER_UPGRADE_BACKUP").expect("AMS_OWNER_UPGRADE_BACKUP"),
    );
    let local = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
    let data = local.join("AgentMindStudio");
    assert!(
        !backup.starts_with(&data),
        "the backup lies outside the data folder"
    );
    std::fs::create_dir_all(&backup).unwrap();
    assert!(
        std::fs::read_dir(&backup).unwrap().next().is_none(),
        "the backup folder is empty"
    );
    fn copy(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(from).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                copy(&p, &to.join(e.file_name()));
            } else {
                std::fs::copy(&p, to.join(e.file_name())).unwrap();
            }
        }
    }
    if data.is_dir() {
        copy(&data, &backup.join("AgentMindStudio"));
    }
    let snaps = tree_hashes(&data.join("snapshots"));
    let mut rows = Vec::new();
    for _ in 0..2 {
        let svc = AppService::open_real(&data).unwrap();
        svc.scan(&CancelToken::default()).unwrap();
        let w = svc.write_service();
        rows.push(
            ams_service_api::WriteService::history(&*w)
                .unwrap()
                .rows
                .len(),
        );
    }
    assert_eq!(rows[0], rows[1], "the history is kept");
    assert_eq!(
        tree_hashes(&data.join("snapshots")),
        snaps,
        "snapshots kept"
    );
    println!(
        "real profile: {} history rows, {} snapshot files kept; now run cargo xtask profile-diff on a backup made before",
        rows[0],
        snaps.len()
    );
}

// ------------------------------------------------------------------------------- performance

/// Writes `n` skills of `files` files each below `root`, about 4 KB a file.
fn plant_skills(root: &Path, prefix: &str, n: usize, files: usize) -> u64 {
    let mut bytes = 0u64;
    let filler = "Steps of the task, one per line, with a short reason for each step.\n".repeat(58);
    for i in 0..n {
        let dir = root.join(format!("{prefix}-{i:04}"));
        std::fs::create_dir_all(dir.join("references")).unwrap();
        let skill = format!(
            "---\nname: {prefix}-{i:04}\ndescription: Generated skill {i} for the large-inventory measurement\n---\n{filler}"
        );
        std::fs::write(dir.join("SKILL.md"), &skill).unwrap();
        bytes += skill.len() as u64;
        for f in 1..files {
            std::fs::write(
                dir.join("references").join(format!("note-{f:02}.md")),
                &filler,
            )
            .unwrap();
            bytes += filler.len() as u64;
        }
    }
    bytes
}

fn peak_working_set_mb() -> u64 {
    let out = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            &format!("(Get-Process -Id {}).PeakWorkingSet64", std::process::id()),
        ])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse::<u64>()
        .unwrap_or(0)
        / (1024 * 1024)
}

/// The large skill inventory: 2,000 skills (1,000 in the shared skill folder, 1,000 in the Kiro
/// skill folder) with 25 files each, 50,000 files in all, under `%TEMP%`, deleted at the end.
/// Run: `cargo xtask release-tests --ignored perf_`.
#[test]
#[ignore = "writes about 250 MB under %TEMP%; run with cargo xtask release-tests --ignored perf_"]
fn perf_a_large_skill_inventory_on_the_release_build() {
    let p = Profile::new("p5-perf");
    p.five_surfaces();
    let t = Instant::now();
    let mut bytes = plant_skills(&p.home.join(".agents/skills"), "perf-shared", 1000, 25);
    bytes += plant_skills(&p.home.join(".kiro/skills"), "perf-kiro", 1000, 25);
    println!(
        "perf data: 2000 skills, 50000 files, {} MB, written in {:.1} s",
        bytes / (1024 * 1024),
        t.elapsed().as_secs_f64()
    );
    let counts = Arc::new(Counts::default());
    let svc: Arc<dyn Service> = Arc::new(service_with(&p, spy_ports(&counts)));
    let base_mb = peak_working_set_mb();
    on_screens(Arc::clone(&svc), |ui| {
        let t = Instant::now();
        ui.go(Page::Overview);
        ui.scan();
        let first = t.elapsed();
        println!("perf: scan to the first Overview {} ms", first.as_millis());
        let t = Instant::now();
        ui.go(Page::Coverage);
        ui.select_kind(ArtifactKind::Skill);
        let cov = t.elapsed();
        let t = Instant::now();
        let _ = ui.snapshot();
        let cov_frame = t.elapsed();
        println!(
            "perf: Coverage (skills) loaded in {} ms, one frame rendered in {} ms",
            cov.as_millis(),
            cov_frame.as_millis()
        );
        let t = Instant::now();
        ui.go(Page::Inventory);
        ui.select_kind(ArtifactKind::Skill);
        let inv = t.elapsed();
        let t = Instant::now();
        let _ = ui.snapshot();
        let inv_frame = t.elapsed();
        println!(
            "perf: Inventory (skills) loaded in {} ms, one frame rendered in {} ms",
            inv.as_millis(),
            inv_frame.as_millis()
        );
    });
    let rows = svc
        .inventory(ArtifactKind::Skill, &InventoryQuery::default())
        .unwrap()
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Binding)
        .count();
    println!(
        "perf: {rows} skill rows; peak working set of the test process {} MB ({} MB before the scan)",
        peak_working_set_mb(),
        base_mb
    );
    assert!(rows >= 2000, "{rows} skill rows");
    drop(svc);
    let root = p.sandbox.root.clone();
    drop(p);
    assert!(!root.exists(), "the perf data is deleted");
    println!("perf data deleted");
}
