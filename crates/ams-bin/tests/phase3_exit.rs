#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]
//! The exit criteria of the writable adapters, on a sandbox profile under `%TEMP%` built from the
//! client fixtures, through the real ports, the real metadata store and the registry the product
//! ships. Nothing here starts a client and nothing touches the real profile; the only version
//! evidence is what a scan reads from the sandbox (an npm package manifest, an extension folder
//! name, a pretended Kiro CLI on the path).
//!
//! * FR-SYNC-12: a portable MCP definition and a portable skill move among the supported targets
//!   without replacing target credentials, and the exact old state comes back on rollback.
//! * Journeys B, C, D, F and G (TST-30, TST-31, TST-32, TST-34, TST-35), each through the service
//!   and each walked on the headless user interface.
//! * Instruction sources expose no mutation action anywhere, Raw Config included (TST-28, TST-54).
//! * A Copilot target and every sibling surface show the unverified reason and offer no write.
mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use ams_adapter_api::model::{AdapterId, ArtifactKind as AdapterKind, SourceId, SurfaceId};
use ams_app::app::WriteHooks;
use ams_core::folder::FolderRequest;
use ams_core::plan::TargetRef;
use ams_core::process::CancelToken as CoreCancel;
use ams_core::tree::CandidateTree;
use ams_platform::filewrite::WritePoint;
use ams_service_api::{CancelToken, Service, WriteService};
use ams_ui::Appearance;
use ams_ui::headless::{Headless, Page};
use ams_view::{
    ApplyResultView, ArtifactKind, ClientId, CompatView, ConflictChoice, CoverageState, ItemKey,
    OpId, OperationStateView, RowOp, RowWrite, WarningKind, WritePlanRequest,
};
use common::Profile;
use common::write::*;

// ----------------------------------------------------------------------------------- the sandbox

const PORTABLE_CODEX: &str = "\n[mcp_servers.portable-docs]\nurl = \"https://docs.example.invalid/mcp\"\nbearer_token_env_var = \"AMS_FAKE_TOKEN_P\"\n";

fn world(tag: &str, plant: impl FnOnce(&Profile)) -> World {
    world_with(tag, plant, WriteHooks::default())
}

fn world_with(tag: &str, plant: impl FnOnce(&Profile), hooks: WriteHooks) -> World {
    let p = Profile::new(tag);
    p.five_surfaces();
    plant(&p);
    World::over_with(
        p,
        hooks,
        ams_app::build_registry().expect("shipped registry"),
    )
}

fn read(p: &std::path::Path) -> String {
    std::fs::read_to_string(p).unwrap()
}

fn kiro_path(w: &World) -> std::path::PathBuf {
    w.p.home.join(".kiro").join("settings").join("mcp.json")
}

/// Puts one local server named `sync-probe` into the user file of one client.
fn plant_probe(p: &Profile, client: ClientId) {
    match client {
        ClientId::Codex => p.append(
            ".codex/config.toml",
            "\n[mcp_servers.sync-probe]\ncommand = \"uvx\"\nargs = [\"probe\"]\n",
        ),
        ClientId::Kiro => {
            let path = p.home.join(".kiro/settings/mcp.json");
            let mut doc: serde_json::Value =
                serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            doc["mcpServers"]["sync-probe"] =
                serde_json::json!({ "command": "uvx", "args": ["probe"] });
            std::fs::write(&path, serde_json::to_vec_pretty(&doc).unwrap()).unwrap();
        }
        ClientId::Kilo => {
            let path = p.home.join(".config/kilo/kilo.jsonc");
            let text = std::fs::read_to_string(&path).unwrap();
            let at = text.find("\"local-tool\": {").unwrap();
            let text = format!(
                "{}\"sync-probe\": {{ \"type\": \"local\", \"command\": [\"uvx\", \"probe\"], \"enabled\": true }},\n    {}",
                &text[..at],
                &text[at..]
            );
            std::fs::write(&path, text).unwrap();
        }
        other => panic!("{other:?} has no write row"),
    }
}

fn client_file(w: &World, c: ClientId) -> std::path::PathBuf {
    match c {
        ClientId::Codex => w.codex_path(),
        ClientId::Kiro => kiro_path(w),
        ClientId::Kilo => w.kilo_path(),
        other => panic!("{other:?} has no file under test"),
    }
}

fn trimmed_lines(text: &str) -> Vec<String> {
    text.lines()
        .map(|l| l.trim().trim_end_matches(',').to_owned())
        .filter(|l| !l.is_empty())
        .collect()
}

fn ack_and_apply(
    w: &World,
    review: &ams_view::PlanReview,
) -> Result<ams_view::ApplyOutcome, ams_view::UserFacingError> {
    w.apply_review(review).0
}

/// The row of the coverage view of `name`, from the service.
fn action_row(w: &World, name: &str) -> ams_view::CoverageActionRow {
    w.write
        .coverage_actions(ArtifactKind::Mcp)
        .unwrap()
        .rows
        .into_iter()
        .find(|r| r.label.as_str() == name)
        .unwrap_or_else(|| panic!("no coverage row {name}"))
}

fn has(ui: &Headless, needle: &str) -> bool {
    let s = ui.strings();
    let found = s.iter().any(|s| s.contains(needle));
    if !found {
        println!("--- strings on the page when `{needle}` was missing");
        for x in s.iter().filter(|x| x.len() > 12).take(600) {
            println!("  | {x}");
        }
        for x in s
            .iter()
            .filter(|x| {
                needle
                    .split_whitespace()
                    .next()
                    .is_some_and(|w| x.contains(w))
            })
            .take(20)
        {
            println!("  near: {x}");
        }
    }
    found
}

/// Runs a walk on its own thread: the testing backend keeps the window state in thread locals.
fn walk<F: FnOnce(&Headless) + Send>(w: &World, f: F) {
    std::thread::scope(|s| {
        s.spawn(|| {
            let ui =
                Headless::open_with_writes(w.svc.clone(), w.write.clone(), Appearance::default());
            ui.resize(1280.0, 6000.0);
            ui.scan();
            f(&ui);
            drop(ui);
        })
        .join()
        .unwrap();
    });
}

/// Presses a control and, when there is none by that label, shows what the page has.
fn must_press(ui: &Headless, label: &str) {
    if !ui.press(label) {
        println!("--- no control `{label}`; the page has:");
        for x in ui.strings().iter().filter(|x| x.len() > 3).take(150) {
            println!("  | {x}");
        }
        panic!("no control `{label}`");
    }
}

fn standard_in_ui(ui: &Headless) {
    ui.go(Page::Settings);
    ui.set_mode(1);
    assert!(has(ui, "Standard mode"));
}

// ------------------------------------------------------------------- INV-7: the write rows

#[test]
fn every_write_capable_row_of_the_shipped_registry_is_verified_per_inv_7() {
    let registry = ams_app::build_registry().unwrap();
    let mut mcp_rows = Vec::new();
    for e in registry.entries() {
        let d = &e.descriptor;
        assert!(
            ams_registry::validate(e).is_empty(),
            "{}: the registry rules hold",
            d.id.0
        );
        for r in d.rows.iter().filter(|r| r.write.is_some()) {
            let w = r.write.as_ref().unwrap();
            let range = w.verified_client_range.as_ref().expect("a verified range");
            assert!(!range.min.is_empty() && !range.max.is_empty());
            assert_eq!(
                w.schema_confidence,
                ams_adapter_api::capability::Confidence::Verified
            );
            assert!(!w.operations.is_empty(), "an explicit mutation operation");
            assert!(w.preservation.unknown_fields && w.preservation.credential_bindings);
            assert!(w.proof_tests.iter().any(|t| t == "TST-41"));
            assert_ne!(r.artifact, AdapterKind::Instruction, "INV-8");
            mcp_rows.push(format!(
                "{}/{} {}..{}",
                d.id.0, r.surface.0, range.min, range.max
            ));
        }
    }
    mcp_rows.sort();
    println!("write rows: {mcp_rows:?}");
    assert_eq!(
        mcp_rows,
        [
            "claude-code/claude-code-vscode 2.1.341..2.1.341",
            "cline/cline-vscode 4.1.30..4.1.30",
            "codex/codex-cli 0.125.0..0.125.0",
            "cursor/cursor-editor 3.34.23..3.34.23",
            "kilo/kilo-vscode 7.8.40..7.8.40",
            "kiro/kiro-cli 3.10.3..3.10.3"
        ]
    );
    // the Copilot rows stay unverified (no install, no write table)
    for id in ["copilot-cli", "copilot-vscode"] {
        let e = registry.adapter(&AdapterId(id.into())).unwrap();
        assert!(e.descriptor.rows.iter().all(|r| r.write.is_none()), "{id}");
        assert!(
            e.descriptor
                .skill_writes
                .iter()
                .all(|s| !s.verified && s.verified_client_range.is_none()),
            "{id}"
        );
    }
    let skills: usize = registry
        .entries()
        .iter()
        .flat_map(|e| &e.descriptor.skill_writes)
        .filter(|s| s.verified)
        .count();
    assert_eq!(
        skills, 4,
        "the Codex CLI, Kiro CLI, Claude Code (VS Code) and Cursor editor roots"
    );
}

// -------------------------------------------------------------------------------- FR-SYNC-12

#[test]
fn fr_sync_12_a_portable_mcp_moves_between_every_pair_of_writable_clients() {
    let writable = [ClientId::Codex, ClientId::Kiro, ClientId::Kilo];
    let mut pairs = 0;
    for from in writable {
        for to in writable.into_iter().filter(|t| *t != from) {
            let tag = format!("p3-sync-{pairs}");
            let w = world(&tag, |p| plant_probe(p, from));
            w.standard();
            let caps = w.write.coverage_actions(ArtifactKind::Mcp).unwrap();
            assert_eq!(caps.capability(to).write, RowWrite::Writable, "{to:?}");
            let row = action_row(&w, "sync-probe");
            assert_eq!(row.cells[to.index()].state, CoverageState::Missing);
            assert!(
                caps.offered(&row, to).contains(&RowOp::Add),
                "{from:?} to {to:?}"
            );
            let source = row.cells[from.index()].binding.expect("the source binding");

            let target_before = std::fs::read(client_file(&w, to)).unwrap();
            let source_before = std::fs::read(client_file(&w, from)).unwrap();
            let review = w
                .write
                .create_plan(WritePlanRequest::AddBinding {
                    from: source,
                    to,
                    on_conflict: ConflictChoice::KeepTarget,
                })
                .unwrap_or_else(|e| panic!("{from:?} to {to:?}: {}", e.code));
            assert_ne!(review.compat, CompatView::Blocked);
            let out = ack_and_apply(&w, &review).expect("apply");
            assert_eq!(out.result, ApplyResultView::Applied);
            let after = read(&client_file(&w, to));
            assert!(after.contains("sync-probe"), "{from:?} to {to:?}");
            // what the target held before is all still there, and the source is untouched
            let new_lines = trimmed_lines(&after);
            for l in trimmed_lines(&String::from_utf8_lossy(&target_before)) {
                assert!(new_lines.contains(&l), "{from:?} to {to:?}: lost `{l}`");
            }
            assert_eq!(std::fs::read(client_file(&w, from)).unwrap(), source_before);
            // rollback restores the exact pre-operation bytes
            let preview = w.write.restore_preview(out.operation).unwrap();
            w.write
                .confirm(
                    preview.plan,
                    preview.confirm_token,
                    &preview.required_acks(),
                )
                .unwrap();
            w.write
                .restore(preview.plan, &CancelToken::default(), &mut |_| {})
                .unwrap();
            assert_eq!(std::fs::read(client_file(&w, to)).unwrap(), target_before);
            pairs += 1;
        }
    }
    println!("FR-SYNC-12 MCP: {pairs} target combinations synchronized and rolled back");
    assert_eq!(pairs, 6);
}

fn skill_tree(name: &str, note: &str) -> CandidateTree {
    CandidateTree::new([
        (
            "SKILL.md".to_owned(),
            format!("---\nname: {name}\ndescription: portable skill\nx-vendor: {note}\n---\nbody {note}\n")
                .into_bytes(),
        ),
        ("references/note.md".to_owned(), format!("note {note}\n").into_bytes()),
    ])
    .unwrap()
}

fn skill_target(adapter: &str, surface: &str, source: &str) -> TargetRef {
    TargetRef {
        adapter: AdapterId(adapter.into()),
        surface: SurfaceId(surface.into()),
        source: SourceId(source.into()),
    }
}

/// A folder as `name -> sha256` of every file, for exact comparison.
fn digest_dir(dir: &std::path::Path) -> Vec<(String, String)> {
    use sha2::{Digest, Sha256};
    fn walk(base: &std::path::Path, dir: &std::path::Path, out: &mut Vec<(String, String)>) {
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
                let h: String = Sha256::digest(std::fs::read(&p).unwrap())
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect();
                out.push((rel, h));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

fn run_folder(
    engine: &ams_core::engine::Engine,
    r: &ams_core::folder::FolderReview,
) -> Result<ams_core::folder::FolderApplyReport, ams_core::error::ApplyError> {
    let acks = r.plan.required_acks();
    engine
        .confirm_folder(r.plan.id, r.token, &acks, r.plan.needs_package_confirmation)
        .map_err(ams_core::error::ApplyError::from)?;
    engine.apply_folder(r.plan.id, &CoreCancel::default(), &mut |_| {})
}

#[test]
fn fr_sync_12_a_portable_skill_moves_between_the_two_verified_skill_roots() {
    let w = world("p3-skill", |_| {});
    w.standard();
    let engine = w
        .write
        .engine()
        .expect("the engine exists in Standard mode");
    let codex = skill_target("codex", "codex-cli", "codex.skills");
    let kiro = skill_target("kiro", "kiro-cli", "kiro.skills");
    let codex_root = w.p.home.join(".agents").join("skills");
    let kiro_root = w.p.home.join(".kiro").join("skills");
    let mut combos = 0;
    for (from, to, to_root) in [(&codex, &kiro, &kiro_root), (&kiro, &codex, &codex_root)] {
        assert!(
            engine
                .offered_operations(to, AdapterKind::Skill)
                .contains(&ams_core::ops::Operation::AddBinding),
            "the verified skill row offers an install"
        );
        let name = format!("portable-{combos}");
        let before = digest_dir(to_root);
        let r = engine
            .create_folder_plan(FolderRequest::Install {
                target: to.clone(),
                name: name.clone(),
                tree: skill_tree(&name, "one"),
            })
            .unwrap_or_else(|e| panic!("{} to {}: {e}", from.adapter.0, to.adapter.0));
        assert_eq!(r.plan.changes.len(), 2);
        let _ = from;
        let done = run_folder(&engine, &r).expect("install");
        assert_eq!(done.result, ams_core::txports::AuditResult::Succeeded);
        let on_disk = digest_dir(&to_root.join(&name));
        assert_eq!(on_disk.len(), 2);
        // the vendor field the skill carries survives the write
        assert!(read(&to_root.join(&name).join("SKILL.md")).contains("x-vendor: one"));
        // an update, then a rollback of it, puts the exact tree back
        let u = engine
            .create_folder_plan(FolderRequest::Update {
                target: to.clone(),
                name: name.clone(),
                tree: skill_tree(&name, "two"),
            })
            .unwrap();
        let upd = run_folder(&engine, &u).expect("update");
        assert_ne!(digest_dir(&to_root.join(&name)), on_disk);
        let back = engine
            .create_folder_plan(FolderRequest::Restore {
                operation: upd.operation,
            })
            .unwrap();
        run_folder(&engine, &back).expect("restore");
        assert_eq!(
            digest_dir(&to_root.join(&name)),
            on_disk,
            "the exact tree is back"
        );
        // remove, and the old inventory of the root is what it was
        let rm = engine
            .create_folder_plan(FolderRequest::Remove {
                target: to.clone(),
                name: name.clone(),
            })
            .unwrap();
        run_folder(&engine, &rm).expect("remove");
        assert_eq!(digest_dir(to_root), before, "the root holds what it held");
        combos += 1;
    }
    // every folder operation has its tree record and its audit record in the real store
    assert_eq!(w.count("SELECT count(*) FROM operation_tree"), 8);
    assert_eq!(
        w.count("SELECT count(*) FROM audit_history WHERE result = 'succeeded'"),
        8
    );
    assert_eq!(
        w.count("SELECT count(*) FROM operation_path WHERE path_token NOT LIKE '$%'"),
        0,
        "the journal holds tokenized paths only"
    );
    println!(
        "FR-SYNC-12 skills: {combos} combinations, install, update, rollback and removal each"
    );
}

#[test]
fn a_skill_into_a_missing_root_creates_that_one_folder_and_the_rollback_removes_it() {
    let w = world("p3-skill-root", |p| {
        std::fs::remove_dir_all(p.home.join(".kiro").join("skills")).unwrap();
    });
    w.standard();
    let engine = w.write.engine().unwrap();
    let kiro = skill_target("kiro", "kiro-cli", "kiro.skills");
    let root = w.p.home.join(".kiro").join("skills");
    assert!(!root.exists());
    let r = engine
        .create_folder_plan(FolderRequest::Install {
            target: kiro.clone(),
            name: "fresh".into(),
            tree: skill_tree("fresh", "one"),
        })
        .unwrap();
    assert_eq!(
        r.plan.new_root.as_deref(),
        Some("$KIRO_HOME/skills"),
        "the plan shows the new folder"
    );
    assert!(!root.exists(), "planning creates nothing");
    let done = run_folder(&engine, &r).unwrap();
    assert!(root.join("fresh").join("SKILL.md").exists());
    let undo = engine
        .create_folder_plan(FolderRequest::Restore {
            operation: done.operation,
        })
        .unwrap();
    run_folder(&engine, &undo).unwrap();
    assert!(
        !root.exists(),
        "the rollback removed the folder and the root"
    );
    assert!(w.p.home.join(".kiro").exists(), "the parent stays");
}

// ----------------------------------------------------------------------------------- Journey B

#[test]
fn journey_b_a_portable_mcp_reaches_kilo_with_its_own_credential_binding_untouched() {
    let w = world("p3-b", |p| p.append(".codex/config.toml", PORTABLE_CODEX));
    w.standard();
    let kilo_before = std::fs::read(w.kilo_path()).unwrap();
    let codex_before = std::fs::read(w.codex_path()).unwrap();
    let caps = w.write.coverage_actions(ArtifactKind::Mcp).unwrap();
    let row = action_row(&w, "portable-docs");
    assert_eq!(
        row.cells[ClientId::Kilo.index()].state,
        CoverageState::Missing
    );
    assert!(caps.offered(&row, ClientId::Kilo).contains(&RowOp::Add));

    // the compare view: the portable structure apart from the credential overrides
    let cmp = w.write.compare_view(row.key).unwrap();
    assert!(cmp.portable.iter().any(|f| f.name.as_str() == "Endpoint"));
    let codex_override = cmp
        .overrides
        .iter()
        .find(|o| o.client == ClientId::Codex)
        .expect("the Codex credential binding is listed");
    assert_eq!(codex_override.bindings[0].name.as_str(), "AMS_FAKE_TOKEN_P");
    assert_eq!(codex_override.bindings[0].value.label(), "Redacted value");
    let kilo_class = cmp
        .compat
        .iter()
        .find(|c| c.client == ClientId::Kilo)
        .unwrap();
    assert_ne!(kilo_class.class, CompatView::Blocked);
    for copilot in [ClientId::CopilotCli, ClientId::CopilotVsCode] {
        let c = cmp.compat.iter().find(|c| c.client == copilot).unwrap();
        assert_eq!(c.class, CompatView::Blocked, "{copilot:?}");
    }

    let review = w
        .write
        .create_plan(WritePlanRequest::AddBinding {
            from: row.key,
            to: ClientId::Kilo,
            on_conflict: ConflictChoice::KeepTarget,
        })
        .unwrap();
    assert!(
        review
            .warnings
            .iter()
            .any(|x| x.kind == WarningKind::CredentialsNotCopied && !x.needs_ack),
        "the review says the credential is not copied"
    );
    let shared = review
        .warnings
        .iter()
        .find(|x| x.kind == WarningKind::SharedSource)
        .expect("the sibling surfaces of Kilo are named");
    assert!(shared.text.as_str().contains("kilo-cli"));
    assert!(!shared.needs_ack);
    let out = ack_and_apply(&w, &review).expect("apply");
    assert_eq!(out.result, ApplyResultView::Applied);
    assert!(
        out.verification.as_str().contains("read back"),
        "{:?}",
        out.verification
    );

    let kilo_after = read(&w.kilo_path());
    assert!(kilo_after.contains("\"portable-docs\""));
    assert!(kilo_after.contains("https://docs.example.invalid/mcp"));
    assert!(
        kilo_after.contains("// synthetic fixture: global layer"),
        "the comment stays"
    );
    assert!(
        !kilo_after.contains("AMS_FAKE_TOKEN_P"),
        "the credential binding is not copied"
    );
    for l in trimmed_lines(&String::from_utf8_lossy(&kilo_before)) {
        assert!(trimmed_lines(&kilo_after).contains(&l), "lost `{l}`");
    }
    assert_eq!(
        std::fs::read(w.codex_path()).unwrap(),
        codex_before,
        "the source file is untouched"
    );

    // validated, auditable, restorable
    w.rescan();
    let _ = w.binding(ClientId::Kilo, "portable-docs");
    let h = w.history();
    assert_eq!(h.rows.len(), 1);
    assert_eq!(h.rows[0].state, OperationStateView::Succeeded);
    assert_eq!(w.count("SELECT count(*) FROM audit_history WHERE result = 'succeeded' AND snapshot_id IS NOT NULL"), 1);
    let guidance = w.write.reload_guidance(out.operation).unwrap();
    assert_eq!(guidance.clients.len(), 1);
    assert_eq!(guidance.clients[0].client, ClientId::Kilo);
    // the Kilo row does not state its reload behaviour, so the guidance never says "nothing to do"
    assert_eq!(
        guidance.clients[0].action,
        ams_view::ReloadAction::RestartClient
    );
    assert!(guidance.clients[0].text.as_str().contains("not verified"));
    let preview = w.write.restore_preview(out.operation).unwrap();
    w.write
        .confirm(
            preview.plan,
            preview.confirm_token,
            &preview.required_acks(),
        )
        .unwrap();
    w.write
        .restore(preview.plan, &CancelToken::default(), &mut |_| {})
        .unwrap();
    assert_eq!(std::fs::read(w.kilo_path()).unwrap(), kilo_before);
}

#[test]
fn journey_b_a_target_with_a_different_credential_binding_keeps_it_when_the_structure_is_updated() {
    let w = world("p3-b2", |p| {
        p.append(".codex/config.toml", PORTABLE_CODEX);
        let path = p.home.join(".config/kilo/kilo.jsonc");
        let text = std::fs::read_to_string(&path).unwrap();
        let at = text.find("\"local-tool\": {").unwrap();
        let text = format!(
            "{}\"portable-docs\": {{ \"type\": \"remote\", \"url\": \"https://old.example.invalid/mcp\", \"headers\": {{ \"X-Kilo-Only\": \"{{env:KILO_ONLY_TOKEN}}\" }}, \"enabled\": true }},\n    {}",
            &text[..at],
            &text[at..]
        );
        std::fs::write(&path, text).unwrap();
    });
    w.standard();
    let codex_item = w.binding(ClientId::Codex, "portable-docs");
    // the same name with other settings is a conflict that needs a choice
    let e = w
        .write
        .create_plan(WritePlanRequest::AddBinding {
            from: codex_item,
            to: ClientId::Kilo,
            on_conflict: ConflictChoice::Skip,
        })
        .err();
    assert!(e.is_some(), "Skip leaves nothing to do");
    let review = w
        .write
        .create_plan(WritePlanRequest::AddBinding {
            from: codex_item,
            to: ClientId::Kilo,
            on_conflict: ConflictChoice::OverwriteTarget,
        })
        .unwrap();
    ack_and_apply(&w, &review).expect("apply");
    let after = read(&w.kilo_path());
    assert!(
        after.contains("https://docs.example.invalid/mcp"),
        "the structure follows the source"
    );
    assert!(!after.contains("https://old.example.invalid/mcp"));
    assert!(
        after.contains("{env:KILO_ONLY_TOKEN}"),
        "the target keeps its own credential binding"
    );
    assert!(
        !after.contains("AMS_FAKE_TOKEN_P"),
        "the source binding is not copied over it"
    );
}

#[test]
fn journey_b_headless_the_coverage_action_plans_reviews_applies_and_shows_where_to_reload() {
    let w = world("p3-b-ui", |p| {
        p.append(".codex/config.toml", PORTABLE_CODEX)
    });
    let kilo_before = std::fs::read(w.kilo_path()).unwrap();
    walk(&w, |ui| {
        ui.go(Page::Coverage);
        assert!(has(
            ui,
            "Read-only mode: switch to Standard mode in Settings to plan a change."
        ));
        standard_in_ui(ui);
        ui.go(Page::Coverage);
        assert!(
            has(ui, "Add portable-docs to Kilo"),
            "the action is offered on the missing cell"
        );
        assert!(
            !has(ui, "Add portable-docs to Copilot CLI"),
            "no action on an unverified client"
        );
        assert!(
            has(ui, "Copilot CLI: not verified on this computer"),
            "the reason is shown"
        );
        assert_eq!(
            std::fs::read(w.kilo_path()).unwrap(),
            kilo_before,
            "nothing changes by itself"
        );
        assert!(ui.press("Add portable-docs to Kilo"));
        assert!(has(ui, "PORTABLE STRUCTURE"));
        assert!(
            has(ui, "AMS_FAKE_TOKEN_P"),
            "the credential binding is named"
        );
        assert!(!has(ui, "SENTINEL"), "no value is shown");
        assert_eq!(
            std::fs::read(w.kilo_path()).unwrap(),
            kilo_before,
            "a plan writes nothing"
        );
        ui.open_review();
        assert!(ui.press("Write to the 1 file(s) listed above"));
        let _ = ui.press_prefix("I reviewed: ");
        assert!(ui.press("Apply to 1 file(s)"));
        assert!(has(ui, "1 of 1 file(s) verified"));
        assert!(has(ui, "RESTART OR RELOAD"));
        assert!(has(
            ui,
            "Restart the client. Kilo: Reload behaviour of the client is not verified."
        ));
        assert!(read(&w.kilo_path()).contains("\"portable-docs\""));
    });
    assert_eq!(w.history().rows.len(), 1);
}

// ----------------------------------------------------------------------------------- Journey C

fn instruction_keys(w: &World, client: ClientId) -> Vec<ItemKey> {
    let tree = w
        .svc
        .inventory(
            ArtifactKind::Instruction,
            &ams_view::InventoryQuery::default(),
        )
        .unwrap();
    tree.nodes
        .iter()
        .filter(|n| n.kind == ams_view::NodeKind::Binding && n.client == Some(client))
        .map(|n| n.key)
        .collect()
}

fn every_request(item: ItemKey) -> Vec<WritePlanRequest> {
    vec![
        WritePlanRequest::AddBinding {
            from: item,
            to: ClientId::Kiro,
            on_conflict: ConflictChoice::KeepTarget,
        },
        WritePlanRequest::UpdateBinding {
            item,
            edit: ams_view::BindingEdit {
                enabled: Some(true),
                endpoint: None,
            },
        },
        WritePlanRequest::DisableBinding { item },
        WritePlanRequest::RemoveBinding { item },
        WritePlanRequest::RemoveEverywhere { items: vec![item] },
        WritePlanRequest::UninstallContent { item },
        WritePlanRequest::RawEdit {
            item,
            text: "# changed\n".into(),
        },
    ]
}

#[test]
fn journey_c_an_instruction_is_compared_and_offers_no_write_or_sync() {
    let w = world("p3-c", |_| {});
    w.standard();
    let before = common::profile_digest(&w.p);
    // the semantic difference: the Codex file wins by override, the Kiro file has an activation set
    let codex = instruction_keys(&w, ClientId::Codex);
    let kiro = instruction_keys(&w, ClientId::Kiro);
    assert!(!codex.is_empty() && !kiro.is_empty());
    let activations = |keys: &[ItemKey]| -> std::collections::BTreeSet<String> {
        keys.iter()
            .filter_map(|k| w.svc.detail(*k).ok())
            .flat_map(|d| d.fields)
            .filter(|f| f.name.as_str() == "Activation")
            .map(|f| f.value.as_str().to_owned())
            .collect()
    };
    let (ca, ka) = (activations(&codex), activations(&kiro));
    println!("activation words: Codex {ca:?}, Kiro {ka:?}");
    assert!(
        !ca.is_empty() && !ka.is_empty(),
        "the activation is shown for both"
    );
    assert_ne!(ca, ka, "the activation differs and is shown");
    // no capability, no action, no plan
    let view = w.write.coverage_actions(ArtifactKind::Instruction).unwrap();
    for row in &view.rows {
        for c in ClientId::ALL {
            assert!(
                view.offered(row, c).is_empty(),
                "{} in {c:?}",
                row.label.as_str()
            );
        }
    }
    for k in codex.iter().chain(&kiro) {
        for req in every_request(*k) {
            let e = w.write.create_plan(req).expect_err("refused");
            assert!(
                matches!(e.code, "AMS-ENG-007" | "AMS-ENG-017"),
                "{}",
                e.code
            );
        }
        assert!(
            w.write.compare_view(*k).is_err(),
            "the compare view is for MCP entries"
        );
    }
    assert_eq!(common::profile_digest(&w.p), before);
    assert_eq!(w.history().rows.len(), 0);
}

#[test]
fn journey_c_headless_the_comparison_shows_the_difference_and_no_mutation_affordance() {
    let w = world("p3-c-ui", |_| {});
    walk(&w, |ui| {
        standard_in_ui(ui);
        ui.go(Page::Coverage);
        ui.select_kind(ArtifactKind::Instruction);
        assert_no_mutation(ui, "the instruction coverage matrix");
        ui.go(Page::Inventory);
        ui.select_kind(ArtifactKind::Instruction);
        let key = instruction_keys(&w, ClientId::Kiro)[0];
        ui.open_item(key);
        assert!(has(ui, "Activation"), "the activation is compared");
        assert_no_mutation(ui, "the instruction detail");
        ui.open_raw();
        assert!(has(ui, "Raw view"));
        assert_no_mutation(ui, "the instruction raw view");
    });
}

/// TST-54: no apply, edit, sync, remove or raw-write entry anywhere on the page.
fn assert_no_mutation(ui: &Headless, page: &str) {
    for s in ui.strings() {
        for word in [
            "Plan a change",
            "Edit as Raw Config",
            "Apply to",
            "Write to the",
            "Add ",
            "Enable ",
            "Disable ",
            "Remove ",
            "Sync",
            "Restore: ",
        ] {
            assert!(
                !s.starts_with(word) || s.starts_with("Remove a "),
                "{page}: a mutation entry `{s}`"
            );
        }
    }
}

// ----------------------------------------------------------------------------------- Journey D

#[test]
fn journey_d_an_edit_after_the_plan_blocks_the_stale_write_and_asks_for_a_rescan() {
    let w = world("p3-d", |p| p.append(".codex/config.toml", PORTABLE_CODEX));
    w.standard();
    let row = action_row(&w, "portable-docs");
    let review = w
        .write
        .create_plan(WritePlanRequest::AddBinding {
            from: row.key,
            to: ClientId::Kilo,
            on_conflict: ConflictChoice::KeepTarget,
        })
        .unwrap();
    w.write
        .confirm(review.plan, review.confirm_token, &review.required_acks())
        .unwrap();
    // another application edits the target after the plan was approved
    let mut edited = read(&w.kilo_path());
    edited.push_str("\n// edited by another application\n");
    std::fs::write(w.kilo_path(), &edited).unwrap();
    let e = w
        .write
        .apply(review.plan, &CancelToken::default(), &mut |_| {})
        .unwrap_err();
    assert_eq!(e.code, "AMS-ENG-005");
    assert!(
        e.next_action.as_str().contains("Rescan"),
        "{}",
        e.next_action.as_str()
    );
    assert_eq!(
        read(&w.kilo_path()),
        edited,
        "the outside edit is never overwritten"
    );
    // a rescan and a new plan work
    w.rescan();
    let again = action_row(&w, "portable-docs");
    let review = w
        .write
        .create_plan(WritePlanRequest::AddBinding {
            from: again.key,
            to: ClientId::Kilo,
            on_conflict: ConflictChoice::KeepTarget,
        })
        .unwrap();
    ack_and_apply(&w, &review).expect("the new plan applies");
    let now = read(&w.kilo_path());
    assert!(now.contains("edited by another application") && now.contains("\"portable-docs\""));
}

#[test]
fn journey_d_headless_the_stale_apply_reports_the_changed_file() {
    let w = world("p3-d-ui", |p| {
        p.append(".codex/config.toml", PORTABLE_CODEX)
    });
    walk(&w, |ui| {
        standard_in_ui(ui);
        ui.go(Page::Coverage);
        assert!(ui.press("Add portable-docs to Kilo"));
        ui.open_review();
        assert!(ui.press("Write to the 1 file(s) listed above"));
        let _ = ui.press_prefix("I reviewed: ");
        let mut edited = read(&w.kilo_path());
        edited.push_str("\n// edited by another application\n");
        std::fs::write(w.kilo_path(), &edited).unwrap();
        ui.apply();
        let _ = ui.press("Apply to 1 file(s)");
        assert!(has(
            ui,
            "A file changed after this plan was made. Nothing was written. Rescan the target and review a new plan."
        ));
        assert!(has(ui, "Rescan and compare"));
        assert_eq!(read(&w.kilo_path()), edited);
    });
}

// ----------------------------------------------------------------------------------- Journey F

#[derive(Default)]
struct Trip {
    armed: Mutex<bool>,
    hits: Mutex<Vec<String>>,
}

fn trip_hooks(t: &Arc<Trip>, file: &'static str) -> WriteHooks {
    let t = Arc::clone(t);
    WriteHooks {
        write: Some(Arc::new(move |point, path| {
            let name = path.to_string_lossy().to_lowercase();
            if *t.armed.lock().unwrap() {
                t.hits.lock().unwrap().push(format!("{point:?} {name}"));
                if point == WritePoint::TempWritten && name.ends_with(file) {
                    return Some(112); // disk full, after the first temporary file was prepared
                }
            }
            None
        })),
        lock_wait: Some(Duration::from_millis(200)),
        ..WriteHooks::default()
    }
}

fn three_files(w: &World) -> WritePlanRequest {
    remove_everywhere(vec![
        w.binding(ClientId::Codex, "local-tool"),
        w.binding(ClientId::Kiro, "local-tool"),
        w.binding(ClientId::Kilo, "local-tool"),
    ])
}

fn originals3(w: &World) -> [Vec<u8>; 3] {
    [
        std::fs::read(w.codex_path()).unwrap(),
        std::fs::read(kiro_path(w)).unwrap(),
        std::fs::read(w.kilo_path()).unwrap(),
    ]
}

#[test]
fn journey_f_a_multi_file_operation_that_fails_after_its_first_temporary_file_recovers_every_file()
{
    let t = Arc::new(Trip::default());
    let w = world_with("p3-f", |_| {}, trip_hooks(&t, "kilo.jsonc"));
    w.standard();
    let before = originals3(&w);
    let review = w.write.create_plan(three_files(&w)).unwrap();
    assert_eq!(review.targets.len(), 3);
    *t.armed.lock().unwrap() = true;
    let (r, _) = w.apply_review(&review);
    *t.armed.lock().unwrap() = false;
    let e = r.unwrap_err();
    assert_eq!(e.code, "AMS-ENG-011");
    assert!(
        e.what_was_protected.as_str().contains("restored")
            || e.what_was_protected.as_str().contains("Nothing"),
        "{}",
        e.what_was_protected.as_str()
    );
    assert_eq!(
        originals3(&w),
        before,
        "active config stays at the pre-operation state"
    );
    let rows = w.history().rows;
    assert_eq!(rows.len(), 1);
    assert!(
        matches!(
            rows[0].state,
            OperationStateView::Recovered | OperationStateView::Failed
        ),
        "{:?}",
        rows[0].state
    );
    assert_eq!(w.history().recovery_required, 0);
    assert!(w.temp_files(&w.codex_path()).is_empty());
    assert!(w.temp_files(&w.kilo_path()).is_empty());
    assert!(w.temp_files(&kiro_path(&w)).is_empty());
    println!(
        "journey F: {:?} after a failure at the second file, 3 files byte identical",
        rows[0].state
    );
}

#[test]
fn journey_f_headless_the_failure_reports_the_recovery_result() {
    let t = Arc::new(Trip::default());
    let w = world_with(
        "p3-f-ui",
        |p| {
            for c in [ClientId::Codex, ClientId::Kiro, ClientId::Kilo] {
                plant_probe(p, c);
            }
        },
        trip_hooks(&t, "kilo.jsonc"),
    );
    let before = originals3(&w);
    walk(&w, |ui| {
        standard_in_ui(ui);
        ui.go(Page::Inventory);
        // the key of this scan: the window scanned again when it opened
        let group = action_row(&w, "sync-probe").key;
        ui.open_item(group);
        ui.plan_from_detail();
        ui.build_plan(4, 0, 0);
        let _ = ui.press_prefix("Build plan");
        let _ = ui.press("Continue");
        ui.open_review();
        must_press(ui, "Write to the 3 file(s) listed above");
        let _ = ui.press_prefix("I reviewed: ");
        *t.armed.lock().unwrap() = true;
        assert!(ui.press("Apply to 3 file(s)"));
        *t.armed.lock().unwrap() = false;
        assert!(has(ui, "A file could not be written."));
        assert!(
            has(
                ui,
                "A file had been written and was restored from the snapshot"
            ) || has(ui, "Nothing was written."),
            "the recovery result is reported"
        );
    });
    assert_eq!(originals3(&w), before);
}

// ----------------------------------------------------------------------------------- Journey G

const KILO_ONLY: &str = "kilo-only";

fn plant_kilo_only(p: &Profile) {
    let path = p.home.join(".config/kilo/kilo.jsonc");
    let text = std::fs::read_to_string(&path).unwrap();
    let at = text.find("\"local-tool\": {").unwrap();
    let text = format!(
        "{}\"{KILO_ONLY}\": {{ \"type\": \"remote\", \"url\": \"https://only.example.invalid/mcp\", \"enabled\": true }},\n    {}",
        &text[..at],
        &text[at..]
    );
    std::fs::write(&path, text).unwrap();
}

#[test]
fn journey_g_a_gap_shows_the_missing_copilot_binding_and_a_manual_sync_changes_nothing_by_itself() {
    let w = world("p3-g", plant_kilo_only);
    let before = common::profile_digest(&w.p);
    let view = w.write.coverage_actions(ArtifactKind::Mcp).unwrap();
    let row = action_row(&w, KILO_ONLY);
    for copilot in [ClientId::CopilotCli, ClientId::CopilotVsCode] {
        assert_eq!(
            row.cells[copilot.index()].state,
            CoverageState::Missing,
            "{copilot:?}"
        );
        assert!(
            view.offered(&row, copilot).is_empty(),
            "{copilot:?} has no write"
        );
        let cap = view.capability(copilot);
        assert_eq!(cap.write, RowWrite::Unverified);
        assert!(
            cap.reason_text()
                .as_str()
                .contains("not verified on this computer")
        );
    }
    // the manual sync is offered where a verified row exists
    for c in [ClientId::Codex, ClientId::Kiro] {
        assert_eq!(row.cells[c.index()].state, CoverageState::Missing);
        assert!(view.offered(&row, c).contains(&RowOp::Add), "{c:?}");
    }
    assert_eq!(
        common::profile_digest(&w.p),
        before,
        "viewing the gap changes nothing"
    );
    assert_eq!(w.history().rows.len(), 0);
    // a manual sync into Codex changes only the Codex file
    w.standard();
    let kilo_before = std::fs::read(w.kilo_path()).unwrap();
    let kiro_before = std::fs::read(kiro_path(&w)).unwrap();
    let review = w
        .write
        .create_plan(WritePlanRequest::AddBinding {
            from: row.cells[ClientId::Kilo.index()].binding.unwrap(),
            to: ClientId::Codex,
            on_conflict: ConflictChoice::KeepTarget,
        })
        .unwrap();
    assert_eq!(
        common::profile_digest(&w.p),
        before,
        "the plan wrote nothing"
    );
    ack_and_apply(&w, &review).expect("apply");
    assert!(read(&w.codex_path()).contains(KILO_ONLY));
    assert_eq!(std::fs::read(w.kilo_path()).unwrap(), kilo_before);
    assert_eq!(std::fs::read(kiro_path(&w)).unwrap(), kiro_before);
    // and Copilot is still refused at the engine, whatever the request
    let e = w
        .write
        .create_plan(WritePlanRequest::AddBinding {
            from: row.cells[ClientId::Kilo.index()].binding.unwrap(),
            to: ClientId::CopilotCli,
            on_conflict: ConflictChoice::KeepTarget,
        })
        .expect_err("refused");
    assert!(
        matches!(e.code, "AMS-ENG-006" | "AMS-ENG-017"),
        "{}",
        e.code
    );
}

#[test]
fn journey_g_headless_the_matrix_offers_the_manual_sync_and_names_the_copilot_reason() {
    let w = world("p3-g-ui", plant_kilo_only);
    let before = common::profile_digest(&w.p);
    walk(&w, |ui| {
        standard_in_ui(ui);
        ui.go(Page::Coverage);
        assert!(has(ui, "Missing"));
        assert!(has(ui, "Add kilo-only to Codex"));
        assert!(has(ui, "Add kilo-only to Kiro"));
        assert!(!has(ui, "Add kilo-only to Copilot CLI"));
        assert!(!has(ui, "Add kilo-only to Copilot VS Code"));
        assert!(has(ui, "Copilot CLI: not verified on this computer"));
        assert!(has(ui, "Copilot VS Code: not verified on this computer"));
    });
    assert_eq!(
        common::profile_digest(&w.p),
        before,
        "nothing changed automatically"
    );
}

// ------------------------------------------------------- instruction sources (TST-28, TST-54)

#[test]
fn instruction_sources_expose_no_mutation_action_at_any_layer() {
    let registry = ams_app::build_registry().unwrap();
    let w = world("p3-instr", |_| {});
    w.standard();
    let engine = w.write.engine().unwrap();
    let mut sources = 0;
    let mut config_files = 0;
    for e in registry.entries() {
        let d = &e.descriptor;
        for row in d
            .rows
            .iter()
            .filter(|r| r.artifact == AdapterKind::Instruction)
        {
            // TST-28: the row is read-only and declares no write
            assert!(row.write.is_none(), "{}/{}", d.id.0, row.surface.0);
            // a config file that also lists instruction references is raw-writable as a config
            // file; the references it lists are guarded by the engine (INV-8)
            let config_file = d.rows.iter().any(|r| {
                r.source == row.source && r.artifact == AdapterKind::McpServer && r.write.is_some()
            });
            if config_file {
                config_files += 1;
                continue;
            }
            let target = TargetRef {
                adapter: d.id.clone(),
                surface: row.surface.clone(),
                source: row.source.clone(),
            };
            assert!(
                engine
                    .offered_operations(&target, AdapterKind::Instruction)
                    .is_empty(),
                "{}",
                row.source.0
            );
            // Raw Config included: the engine refuses it for an instruction source
            let raw = engine.create_plan(ams_core::plan::Request::RawEdit {
                target: target.clone(),
                bytes: b"x".to_vec(),
            });
            assert!(
                matches!(
                    raw,
                    Err(ams_core::error::EngineError::InstructionSource
                        | ams_core::error::EngineError::NotWritable { .. })
                ),
                "{}: {:?}",
                row.source.0,
                raw.err()
            );
            let skill = engine.create_folder_plan(FolderRequest::Remove {
                target,
                name: "x".into(),
            });
            assert!(matches!(
                skill,
                Err(ams_core::error::EngineError::InstructionSource
                    | ams_core::error::EngineError::NotWritable { .. })
            ));
            sources += 1;
        }
    }
    println!(
        "TST-28: {sources} pure instruction sources, none writable, Raw Config refused on each; {config_files} config-file rows list instruction references"
    );
    assert!(sources >= 5, "{sources}");
    // through the service: every item key of every client, every request
    let tree = w
        .svc
        .inventory(
            ArtifactKind::Instruction,
            &ams_view::InventoryQuery::default(),
        )
        .unwrap();
    let mut tried = 0;
    for n in tree
        .nodes
        .iter()
        .filter(|n| n.kind == ams_view::NodeKind::Binding)
    {
        for req in every_request(n.key) {
            assert!(w.write.create_plan(req).is_err());
            tried += 1;
        }
    }
    println!("TST-54: {tried} mutation requests on instruction items, all refused");
    assert!(tried >= 7);
    assert_eq!(w.history().rows.len(), 0);
    let _ = OpId(0);
}

// ----------------------------------------------- Copilot and the sibling surfaces: unverified

#[test]
fn a_copilot_target_and_every_sibling_surface_show_the_unverified_reason_and_offer_no_write() {
    let w = world("p3-sib", |_| {});
    w.standard();
    let engine = w.write.engine().unwrap();
    let registry = ams_app::build_registry().unwrap();
    let mut surfaces = 0;
    for e in registry.entries() {
        let d = &e.descriptor;
        for row in d
            .rows
            .iter()
            .filter(|r| r.artifact == AdapterKind::McpServer && r.write.is_none())
        {
            let target = TargetRef {
                adapter: d.id.clone(),
                surface: row.surface.clone(),
                source: row.source.clone(),
            };
            assert!(
                engine
                    .offered_operations(&target, AdapterKind::McpServer)
                    .is_empty(),
                "{}/{} offers a write",
                d.id.0,
                row.surface.0
            );
            let r = engine.create_plan(ams_core::plan::Request::RawEdit {
                target,
                bytes: b"{}".to_vec(),
            });
            assert!(
                matches!(r, Err(ams_core::error::EngineError::NotWritable { .. })),
                "{}/{}: {:?}",
                d.id.0,
                row.surface.0,
                r.err()
            );
            surfaces += 1;
        }
    }
    // Copilot CLI, Copilot in VS Code, Codex desktop and IDE, Kiro IDE, Kilo CLI and JetBrains, and
    // the other Kilo sources of the same surfaces
    println!("unverified or read-only MCP rows: {surfaces}, none offers a write");
    assert!(surfaces >= 6, "{surfaces}");
    let view = w.write.coverage_actions(ArtifactKind::Mcp).unwrap();
    for c in [ClientId::CopilotCli, ClientId::CopilotVsCode] {
        let cap = view.capability(c);
        assert_eq!(cap.write, RowWrite::Unverified);
        assert!(cap.ops.is_empty());
        assert!(
            cap.reason_text()
                .as_str()
                .contains("not verified on this computer")
        );
    }
    for c in [ClientId::Codex, ClientId::Kiro, ClientId::Kilo] {
        let cap = view.capability(c);
        assert_eq!(cap.write, RowWrite::Writable, "{c:?}");
        let reason = cap.reason.as_ref().expect("the siblings are named");
        assert!(
            reason
                .as_str()
                .contains("read the same file and stay read only"),
            "{}",
            reason.as_str()
        );
    }
    // a verified row with a version outside its range turns Unverified with the numbers
    let w2 = world("p3-sib-v", |p| {
        p.install_client_versions("0.126.0", "7.8.40")
    });
    let v2 = w2.write.coverage_actions(ArtifactKind::Mcp).unwrap();
    let codex = v2.capability(ClientId::Codex);
    assert_eq!(codex.write, RowWrite::Unverified);
    let text = codex.reason_text().as_str().to_owned();
    assert!(
        text.contains("0.126.0") && text.contains("0.125.0"),
        "{text}"
    );
    w2.standard();
    let e = w2
        .write
        .create_plan(WritePlanRequest::DisableBinding {
            item: w2.binding(ClientId::Codex, "local-tool"),
        })
        .expect_err("refused");
    assert_eq!(e.code, "AMS-ADP-002");
}
