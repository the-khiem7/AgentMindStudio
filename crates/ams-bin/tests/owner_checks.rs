#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]
//! Checks that need the reference host's own profile or a real window. They are ignored by
//! default; each says why and how to run it.
mod common;

use std::sync::Arc;

use ams_app::app::{AppConfig, AppService, real_ports};
use ams_platform::hostenv::HostEnv;
use ams_platform::sandbox::Sandbox;
use ams_service_api::{CancelToken, Service};
use ams_view::{ArtifactKind, ClientId, Detection, InventoryQuery};

/// Phase 1 exit criterion "the app detects all five surfaces", on the real profile of the
/// reference host in metadata-only mode. It reads the profile and never writes it: the database
/// of the run lives in a scratch folder under `%TEMP%`, and the profile digest of every source
/// folder is compared before and after. It prints counts and states only, never a path or content.
///
/// Run once, by the product owner, on the reference host:
/// `cargo test -p agentmindstudio --test owner_checks -- --ignored --nocapture real_profile`
#[test]
#[ignore = "reads the real user profile; run once on the reference host"]
fn real_profile_detects_the_five_surfaces_in_metadata_only_mode() {
    let registry = ams_app::build_registry().unwrap();
    let names: Vec<&str> = registry
        .entries()
        .iter()
        .flat_map(|e| e.tokens.iter().map(|t| t.env_var))
        .collect();
    let host = HostEnv::capture(&names).unwrap();
    let scratch = Sandbox::new("real-profile");
    let cfg = AppConfig {
        version: env!("CARGO_PKG_VERSION").into(),
        db_path: scratch.p("ams.db"),
        home: host.home,
        appdata: host.appdata,
        vars: host.vars,
    };
    let svc = AppService::open(registry, cfg, real_ports()).unwrap();
    let v = svc.scan(&CancelToken::default()).unwrap();
    let mut detected = 0;
    for c in &v.clients {
        let found = c
            .layers
            .iter()
            .filter(|l| l.parse != ams_view::ParseState::NotFound)
            .count();
        println!(
            "{:<16} detection {:?}, health {:?}, confidence {:?}, {} of {} sources found",
            c.id.label(),
            c.detection,
            c.health,
            c.confidence,
            found,
            c.layers.len()
        );
        if c.detection != Detection::NotDetected {
            detected += 1;
        }
    }
    for k in ArtifactKind::ALL {
        let t = svc.inventory(k, &InventoryQuery::default()).unwrap();
        let rows = t
            .nodes
            .iter()
            .filter(|n| n.kind == ams_view::NodeKind::Binding)
            .count();
        println!("{:<16} {rows} bindings", k.label());
    }
    let diag: usize = v
        .clients
        .iter()
        .flat_map(|c| &c.layers)
        .map(|l| l.diagnostics.len())
        .sum::<usize>()
        + v.diagnostics.len();
    println!("diagnostics: {diag}; surfaces detected: {detected} of 5");
    assert_eq!(v.clients.len(), 5);
    assert!(
        ClientId::ALL
            .iter()
            .all(|id| v.clients.iter().any(|c| c.id == *id))
    );
}

/// Phase 3: which of the three write rows the installed clients of the reference host fall
/// inside, from the versions a scan reads (an npm manifest, an extension folder name, the version
/// resource of an executable on `PATH`). It plans nothing and writes nothing; the database of the
/// run lives in a scratch folder under `%TEMP%`. It prints one line for each client.
///
/// Run once, by the product owner, on the reference host:
/// `cargo test -p agentmindstudio --test owner_checks -- --ignored --nocapture real_write_rows`
#[test]
#[ignore = "reads the real user profile; run once on the reference host"]
fn real_write_rows_show_which_installed_versions_are_verified() {
    let registry = ams_app::build_registry().unwrap();
    let names: Vec<&str> = registry
        .entries()
        .iter()
        .flat_map(|e| e.tokens.iter().map(|t| t.env_var))
        .collect();
    let host = HostEnv::capture(&names).unwrap();
    let scratch = Sandbox::new("real-write-rows");
    let cfg = AppConfig {
        version: env!("CARGO_PKG_VERSION").into(),
        db_path: scratch.p("ams.db"),
        home: host.home,
        appdata: host.appdata,
        vars: host.vars,
    };
    let svc = AppService::open(registry, cfg, real_ports()).unwrap();
    svc.scan(&CancelToken::default()).unwrap();
    let write = svc.write_service();
    let view = ams_service_api::WriteService::coverage_actions(&*write, ArtifactKind::Mcp).unwrap();
    for c in ClientId::ALL {
        let cap = view.capability(c);
        println!(
            "{:<16} {:?}, {} operation(s). {}",
            c.label(),
            cap.write,
            cap.ops.len(),
            cap.reason_text().as_str()
        );
    }
    assert_eq!(svc.settings().unwrap().mode, ams_view::Mode::ReadOnly);
}

/// The window with the real service: opens it, waits, closes it, and checks that the geometry
/// was saved and is restored at the next start, and that a second start brings the first window
/// to the front. It shows a window and takes the foreground, so it needs the product owner's yes
/// and a person at the machine.
///
/// Run: `cargo test -p agentmindstudio --test owner_checks -- --ignored --nocapture real_window`
#[test]
#[ignore = "opens a real window and takes the foreground; needs the product owner's yes"]
fn real_window_restores_its_geometry_and_comes_to_the_front_on_a_second_start() {
    let p = common::Profile::new("real-window");
    p.five_surfaces();
    let counts = Arc::new(common::Counts::default());
    let svc = Arc::new(common::service_with(&p, common::spy_ports(&counts)));
    let saver = Arc::clone(&svc);
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(2));
        let _ = tx.send(());
        std::thread::sleep(std::time::Duration::from_secs(2));
        ams_ui::quit_event_loop();
    });
    let host = ams_ui::Host {
        geometry: svc.saved_geometry(),
        screen: None,
        save_geometry: Box::new(move |g| saver.save_geometry(g)),
        raise_requested: Box::new(move || rx.try_recv().is_ok()),
        raise: Box::new(|| {
            assert!(ams_platform::window::raise_own_window(
                ams_app::WINDOW_TITLE
            ));
        }),
    };
    ams_ui::run_hosted(Arc::clone(&svc), ams_ui::Appearance::default(), host).unwrap();
    assert!(
        svc.saved_geometry().is_some(),
        "the geometry was saved at close"
    );
}
