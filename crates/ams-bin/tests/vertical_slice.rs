#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]
//! The first read-only vertical slice, headless (Phase 1 exit criterion): the real service reads a
//! sandbox profile built from the fixtures, and the real screens on the Slint testing backend show
//! it through Overview, Clients, Inventory and Coverage. Every displayed item shows its source path,
//! scope, ownership and adapter confidence, and no credential planted in the sandbox reaches a
//! rendered string, an accessible label, a log line or the database. No window opens and no
//! operating-system input is sent.
mod common;

use std::sync::Arc;

use ams_platform::logging::{LogConfig, Logging};
use ams_service_api::Service;
use ams_ui::Appearance;
use ams_ui::headless::{Headless, Page};
use ams_view::{ArtifactKind, InventoryQuery, NodeKind};
use common::*;

#[test]
fn the_vertical_slice_shows_every_item_with_its_four_facts_and_leaks_no_secret() {
    let p = Profile::new("slice");
    assert!(p.five_surfaces() > 20);
    p.plant_sentinels();
    let before = profile_digest(&p);
    let counts = Arc::new(Counts::default());
    let service = Arc::new(service_with(&p, spy_ports(&counts)));

    // the product log of this run, as a file, to search afterwards
    let log_dir = p.sandbox.p("logs");
    std::fs::create_dir_all(&log_dir).unwrap();
    let logging = Logging::build(&LogConfig::new(&log_dir)).unwrap();
    let mut strings: Vec<String> = Vec::new();
    let mut shown_rows = 0usize;
    let mut shown_layers = 0usize;

    tracing::dispatcher::with_default(logging.dispatch(), || {
        let ui = Headless::open(service.clone(), Appearance::default());
        // the whole page inside the view: the accessibility tree holds only what can be seen
        ui.resize(1280.0, 12000.0);
        // Overview before the first scan lists the places that will be read; nothing was read yet
        strings.extend(ui.strings());
        assert_eq!(Counts::get(&counts.fs_reads), 0);
        assert!(
            strings.iter().any(|s| s.contains("$CODEX_HOME")),
            "the places to be read are listed"
        );

        ui.go(Page::Overview);
        ui.scan();
        let overview = ui.strings();
        let view = service.clients().unwrap();
        assert!(
            overview
                .iter()
                .any(|s| s.contains("ready") || s.contains("warning")),
            "the overview summarizes the scan"
        );
        // Overview: every surface with its health and its adapter confidence
        for c in &view.clients {
            assert!(
                overview
                    .iter()
                    .any(|s| s.contains(c.name.as_str()) && s.contains("adapter confidence")),
                "{} is shown with its adapter confidence",
                c.name.as_str()
            );
        }
        strings.extend(overview);

        // Clients: every layer of every surface with its path, owner and adapter confidence
        ui.go(Page::Clients);
        for (i, c) in view.clients.iter().enumerate() {
            // a client with no file in the sandbox shows the "not detected" page, not its layers
            if c.health == ams_view::Health::NotDetected {
                continue;
            }
            ui.select_client(i32::try_from(i).unwrap());
            let now = ui.strings();
            for l in &c.layers {
                shown_layers += 1;
                let want = format!("source {}, {}, ", l.path.as_str(), l.scope.label());
                assert!(
                    now.iter().any(|s| s.contains(&want)
                        && s.contains(&format!("owned by {}", l.ownership.label()))
                        && s.contains(&format!("adapter confidence {}", l.confidence.label()))),
                    "{}: layer {} does not show path, owner and confidence",
                    c.name.as_str(),
                    l.path.as_str()
                );
            }
            strings.extend(now);
        }
        // Inventory and Coverage, one family at a time
        for kind in ArtifactKind::ALL {
            ui.go(Page::Inventory);
            ui.select_kind(kind);
            let now = ui.strings();
            let tree = service.inventory(kind, &InventoryQuery::default()).unwrap();
            for n in tree.nodes.iter().filter(|n| n.kind != NodeKind::Group) {
                let want = format!(
                    "Source {}, {}, owned by {}, adapter confidence {}.",
                    n.source_path.as_str(),
                    n.scope.label(),
                    n.ownership.label(),
                    n.confidence.label()
                );
                assert!(
                    now.iter()
                        .any(|s| s.contains(&want) && s.contains(n.label.as_str())),
                    "{kind:?}: {} does not show `{want}`",
                    n.label.as_str()
                );
                shown_rows += 1;
            }
            strings.extend(now);

            ui.go(Page::Coverage);
            ui.select_kind(kind);
            let cov = ui.strings();
            let view = service.coverage(kind).unwrap();
            for r in &view.rows {
                assert!(
                    cov.iter().any(|s| s.contains(r.label.as_str())),
                    "{}",
                    r.label.as_str()
                );
            }
            strings.extend(cov);
        }

        // structured detail and the redacted raw view of the first rows of every family
        for kind in ArtifactKind::ALL {
            ui.go(Page::Inventory);
            ui.select_kind(kind);
            for row in [1, 2] {
                ui.open_inventory_row(row);
                strings.extend(ui.strings());
                ui.open_raw();
                strings.extend(ui.strings());
                ui.go(Page::Inventory);
            }
        }
        ui.go(Page::Settings);
        strings.extend(ui.strings());
        ui.about();
        strings.extend(ui.strings());
    });
    logging.finish();

    assert!(
        shown_rows > 30 && shown_layers > 20,
        "{shown_rows} rows, {shown_layers} layers"
    );
    assert!(strings.len() > 500, "{} strings read", strings.len());

    // the whole service output, too: every view model of the run as debug text
    let mut service_text = String::new();
    for kind in ArtifactKind::ALL {
        let t = service.inventory(kind, &InventoryQuery::default()).unwrap();
        for n in t.nodes.iter().filter(|n| n.kind != NodeKind::Group) {
            service_text.push_str(&format!(
                "{:?}\n{:?}\n",
                service.detail(n.key).unwrap(),
                service.raw(n.key).unwrap()
            ));
        }
        service_text.push_str(&format!("{:?}\n", service.coverage(kind).unwrap()));
    }
    service_text.push_str(&format!("{:?}\n", service.clients().unwrap()));

    let log_bytes = all_bytes(&log_dir);
    assert!(!log_bytes.is_empty(), "the run wrote log lines");
    drop(service);
    let db_bytes = all_bytes(&p.data);
    assert!(db_bytes.len() > 1000);
    for s in SENTINELS {
        assert!(
            !strings.iter().any(|x| x.contains(s)),
            "{s} reached a rendered string or an accessible label"
        );
        assert!(!service_text.contains(s), "{s} reached a view model");
        assert!(!contains_bytes(&log_bytes, s), "{s} reached the log");
        assert!(!contains_bytes(&db_bytes, s), "{s} reached the database");
    }
    // the planted names are non-secret and shown; the values are not
    assert!(strings.iter().any(|x| x.contains("planted-remote")));
    assert!(
        strings
            .iter()
            .any(|x| x.contains("Redacted value") || x.contains("[redacted]"))
    );

    assert_eq!(Counts::get(&counts.fs_mutations), 0);
    assert_eq!(Counts::get(&counts.runs), 0);
    assert_eq!(Counts::get(&counts.nets), 0);
    assert_eq!(profile_digest(&p), before, "the profile is unchanged");
    println!(
        "vertical slice: {} strings read, {shown_rows} inventory rows and {shown_layers} layers each with source path, scope, owner and confidence; {} log bytes and {} database bytes searched for {} planted values",
        strings.len(),
        log_bytes.len(),
        db_bytes.len(),
        SENTINELS.len()
    );
}
