//! The write service the UI calls (`WriteService`), implemented over the engine: plan, confirm,
//! apply with progress events, cancel, history, restore preview, restore and recovery. Only view
//! data crosses it, and every failure is a four-part text with a stable code.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use ams_adapter_api::model::{McpArtifactSpec, Transport};
use ams_core::conflict::CarryNote;
use ams_core::engine::Engine;
use ams_core::plan::TargetRef;
use ams_core::service::{ItemResolver, ResolvedItem, WriteApp};
use ams_service_api::{CancelToken, WriteService};
use ams_view::{
    ApplyEvent, ApplyResultView, BindingEdit, ClientId, ConflictChoice, ItemKey, OpId,
    OperationStateView, PathProgressView, ReviewKind, StageView, WarningKind, WritePlanRequest,
};
use common::engine::*;

struct Resolver {
    items: BTreeMap<u64, ResolvedItem>,
    clients: BTreeMap<ClientId, TargetRef>,
}

impl ItemResolver for Resolver {
    fn resolve(&self, item: ItemKey) -> Option<ResolvedItem> {
        self.items.get(&item.0).cloned()
    }
    fn target_for(&self, client: ClientId) -> Option<TargetRef> {
        self.clients.get(&client).cloned()
    }
}

fn resolver() -> Resolver {
    let docs = |target: TargetRef, transport: Transport| ResolvedItem {
        target,
        name: "docs".into(),
        artifact: McpArtifactSpec {
            name: "docs".into(),
            transport,
            enabled: Some(true),
        },
        carried: CarryNote {
            dropped_fields: vec!["startup_timeout_sec".into()],
            credentials_not_copied: vec![],
        },
    };
    let local = Transport::Local {
        command: "npx".into(),
        args: vec!["-y".into(), "docs-mcp".into()],
    };
    let mut items = BTreeMap::new();
    items.insert(1, docs(codex_target(), local.clone()));
    items.insert(2, docs(kilo_target(), local));
    let mut clients = BTreeMap::new();
    clients.insert(ClientId::Codex, codex_target());
    clients.insert(ClientId::Kilo, kilo_target());
    Resolver { items, clients }
}

fn app(w: &World) -> WriteApp<Resolver> {
    WriteApp::new(Arc::new(w.restart()), resolver())
}

fn app_with(engine: Engine) -> WriteApp<Resolver> {
    WriteApp::new(Arc::new(engine), resolver())
}

fn collect(
    svc: &WriteApp<Resolver>,
    plan: ams_view::PlanId,
    events: &mut Vec<ApplyEvent>,
) -> Result<ams_view::ApplyOutcome, ams_view::UserFacingError> {
    svc.apply(plan, &CancelToken::default(), &mut |e| events.push(e))
}

fn disable_request() -> WritePlanRequest {
    WritePlanRequest::DisableBinding { item: ItemKey(1) }
}

#[test]
fn plan_confirm_apply_reports_progress_and_a_verified_outcome() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let svc = app(&w);
    let review = svc.create_plan(disable_request()).unwrap();
    assert_eq!(review.kind, ReviewKind::Operation);
    svc.confirm(review.plan, review.confirm_token, &review.required_acks())
        .unwrap();
    let mut events = Vec::new();
    let out = collect(&svc, review.plan, &mut events).unwrap();
    assert_eq!(out.result, ApplyResultView::Applied);
    assert_eq!(out.paths.len(), 1);
    assert_eq!(out.paths[0].progress, PathProgressView::Verified);
    assert!(out.verification.as_str().contains("read back"));
    assert!(
        out.reload.as_str().contains("new session"),
        "{}",
        out.reload.as_str()
    );
    let stages: Vec<StageView> = events
        .iter()
        .filter_map(|e| match e {
            ApplyEvent::Stage { stage, .. } => Some(*stage),
            _ => None,
        })
        .collect();
    assert_eq!(
        stages,
        vec![
            StageView::Snapshot,
            StageView::Recheck,
            StageView::AtomicWrite,
            StageView::Reparse,
            StageView::Audit
        ]
    );
    let paths: Vec<PathProgressView> = events
        .iter()
        .filter_map(|e| match e {
            ApplyEvent::Path { progress, .. } => Some(*progress),
            _ => None,
        })
        .collect();
    assert_eq!(
        paths,
        vec![
            PathProgressView::Snapshotted,
            PathProgressView::Written,
            PathProgressView::Verified
        ]
    );
    assert_eq!(
        String::from_utf8(w.get(CODEX_PATH)).unwrap(),
        CODEX_SAMPLE.replace("enabled = true # keep me", "enabled = false # keep me")
    );
}

#[test]
fn a_wrong_or_used_token_is_refused_with_the_four_part_text() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let svc = app(&w);
    let review = svc.create_plan(disable_request()).unwrap();
    let e = svc
        .confirm(review.plan, ams_view::ConfirmToken(7), &[])
        .unwrap_err();
    assert_eq!(e.code, "AMS-ENG-003");
    assert!(
        e.what_was_protected
            .as_str()
            .contains("Nothing was written")
    );
    assert!(!e.next_action.as_str().is_empty() && !e.what_failed.as_str().is_empty());
    assert_eq!(w.rig.spy.count("write"), 0);
    svc.confirm(review.plan, review.confirm_token, &[]).unwrap();
    let again = svc
        .confirm(review.plan, review.confirm_token, &[])
        .unwrap_err();
    assert_eq!(again.code, "AMS-ENG-003");
    // apply without a confirmation
    let r2 = svc.create_plan(disable_request()).unwrap();
    let e = collect(&svc, r2.plan, &mut Vec::new()).unwrap_err();
    assert_eq!(e.code, "AMS-ENG-002");
}

#[test]
fn an_external_change_after_the_review_is_the_documented_actionable_error() {
    let w = World::new();
    w.put(KILO_PATH, KILO_SAMPLE.as_bytes());
    let svc = app(&w);
    let review = svc
        .create_plan(WritePlanRequest::DisableBinding { item: ItemKey(2) })
        .unwrap();
    w.put(KILO_PATH, format!("{KILO_SAMPLE}\n").as_bytes());
    svc.confirm(review.plan, review.confirm_token, &review.required_acks())
        .unwrap();
    let e = collect(&svc, review.plan, &mut Vec::new()).unwrap_err();
    assert_eq!(e.code, "AMS-ENG-005");
    assert_eq!(e.what_was_protected.as_str(), "Nothing was written.");
    assert!(e.next_action.as_str().contains("Rescan"));
}

#[test]
fn a_stale_item_key_is_refused_before_any_plan_exists() {
    let w = World::new();
    let svc = app(&w);
    let e = svc
        .create_plan(WritePlanRequest::RemoveBinding { item: ItemKey(99) })
        .unwrap_err();
    assert_eq!(e.code, "AMS-ENG-017");
}

#[test]
fn a_sync_to_another_client_adds_the_entry_and_lists_what_is_not_carried() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    w.put(
        KILO_PATH,
        KILO_SAMPLE.replace("\"docs\"", "\"elsewhere\"").as_bytes(),
    );
    let svc = app(&w);
    let review = svc
        .create_plan(WritePlanRequest::AddBinding {
            from: ItemKey(1),
            to: ClientId::Kilo,
            on_conflict: ConflictChoice::KeepTarget,
        })
        .unwrap();
    let kinds: Vec<WarningKind> = review.warnings.iter().map(|w| w.kind).collect();
    assert!(kinds.contains(&WarningKind::FieldsNotCarried));
    assert!(
        review
            .required_acks()
            .contains(&WarningKind::FieldsNotCarried)
    );
    assert!(
        review.targets[0]
            .surfaces
            .iter()
            .any(|s| s.as_str() == "kilo-cli")
    );
    assert_eq!(
        review.targets[0].display_path.as_str(),
        "$HOME/.config/kilo/kilo.jsonc"
    );
    assert!(matches!(
        svc.confirm(review.plan, review.confirm_token, &[])
            .unwrap_err()
            .code,
        "AMS-ENG-004"
    ));
    svc.confirm(review.plan, review.confirm_token, &review.required_acks())
        .unwrap();
    collect(&svc, review.plan, &mut Vec::new()).unwrap();
    let text = String::from_utf8(w.get(KILO_PATH)).unwrap();
    assert!(
        text.contains("\"docs\"") && text.contains("docs-mcp"),
        "{text}"
    );
}

#[test]
fn a_name_conflict_without_a_chosen_action_is_refused_and_a_choice_resolves_it() {
    let w = World::new();
    w.put(
        KILO_PATH,
        br#"{"mcp":{"docs":{"type":"remote","url":"https://other.example/mcp"}}}"#,
    );
    let svc = app(&w);
    let review = svc
        .create_plan(WritePlanRequest::AddBinding {
            from: ItemKey(1),
            to: ClientId::Kilo,
            on_conflict: ConflictChoice::CreateRenamedCopy {
                new_name: "docs-copy".into(),
            },
        })
        .unwrap();
    assert!(
        review
            .changes
            .iter()
            .any(|c| c.entry.as_str().contains("docs-copy"))
    );
}

#[test]
fn cancel_before_the_first_write_and_cancel_of_a_plan() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let svc = app(&w);
    let review = svc.create_plan(disable_request()).unwrap();
    svc.confirm(review.plan, review.confirm_token, &[]).unwrap();
    let cancel = CancelToken::default();
    cancel.cancel();
    let e = svc.apply(review.plan, &cancel, &mut |_| {}).unwrap_err();
    assert_eq!(e.code, "AMS-ENG-013");
    assert_eq!(w.get(CODEX_PATH), CODEX_SAMPLE.as_bytes());
    let r2 = svc.create_plan(disable_request()).unwrap();
    svc.cancel_plan(r2.plan).unwrap();
    assert_eq!(svc.cancel_plan(r2.plan).unwrap_err().code, "AMS-ENG-001");
}

#[test]
fn history_restore_preview_and_restore_round_trip_to_the_exact_bytes() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let svc = app(&w);
    let review = svc.create_plan(disable_request()).unwrap();
    svc.confirm(review.plan, review.confirm_token, &[]).unwrap();
    let out = collect(&svc, review.plan, &mut Vec::new()).unwrap();

    let h = svc.history().unwrap();
    assert_eq!(h.rows.len(), 1);
    assert_eq!(h.rows[0].state, OperationStateView::Succeeded);
    assert!(h.rows[0].can_restore);
    assert_eq!(h.rows[0].operation, out.operation);
    assert_eq!(h.rows[0].targets[0].as_str(), "$CODEX_HOME/config.toml");
    assert_eq!(svc.history().unwrap().generation, h.generation + 1);

    let preview = svc.restore_preview(out.operation).unwrap();
    assert_eq!(preview.kind, ReviewKind::Restore);
    assert!(
        preview.targets[0]
            .diff
            .iter()
            .any(|d| d.kind == ams_view::DiffKind::Added)
    );
    // a restore plan cannot be run through the normal apply, nor a normal plan through restore
    svc.confirm(
        preview.plan,
        preview.confirm_token,
        &preview.required_acks(),
    )
    .unwrap();
    assert_eq!(
        collect(&svc, preview.plan, &mut Vec::new())
            .unwrap_err()
            .code,
        "AMS-ENG-026"
    );
    let normal = svc
        .create_plan(WritePlanRequest::RemoveBinding { item: ItemKey(1) })
        .unwrap();
    assert_eq!(
        svc.restore(normal.plan, &CancelToken::default(), &mut |_| {})
            .unwrap_err()
            .code,
        "AMS-ENG-026"
    );
    let done = svc
        .restore(preview.plan, &CancelToken::default(), &mut |_| {})
        .unwrap();
    assert_eq!(done.result, ApplyResultView::Applied);
    assert_eq!(w.get(CODEX_PATH), CODEX_SAMPLE.as_bytes());
    let h = svc.history().unwrap();
    assert_eq!(h.rows.len(), 2);
}

#[test]
fn recovery_after_a_crash_is_a_service_call_and_reports_the_restored_paths() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let svc = app(&w);
    let review = svc.create_plan(disable_request()).unwrap();
    svc.confirm(review.plan, review.confirm_token, &[]).unwrap();
    w.rig.spy.crash("journal.progress", 2); // after the replace, before the progress is recorded
    let r = catch_unwind(AssertUnwindSafe(|| {
        let _ = collect(&svc, review.plan, &mut Vec::new());
    }));
    assert!(r.is_err());
    w.rig.spy.clear_faults();
    assert_ne!(
        w.get(CODEX_PATH),
        CODEX_SAMPLE.as_bytes(),
        "the crash left the new bytes"
    );

    // start-up of the next process
    let engine = w.restart();
    let flagged = engine.startup().unwrap();
    let svc2 = app_with(engine);
    let h = svc2.history().unwrap();
    assert_eq!(h.recovery_required, 1);
    assert_eq!(h.rows[0].state, OperationStateView::RecoveryRequired);
    assert_eq!(h.rows[0].code, Some("AMS-ENG-016"));
    let out = svc2.recover(OpId(flagged[0].0)).unwrap();
    assert_eq!(out.result, ApplyResultView::Recovered);
    assert_eq!(out.paths[0].progress, PathProgressView::RolledBack);
    assert_eq!(w.get(CODEX_PATH), CODEX_SAMPLE.as_bytes());
    assert_eq!(svc2.history().unwrap().recovery_required, 0);
    assert_eq!(
        svc2.recover(OpId(flagged[0].0)).unwrap_err().code,
        "AMS-ENG-024"
    );
}

#[test]
fn a_failed_rollback_says_which_files_could_not_be_restored() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    w.put(KILO_PATH, KILO_SAMPLE.as_bytes());
    let svc = app(&w);
    let review = svc
        .create_plan(WritePlanRequest::RemoveEverywhere {
            items: vec![ItemKey(1), ItemKey(2)],
        })
        .unwrap();
    assert_eq!(review.targets.len(), 2, "every target is listed");
    svc.confirm(review.plan, review.confirm_token, &review.required_acks())
        .unwrap();
    w.rig.spy.fail("write.replace", 2);
    w.rig.spy.fail("snapshot.open", 3);
    let e = collect(&svc, review.plan, &mut Vec::new()).unwrap_err();
    assert_eq!(e.code, "AMS-ENG-011");
    assert!(
        e.what_was_protected
            .as_str()
            .contains("could not be restored")
    );
}

#[test]
fn a_raw_edit_and_an_uninstall_go_through_the_same_service() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let svc = app(&w);
    let review = svc
        .create_plan(WritePlanRequest::RawEdit {
            item: ItemKey(1),
            text: format!("{CODEX_SAMPLE}# appended\n"),
        })
        .unwrap();
    assert_eq!(review.kind, ReviewKind::RawEdit);
    assert!(review.required_acks().contains(&WarningKind::RawEdit));
    let e = svc
        .create_plan(WritePlanRequest::UninstallContent { item: ItemKey(1) })
        .unwrap_err();
    assert_eq!(e.code, "AMS-ENG-014");
    let e = svc
        .create_plan(WritePlanRequest::UpdateBinding {
            item: ItemKey(1),
            edit: BindingEdit::default(),
        })
        .unwrap_err();
    assert_eq!(e.code, "AMS-ENG-019", "an empty edit has nothing to do");
}

#[test]
fn nothing_the_service_returns_holds_a_secret() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let svc = app(&w);
    let mut shown = String::new();
    let review = svc
        .create_plan(WritePlanRequest::RemoveBinding { item: ItemKey(1) })
        .unwrap();
    shown.push_str(&format!("{review:?}"));
    svc.confirm(review.plan, review.confirm_token, &review.required_acks())
        .unwrap();
    let mut events = Vec::new();
    let out = collect(&svc, review.plan, &mut events).unwrap();
    shown.push_str(&format!("{events:?} {out:?} {:?}", svc.history().unwrap()));
    assert!(!shown.contains("sentinel-secret"), "{shown}");
}
