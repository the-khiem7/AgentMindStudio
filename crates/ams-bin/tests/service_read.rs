#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]
//! The application service on a sandbox profile under `%TEMP%`: the five surfaces, the four facts
//! of every item, TST-37 (a malformed config cannot crash the scan), TST-48 (read-only mode with
//! a spy on every port), settings, the update check and the diagnostics export.
mod common;

use std::collections::BTreeMap;
use std::sync::Arc;

use ams_core::ports::{Reply, ScriptedNet};
use ams_platform::update::{RepoRef, UpdateChecker, update_net_config};
use ams_service_api::{CancelToken, Service};
use ams_view::{
    ArtifactKind, ClientId, Detection, Health, InventoryQuery, Mode, NodeKind, Theme, UpdateCheck,
};
use common::*;

fn scan_all(svc: &impl Service) -> ams_view::ClientsView {
    svc.scan(&CancelToken::default()).unwrap()
}

#[test]
fn the_five_surfaces_are_detected_and_every_item_shows_the_four_facts() {
    let p = Profile::new("svc-five");
    assert!(p.five_surfaces() > 20);
    p.plant_sentinels();
    let counts = Arc::new(Counts::default());
    let svc = service_with(&p, spy_ports(&counts));

    // before the first scan nothing was read and the page says so
    let first = svc.clients().unwrap();
    assert!(!first.scanned && !first.locations.is_empty());
    assert_eq!(
        Counts::get(&counts.fs_reads),
        0,
        "nothing is read before a scan"
    );

    let v = scan_all(&svc);
    assert!(v.scanned);
    // eight clients; the sandbox holds the files of the first five
    assert_eq!(v.clients.len(), 8);
    for c in v.clients.iter().skip(5) {
        assert_eq!(c.detection, Detection::NotDetected, "{:?}", c.id);
    }
    for c in v.clients.iter().take(5) {
        assert_eq!(c.detection, Detection::Detected, "{:?}", c.id);
        assert_ne!(c.health, Health::NotDetected, "{:?}", c.id);
        assert!(!c.layers.is_empty(), "{:?}", c.id);
        assert!(c.layers.iter().all(|l| !l.writable), "read-only mode");
    }
    let home = p.home.to_string_lossy().to_lowercase();
    let facts = |what: &str, path: &str, scope: &str, own: &str, conf: &str| {
        assert!(
            !path.is_empty() && !scope.is_empty() && !own.is_empty() && !conf.is_empty(),
            "{what}"
        );
        assert!(
            !path.contains(':') || path.starts_with('$'),
            "{what}: a resolved path: {path}"
        );
        assert!(!path.to_lowercase().contains(&home), "{what}: {path}");
    };
    let mut items = 0;
    for kind in ArtifactKind::ALL {
        let tree = svc.inventory(kind, &InventoryQuery::default()).unwrap();
        for n in tree.nodes.iter().filter(|n| n.kind != NodeKind::Group) {
            facts(
                n.label.as_str(),
                n.source_path.as_str(),
                n.scope.label(),
                n.ownership.label(),
                n.confidence.label(),
            );
            let d = svc.detail(n.key).unwrap();
            facts(
                d.title.as_str(),
                d.source_path.as_str(),
                d.scope.label(),
                d.ownership.label(),
                d.confidence.label(),
            );
            items += 1;
        }
    }
    assert!(items > 30, "{items} inventory rows");
    for l in v.clients.iter().flat_map(|c| &c.layers) {
        facts(
            l.name.as_str(),
            l.path.as_str(),
            l.scope.label(),
            l.ownership.label(),
            l.confidence.label(),
        );
    }

    // the scan is recorded in the metadata store, with fingerprints and tokenized paths only
    let db = ams_store::open_and_prepare(&p.data.join("ams.db"), ams_store::STEPS, 0).unwrap();
    let runs = ams_store::scan::list_scan_runs(&db, 10).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].state, ams_store::observation::RunState::Completed);
    assert!(
        runs[0].clients >= 10 && runs[0].sources >= 20 && runs[0].items >= 30,
        "{:?}",
        runs[0]
    );
    let set = ams_store::scan::latest_observation_set(&db)
        .unwrap()
        .unwrap();
    assert!(
        set.sources
            .iter()
            .all(|s| !s.path_token.contains('\\') && !s.path_token.contains(':'))
    );
    println!(
        "slice: {} clients, {} sources, {} items recorded; {} inventory rows shown",
        runs[0].clients, runs[0].sources, runs[0].items, items
    );
}

#[test]
fn tst_37_a_malformed_config_cannot_crash_the_scan() {
    let p = Profile::new("svc-malformed");
    for (c, a, k) in [
        ("codex", "mcp", "malformed"),
        ("codex", "skill", "malformed"),
        ("kiro", "mcp", "malformed"),
        ("kiro", "skill", "malformed"),
        ("copilot-cli", "mcp", "malformed"),
        ("copilot-vscode", "mcp", "malformed"),
        ("kilo", "mcp", "malformed"),
        ("kilo", "instruction", "malformed-jsonc"),
        ("kilo", "skill", "malformed"),
    ] {
        p.copy_case(c, a, k);
    }
    // a valid server in a client whose other files are broken, binary and empty files, a folder
    // where a file is expected, a file where a folder is expected and a file over the limit
    p.write(
        ".copilot/instructions",
        b"a file where the instructions folder should be",
    );
    p.write(
        ".codex/AGENTS.md",
        &[0xFF, 0xFE, 0x00, 0x01, 0x02, 0x80, 0x81],
    );
    std::fs::create_dir_all(p.home.join(".codex/AGENTS.override.md")).unwrap();
    p.write(
        "AppData/Roaming/Code/User/prompts/empty.instructions.md",
        b"",
    );
    p.write(".kiro/steering/binary.md", &[0xC3, 0x28, 0xA0, 0xA1]);
    p.write(".kiro/settings/mcp.json", &vec![b'x'; 17 * 1024 * 1024]);
    let counts = Arc::new(Counts::default());
    let svc = service_with(&p, spy_ports(&counts));
    // a source another process holds open exclusively cannot be read; the scan goes on
    use std::os::windows::fs::OpenOptionsExt;
    p.write(".copilot/copilot-instructions.md", b"held open");
    let _held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(p.home.join(".copilot/copilot-instructions.md"))
        .unwrap();

    let v = scan_all(&svc);
    assert!(v.scanned);
    assert_eq!(v.clients.len(), 8);
    let all_diags: Vec<_> = v
        .clients
        .iter()
        .flat_map(|c| c.layers.iter().flat_map(|l| l.diagnostics.iter()))
        .chain(v.diagnostics.iter())
        .collect();
    let malformed = all_diags.iter().filter(|d| d.code == "AMS-ADP-005").count();
    assert!(
        malformed >= 5,
        "malformed sources are findings, {malformed}"
    );
    assert!(
        all_diags.iter().any(|d| d.code == "AMS-CORE-007"),
        "the oversized file is a finding"
    );
    // the sandbox holds malformed files of the first five clients only
    for c in v.clients.iter().take(5) {
        assert!(
            c.layers
                .iter()
                .any(|l| l.parse == ams_view::ParseState::Invalid)
                || c.id == ClientId::Kilo,
            "{:?}",
            c.id
        );
    }
    // every screen still answers
    for k in ArtifactKind::ALL {
        let t = svc.inventory(k, &InventoryQuery::default()).unwrap();
        for n in t.nodes.iter().filter(|n| n.kind != NodeKind::Group) {
            let _ = svc.detail(n.key).unwrap();
        }
        let _ = svc.coverage(k).unwrap();
    }
    // the scan did not write anything
    assert_eq!(Counts::get(&counts.fs_mutations), 0);
    println!(
        "tst-37: {} malformed findings, scan completed with all five surfaces",
        malformed
    );
}

#[test]
fn tst_48_read_only_mode_changes_nothing_installs_nothing_and_starts_no_process() {
    let p = Profile::new("svc-readonly");
    p.five_surfaces();
    p.plant_sentinels();
    let counts = Arc::new(Counts::default());
    let svc = service_with(&p, spy_ports(&counts));
    let before = profile_digest(&p);

    scan_all(&svc);
    for k in ArtifactKind::ALL {
        let t = svc.inventory(k, &InventoryQuery::default()).unwrap();
        for n in t.nodes.iter().filter(|n| n.kind != NodeKind::Group) {
            svc.detail(n.key).unwrap();
            svc.raw(n.key).unwrap();
        }
        let cov = svc.coverage(k).unwrap();
        for r in &cov.rows {
            svc.detail(r.key).unwrap();
        }
    }
    svc.settings().unwrap();
    svc.set_theme(Theme::Dark).unwrap();
    let about = svc.about();
    assert_eq!(about.licence.as_str(), "Apache-2.0");
    assert!(!about.version.as_str().is_empty());
    let notices: Vec<&str> = about.notices.iter().map(|n| n.as_str()).collect();
    assert!(
        notices
            .iter()
            .any(|n| n.contains("LicenseRef-Slint-Royalty-free-2.0.md"))
    );
    assert!(
        notices
            .iter()
            .any(|n| n.contains("THIRD-PARTY-NOTICES.txt"))
    );
    svc.diagnostics_preview().unwrap();
    // the first launch is read-only, and the write side refuses every plan in that mode
    assert_eq!(svc.settings().unwrap().mode, Mode::ReadOnly);
    let refused = ams_service_api::WriteService::create_plan(
        &*svc.write_service(),
        ams_view::WritePlanRequest::DisableBinding {
            item: ams_view::ItemKey(1),
        },
    )
    .unwrap_err();
    assert_eq!(refused.code, "AMS-ENG-027");
    // a custom folder is read, never created
    let sub = p.home.join("work").join("ai-config");
    std::fs::create_dir_all(&sub).unwrap();
    let digest_with_folder = profile_digest(&p);
    svc.add_custom_folder(sub.to_str().unwrap()).unwrap();
    scan_all(&svc);

    assert_eq!(
        profile_digest(&p),
        digest_with_folder,
        "no client file or folder changed"
    );
    assert_ne!(before, "");
    assert_eq!(
        Counts::get(&counts.fs_mutations),
        0,
        "no write, replace or create"
    );
    assert_eq!(Counts::get(&counts.fs_locks), 0, "no lock file");
    assert_eq!(
        Counts::get(&counts.runs),
        0,
        "no process, so no package install and no client start"
    );
    assert_eq!(Counts::get(&counts.nets), 0, "no network call");
    assert_eq!(Counts::get(&counts.opens), 0, "no browser");
    assert!(Counts::get(&counts.fs_reads) > 50 && Counts::get(&counts.probe_calls) > 10);

    // the update check is the one network call, and only when the user asks (AMS-D25)
    assert!(svc.check_for_updates(&CancelToken::default()).is_err());
    assert_eq!(Counts::get(&counts.nets), 1);
    println!(
        "tst-48: {} reads, {} probe calls, 0 writes, 0 locks, 0 process calls, 0 network calls before the update check",
        Counts::get(&counts.fs_reads),
        Counts::get(&counts.probe_calls)
    );
}

#[test]
fn settings_and_custom_folders_survive_a_restart() {
    let p = Profile::new("svc-settings");
    p.five_surfaces();
    let counts = Arc::new(Counts::default());
    {
        let svc = service_with(&p, spy_ports(&counts));
        assert_eq!(svc.settings().unwrap().theme, Theme::System);
        assert_eq!(svc.set_theme(Theme::Light).unwrap().theme, Theme::Light);
        let one = p.home.join("work").join("one");
        std::fs::create_dir_all(&one).unwrap();
        let s = svc.add_custom_folder(one.to_str().unwrap()).unwrap();
        assert_eq!(s.custom_folders.len(), 1);
        assert_eq!(s.custom_folders[0].display.as_str(), "$HOME/work/one");
        // refused: not absolute, escaping, a duplicate, outside the profile
        for bad in ["relative\\path", "C:\\a\\..\\b", "", "D:\\elsewhere"] {
            assert!(svc.add_custom_folder(bad).is_err(), "{bad}");
        }
        assert!(
            svc.add_custom_folder(one.to_str().unwrap()).is_err(),
            "duplicate"
        );
        svc.remove_custom_folder(s.custom_folders[0].id).unwrap();
        svc.add_custom_folder(one.to_str().unwrap()).unwrap();
    }
    let svc = service_with(&p, spy_ports(&counts));
    let s = svc.settings().unwrap();
    assert_eq!(s.theme, Theme::Light);
    assert_eq!(s.custom_folders.len(), 1);
    assert_eq!(s.custom_folders[0].display.as_str(), "$HOME/work/one");
}

#[test]
fn the_update_check_is_one_user_triggered_request_and_the_release_page_needs_it() {
    let p = Profile::new("svc-update");
    let counts = Arc::new(Counts::default());
    let mut ports = spy_ports(&counts);
    let c = Arc::clone(&counts);
    let page = "https://github.com/o/r/releases/tag/v9.9.9";
    ports.check_update = Arc::new(move |current| {
        c.nets.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let body = format!(
            r#"{{"tag_name":"v9.9.9","html_url":"{page}","draft":false,"prerelease":false}}"#
        )
        .into_bytes();
        let net = ScriptedNet::new(
            update_net_config(),
            BTreeMap::from([("/repos/o/r/releases/latest".to_string(), Reply::Body(body))]),
        );
        UpdateChecker::new(net, RepoRef::new("o", "r").unwrap()).check(current)
    });
    let svc = service_with(&p, ports);
    // no page to open before a check found one
    assert!(svc.open_release_page().is_err());
    assert_eq!(Counts::get(&counts.opens), 0);
    match svc.check_for_updates(&CancelToken::default()).unwrap() {
        UpdateCheck::Available {
            latest,
            release_url,
        } => {
            assert_eq!(latest.as_str(), "9.9.9");
            assert_eq!(release_url.as_str(), page);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(Counts::get(&counts.nets), 1);
    svc.open_release_page().unwrap();
    assert_eq!(Counts::get(&counts.opens), 1);
    // a cancelled check makes no request
    let cancel = CancelToken::default();
    cancel.cancel();
    assert!(svc.check_for_updates(&cancel).is_err());
    assert_eq!(Counts::get(&counts.nets), 1);
}

#[test]
fn the_diagnostics_export_is_metadata_only() {
    let p = Profile::new("svc-diag");
    p.five_surfaces();
    p.plant_sentinels();
    let counts = Arc::new(Counts::default());
    let svc = service_with(&p, spy_ports(&counts));
    scan_all(&svc);
    let preview = svc.diagnostics_preview().unwrap();
    assert!(preview.contains("\"detected_clients\"") && preview.contains("codex-cli"));
    let target = p.sandbox.p("diagnostics.zip");
    let summary = svc.export_diagnostics(&target).unwrap();
    assert_eq!(summary.entries.len(), 2);
    let bytes = std::fs::read(&target).unwrap();
    let entries = ams_platform::diag::read_stored_zip(&bytes).unwrap();
    assert_eq!(entries.len(), 2);
    let home = p.home.to_string_lossy().to_lowercase();
    for (name, data) in &entries {
        let text = String::from_utf8_lossy(data).to_lowercase();
        assert!(!text.contains(&home), "{name}: a path");
        assert!(
            !text.contains("planted"),
            "{name}: a name from a client file"
        );
        assert!(!text.contains("example.invalid"), "{name}: an address");
        for s in SENTINELS {
            assert!(!text.contains(&s.to_lowercase()), "{name}: {s}");
        }
    }
    assert!(!contains_bytes(&bytes, "ams-fake"));
}

#[test]
fn a_short_name_spelling_of_the_profile_reads_the_same_sources() {
    // The temporary folder of a user with a long name is a short-name path (`USERNA~1`). The
    // profile is created below it and opened once with the short and once with the long spelling.
    let tmp = std::env::temp_dir();
    let p = Profile::new("svc-short");
    p.five_surfaces();
    let long = {
        let counts = Arc::new(Counts::default());
        let svc = service_with(&p, spy_ports(&counts));
        scan_all(&svc)
    };
    let sandbox_name = p.sandbox.root.file_name().unwrap().to_owned();
    let short_home = tmp.join(&sandbox_name).join("profile");
    let mut cfg = p.config();
    cfg.home = short_home.to_string_lossy().into_owned();
    cfg.appdata = short_home
        .join("AppData")
        .join("Roaming")
        .to_string_lossy()
        .into_owned();
    cfg.db_path = p.data.join("short.db");
    let counts = Arc::new(Counts::default());
    let svc =
        ams_app::app::AppService::open(ams_app::build_registry().unwrap(), cfg, spy_ports(&counts))
            .unwrap();
    let short = scan_all(&svc);
    let summary = |v: &ams_view::ClientsView| -> Vec<(ClientId, usize, Vec<String>)> {
        v.clients
            .iter()
            .map(|c| {
                (
                    c.id,
                    c.layers.len(),
                    c.layers
                        .iter()
                        .map(|l| l.path.as_str().to_owned())
                        .collect(),
                )
            })
            .collect()
    };
    assert_eq!(summary(&short), summary(&long));
    assert!(short.diagnostics.is_empty(), "{:?}", short.diagnostics);
}

#[test]
fn the_window_geometry_survives_a_restart() {
    let p = Profile::new("svc-geometry");
    let counts = Arc::new(Counts::default());
    {
        let svc = service_with(&p, spy_ports(&counts));
        assert_eq!(svc.saved_geometry(), None, "nothing saved yet");
        svc.save_geometry(ams_ui::Geometry {
            x: -1500,
            y: 20,
            width: 1100,
            height: 720,
            maximized: true,
        });
    }
    let svc = service_with(&p, spy_ports(&counts));
    assert_eq!(
        svc.saved_geometry(),
        Some(ams_ui::Geometry {
            x: -1500,
            y: 20,
            width: 1100,
            height: 720,
            maximized: true
        })
    );
}
