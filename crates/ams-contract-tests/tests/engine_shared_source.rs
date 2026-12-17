//! A plan whose source is read by other surfaces of the client names them (introduction 5): the
//! picked surface carries the verified row, its siblings stay read-only, and the review says that
//! the change reaches them too. The sentence is `ams_registry::compat::shared_source_note`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use ams_adapter_api::model::{McpArtifactSpec, Transport};
use ams_core::conflict::CarryNote;
use ams_core::plan::{Request, WarningKind};
use common::engine::*;

fn add(target: ams_core::plan::TargetRef) -> Request {
    Request::AddBinding {
        target,
        artifact: McpArtifactSpec {
            name: "fetch".into(),
            transport: Transport::Local {
                command: "uvx".into(),
                args: vec!["fetch-mcp".into()],
            },
            enabled: Some(true),
        },
        on_conflict: None,
        carried: CarryNote::default(),
    }
}

#[test]
fn a_plan_for_a_shared_source_names_the_sibling_surfaces_and_needs_no_acknowledgement() {
    let w = World::new();
    w.put(CODEX_PATH, b"");
    let r = w.review(add(codex_target()));
    let note = r
        .plan
        .warnings
        .iter()
        .find(|x| x.kind == WarningKind::SharedSource)
        .expect("a shared source warning");
    assert!(!note.needs_ack);
    assert!(note.subject.contains("codex-desktop"), "{}", note.subject);
    assert!(note.subject.contains("codex-ide"), "{}", note.subject);
    assert!(
        !note.subject.contains("codex-cli"),
        "the picked surface is not a sibling"
    );
    assert!(note.subject.ends_with("The change reaches them too."));
    assert!(r.plan.required_acks().is_empty());
    // the review text carries the same sentence
    let view = ams_core::present::review(
        &r.plan,
        r.token,
        "$AMS_DATA/snapshots",
        1 << 30,
        &ams_core::redact::Redactor::new(),
    );
    let shown = view
        .warnings
        .iter()
        .find(|x| x.kind == ams_view::WarningKind::SharedSource)
        .expect("in the review");
    assert!(shown.text.as_str().contains("codex-desktop"));
}

#[test]
fn removing_everywhere_asks_for_one_acknowledgement_about_several_files() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    w.put(KILO_PATH, KILO_SAMPLE.as_bytes());
    let r = w.review(Request::RemoveEverywhere {
        targets: vec![
            (codex_target(), "docs".into()),
            (kilo_target(), "docs".into()),
        ],
    });
    let several = r
        .plan
        .warnings
        .iter()
        .filter(|x| x.kind == WarningKind::MultiTarget)
        .count();
    assert_eq!(several, 1, "one warning, so one box in the review");
    assert!(r.plan.required_acks().contains(&WarningKind::MultiTarget));
}
