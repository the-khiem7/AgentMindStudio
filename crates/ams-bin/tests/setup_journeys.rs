#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The setup file journeys of Phase 7 (AMS-D132 to AMS-D138, TST-62, TST-67 to TST-69, TST-71, TST-72,
//! TST-74, TST-76 and the service side of TST-61, TST-63 to TST-66 and TST-75): the real service over
//! sandbox profiles under `%TEMP%`, the real store, the real file port. No client is started, no real
//! profile is read and no window opens. Every secret is a synthetic sentinel.

mod common;

use ams_app::app::SetupSide;
use ams_service_api::{SetupService, WriteService};
use ams_view::{
    ClientId, ConflictChoice, PlanReview, SetupExportRequest, SetupImportView, SetupPick,
    UserFacingError, WarningKind, WritePlanRequest,
};
use common::setup::{SENTINEL, export_named, key_of, out_dir, plant_servers, side};
use common::write::{World, sha};
use sha2::{Digest, Sha256};

fn new_world(tag: &str) -> World {
    World::new(tag, ams_app::app::WriteHooks::default())
}

/// Plans the import of one server of a read file into one client.
fn plan(
    w: &World,
    view: &SetupImportView,
    name: &str,
    to: ClientId,
    on_conflict: ConflictChoice,
) -> Result<PlanReview, UserFacingError> {
    let index = view
        .servers
        .iter()
        .find(|s| s.name.as_str() == name)
        .unwrap()
        .index;
    w.write.create_plan(WritePlanRequest::AddFromSetup {
        read: view.read,
        servers: vec![SetupPick { index, on_conflict }],
        to,
    })
}

fn portable(w: &World, client: ClientId, name: &str) -> String {
    let key = w.binding(client, name);
    let v = w.write.compare_view(key).unwrap();
    // a client that does not state the flag means enabled, and the file says so
    format!("{:?}", v.portable).replace("SafeText(\"not stated\")", "SafeText(\"yes\")")
}

fn hash_bytes(b: &[u8]) -> String {
    Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

/// A source world with the servers planted, its setup side and a written file of the two good ones.
fn exported(tag: &str) -> (World, std::sync::Arc<SetupSide>, std::path::PathBuf) {
    let a = new_world(tag);
    plant_servers(&a);
    let sa = side(&a);
    let (path, r) = export_named(
        &a,
        &sa,
        &["setup-local", "setup-remote"],
        "ams-setup.amssetup.json",
    );
    r.unwrap();
    (a, sa, path)
}

// ---- TST-71: export, then import on another sandbox gives the same servers ----

#[test]
fn tst71_export_then_import_gives_the_same_servers_with_the_secrets_named() {
    let (a, _sa, path) = exported("setup-a-roundtrip");
    let file_before = std::fs::read(&path).unwrap();
    let b = new_world("setup-b-roundtrip");
    b.standard();
    let sb = side(&b);
    let view = sb.import_read(&path.to_string_lossy()).unwrap();
    assert_eq!(view.servers.len(), 2);
    let local = view
        .servers
        .iter()
        .find(|s| s.name.as_str() == "setup-local")
        .unwrap();
    let names: Vec<&str> = local.secret_names.iter().map(|s| s.as_str()).collect();
    assert_eq!(
        names,
        ["SETUP_API_KEY_VAR"],
        "the name of the secret, never a value"
    );
    assert!(
        view.servers
            .iter()
            .all(|s| s.per_client.len() == ClientId::COUNT)
    );

    for client in [ClientId::Codex, ClientId::Kilo] {
        for name in ["setup-local", "setup-remote"] {
            let review = plan(&b, &view, name, client, ConflictChoice::KeepTarget).unwrap();
            if name == "setup-local" {
                assert!(
                    review
                        .warnings
                        .iter()
                        .any(|w| w.kind == WarningKind::CredentialsNotCopied),
                    "the secret names are listed as needing a binding in the target"
                );
            }
            let (r, _) = b.apply_review(&review);
            r.unwrap();
        }
        b.rescan();
        for name in ["setup-local", "setup-remote"] {
            assert_eq!(
                portable(&b, client, name),
                portable(&a, ClientId::Kiro, name),
                "{client:?} {name}"
            );
        }
    }
    // no secret value anywhere in the target files and the setup file is byte identical
    for p in [b.codex_path(), b.kilo_path()] {
        let t = std::fs::read_to_string(p).unwrap();
        assert!(!t.contains(SENTINEL));
    }
    assert_eq!(std::fs::read(&path).unwrap(), file_before);
}

// ---- TST-61 and TST-62 through the service ----

#[test]
fn tst61_tst62_a_blocked_export_names_server_and_field_writes_no_file_and_shows_no_value() {
    let a = new_world("setup-a-blocked");
    plant_servers(&a);
    let sa = side(&a);
    let (path, r) = export_named(
        &a,
        &sa,
        &["setup-local", "setup-bad-env", "setup-bad-header"],
        "blocked.amssetup.json",
    );
    let e = r.unwrap_err();
    assert_eq!(e.error.code, "AMS-SET-005");
    let found: Vec<(String, String, &str)> = e
        .findings
        .iter()
        .map(|f| {
            (
                f.server.as_str().to_owned(),
                f.field.as_str().to_owned(),
                f.rule,
            )
        })
        .collect();
    assert!(found.contains(&(
        "setup-bad-env".into(),
        "env.PLAIN_NAME".into(),
        "AMS-SET-005"
    )));
    assert!(found.contains(&(
        "setup-bad-header".into(),
        "header.X-Planted".into(),
        "AMS-SET-005"
    )));
    assert_eq!(found.len(), 2, "the good server has no finding: {found:?}");
    assert!(!path.exists(), "no file, not even a partial one");
    assert!(std::fs::read_dir(out_dir(&a)).unwrap().next().is_none());
    // the value is in no sink of the result
    let shown = format!("{e:?}");
    assert!(!shown.contains(SENTINEL));
    for part in SENTINEL.as_bytes().windows(12) {
        assert!(!shown.contains(std::str::from_utf8(part).unwrap()));
    }
    let preview = format!("{:?}", sa.export_preview().unwrap());
    assert!(!preview.contains(SENTINEL));
}

#[test]
fn an_export_is_allowed_in_read_only_mode_and_changes_no_client_file() {
    let a = new_world("setup-a-readonly");
    plant_servers(&a);
    assert!(
        a.write
            .create_plan(WritePlanRequest::DisableBinding {
                item: ams_view::ItemKey(1)
            })
            .is_err()
    );
    let before = [
        sha(&a.p.home.join(".kiro/settings/mcp.json")),
        sha(&a.codex_path()),
        sha(&a.kilo_path()),
    ];
    let sa = side(&a);
    let (_, r) = export_named(&a, &sa, &["setup-local"], "ro.amssetup.json");
    r.unwrap();
    let after = [
        sha(&a.p.home.join(".kiro/settings/mcp.json")),
        sha(&a.codex_path()),
        sha(&a.kilo_path()),
    ];
    assert_eq!(before, after);
}

#[test]
fn an_empty_selection_and_an_existing_file_are_refused_unless_confirmed() {
    let a = new_world("setup-a-output");
    plant_servers(&a);
    let sa = side(&a);
    let none = sa.export(&SetupExportRequest {
        items: Vec::new(),
        path: out_dir(&a)
            .join("x.amssetup.json")
            .to_string_lossy()
            .into_owned(),
        overwrite: false,
    });
    assert_eq!(none.unwrap_err().error.code, "AMS-SET-011");
    let (path, r) = export_named(&a, &sa, &["setup-local"], "o.amssetup.json");
    r.unwrap();
    let first = std::fs::read(&path).unwrap();
    let (_, again) = export_named(&a, &sa, &["setup-local", "setup-remote"], "o.amssetup.json");
    assert_eq!(again.unwrap_err().error.code, "AMS-SET-007");
    assert_eq!(
        std::fs::read(&path).unwrap(),
        first,
        "the old file is intact"
    );
    let req = SetupExportRequest {
        items: vec![key_of(&sa, "setup-local"), key_of(&sa, "setup-remote")],
        path: path.to_string_lossy().into_owned(),
        overwrite: true,
    };
    sa.export(&req).unwrap();
    assert_ne!(std::fs::read(&path).unwrap(), first);
    // an output inside a client folder is refused and writes nothing
    let bad = a.p.home.join(".kiro").join("x.amssetup.json");
    let r = sa.export(&SetupExportRequest {
        items: vec![key_of(&sa, "setup-local")],
        path: bad.to_string_lossy().into_owned(),
        overwrite: false,
    });
    assert_eq!(r.unwrap_err().error.code, "AMS-SET-008");
    assert!(!bad.exists());
}

// ---- TST-63 to TST-66 and TST-75 through the service ----

#[test]
fn tamper_truncated_wrong_format_and_oversized_files_are_refused_with_their_codes() {
    let (_a, _sa, path) = exported("setup-a-refusals");
    let b = new_world("setup-b-refusals");
    let sb = side(&b);
    let good = std::fs::read(&path).unwrap();
    let probe = |bytes: &[u8], name: &str| -> String {
        let p = out_dir(&b).join(name);
        std::fs::write(&p, bytes).unwrap();
        let before = sha(&p);
        let r = sb.import_read(&p.to_string_lossy());
        assert_eq!(sha(&p), before, "reading never changes the file");
        match r {
            Ok(_) => "OK".into(),
            Err(e) => e.code.to_owned(),
        }
    };
    assert_eq!(probe(&good, "good.amssetup.json"), "OK");
    let text = String::from_utf8(good.clone()).unwrap();
    let tampered = text.replace("setup-demo-pkg", "setup-demo-pkh");
    assert_eq!(
        probe(tampered.as_bytes(), "t1.amssetup.json"),
        "AMS-SET-002"
    );
    for i in 0..8 {
        let cut = good.len() * i / 8;
        assert_eq!(
            probe(&good[..cut], "cut.amssetup.json"),
            "AMS-SET-004",
            "cut {i}/8"
        );
    }
    let wrong = text.replacen("\"format\": 1", "\"format\": 2", 1);
    assert_eq!(probe(wrong.as_bytes(), "w.amssetup.json"), "AMS-SET-001");
    let mut big = good.clone();
    big.resize(262_145, b' ');
    assert_eq!(probe(&big, "big.amssetup.json"), "AMS-SET-003");
    let mut limit = good.clone();
    limit.resize(262_144, b' ');
    assert_eq!(probe(&limit, "limit.amssetup.json"), "OK");
    assert_eq!(
        sb.import_read(&out_dir(&b).join("missing.amssetup.json").to_string_lossy())
            .unwrap_err()
            .code,
        "AMS-SET-010"
    );
}

#[test]
fn a_setup_file_changed_after_it_was_read_is_refused_at_plan_time() {
    let (_a, _sa, path) = exported("setup-a-changed");
    let b = new_world("setup-b-changed");
    b.standard();
    let sb = side(&b);
    let view = sb.import_read(&path.to_string_lossy()).unwrap();
    let target_before = sha(&b.codex_path());
    let mut bytes = std::fs::read(&path).unwrap();
    bytes.push(b'\n');
    std::fs::write(&path, &bytes).unwrap();
    let e = plan(
        &b,
        &view,
        "setup-local",
        ClientId::Codex,
        ConflictChoice::KeepTarget,
    )
    .unwrap_err();
    assert_eq!(e.code, "AMS-SET-012");
    assert_eq!(sha(&b.codex_path()), target_before);
    assert_eq!(b.snapshot_dirs(), 0);
}

// ---- TST-67: a changed target is refused ----

#[test]
fn tst67_an_import_over_a_target_that_changed_after_the_plan_is_refused() {
    let (_a, _sa, path) = exported("setup-a-extchange");
    let b = new_world("setup-b-extchange");
    b.standard();
    let sb = side(&b);
    let view = sb.import_read(&path.to_string_lossy()).unwrap();
    let setup_before = sha(&path);
    let review = plan(
        &b,
        &view,
        "setup-remote",
        ClientId::Codex,
        ConflictChoice::KeepTarget,
    )
    .unwrap();
    // an outside editor changes the target file after the plan was built
    let mut t = std::fs::read_to_string(b.codex_path()).unwrap();
    t.push_str("\n# edited outside\n");
    std::fs::write(b.codex_path(), &t).unwrap();
    let edited = sha(&b.codex_path());
    let (r, _) = b.apply_review(&review);
    let e = r.unwrap_err();
    assert_eq!(e.code, "AMS-ENG-005");
    assert_eq!(
        sha(&b.codex_path()),
        edited,
        "the target is byte identical to the outside edit"
    );
    assert_eq!(sha(&path), setup_before, "the setup file is byte identical");
}

// ---- TST-68: restore after import ----

#[test]
fn tst68_restore_after_an_import_returns_the_target_to_its_bytes_before_the_plan() {
    let (_a, _sa, path) = exported("setup-a-restore");
    let b = new_world("setup-b-restore");
    b.standard();
    let sb = side(&b);
    let view = sb.import_read(&path.to_string_lossy()).unwrap();
    let before = std::fs::read(b.codex_path()).unwrap();
    let review = plan(
        &b,
        &view,
        "setup-local",
        ClientId::Codex,
        ConflictChoice::KeepTarget,
    )
    .unwrap();
    let (r, _) = b.apply_review(&review);
    let out = r.unwrap();
    assert_ne!(
        std::fs::read(b.codex_path()).unwrap(),
        before,
        "the import wrote"
    );
    let preview = b.write.restore_preview(out.operation).unwrap();
    b.write
        .confirm(
            preview.plan,
            preview.confirm_token,
            &preview.required_acks(),
        )
        .unwrap();
    b.write
        .restore(
            preview.plan,
            &ams_service_api::CancelToken::default(),
            &mut |_| {},
        )
        .unwrap();
    assert_eq!(std::fs::read(b.codex_path()).unwrap(), before);
    assert_eq!(hash_bytes(&before), sha(&b.codex_path()));
}

// ---- TST-69: nothing changes without a confirmed plan ----

#[test]
fn tst69_an_unconfirmed_plan_and_a_read_change_no_byte_anywhere() {
    let (_a, _sa, path) = exported("setup-a-noconfirm");
    let b = new_world("setup-b-noconfirm");
    b.standard();
    let sb = side(&b);
    let files = [
        b.codex_path(),
        b.kilo_path(),
        b.p.home.join(".kiro/settings/mcp.json"),
    ];
    let before: Vec<String> = files.iter().map(|p| sha(p)).collect();
    let setup_before = sha(&path);
    let ops_before = b.history().rows.len();
    let view = sb.import_read(&path.to_string_lossy()).unwrap();
    let review = plan(
        &b,
        &view,
        "setup-local",
        ClientId::Codex,
        ConflictChoice::KeepTarget,
    )
    .unwrap();
    // the plan exists and is not confirmed: drop it
    b.write.cancel_plan(review.plan).unwrap();
    let again = plan(
        &b,
        &view,
        "setup-remote",
        ClientId::Kilo,
        ConflictChoice::KeepTarget,
    )
    .unwrap();
    // applying without a confirmation is refused
    let r = b.write.apply(
        again.plan,
        &ams_service_api::CancelToken::default(),
        &mut |_| {},
    );
    assert!(r.is_err());
    let after: Vec<String> = files.iter().map(|p| sha(p)).collect();
    assert_eq!(before, after);
    assert_eq!(sha(&path), setup_before);
    assert_eq!(b.snapshot_dirs(), 0);
    assert_eq!(
        b.history().rows.len(),
        ops_before,
        "no operation was recorded"
    );
    assert!(b.temp_files(&b.codex_path()).is_empty());
}

// ---- Read-only mode ----

#[test]
fn read_only_mode_reads_and_shows_a_file_but_applies_nothing() {
    let (_a, _sa, path) = exported("setup-a-mode");
    let b = new_world("setup-b-mode");
    let sb = side(&b);
    let view = sb.import_read(&path.to_string_lossy()).unwrap();
    assert_eq!(view.servers.len(), 2);
    let before = sha(&b.codex_path());
    let e = plan(
        &b,
        &view,
        "setup-local",
        ClientId::Codex,
        ConflictChoice::KeepTarget,
    )
    .unwrap_err();
    assert_eq!(e.code, "AMS-ENG-027");
    assert_eq!(sha(&b.codex_path()), before);
}

// ---- TST-72: a name conflict ----

#[test]
fn tst72_a_name_conflict_keeps_the_target_unless_overwrite_is_chosen_for_that_server() {
    let (_a, _sa, path) = exported("setup-a-conflict");
    let b = new_world("setup-b-conflict");
    b.standard();
    // the target already holds the name with another command
    b.p.append(
        ".codex/config.toml",
        "\n[mcp_servers.setup-local]\ncommand = \"other-tool\"\nargs = [\"--x\"]\n",
    );
    b.rescan();
    let sb = side(&b);
    let view = sb.import_read(&path.to_string_lossy()).unwrap();
    let before = std::fs::read(b.codex_path()).unwrap();
    // keep target: nothing to write
    let e = plan(
        &b,
        &view,
        "setup-local",
        ClientId::Codex,
        ConflictChoice::KeepTarget,
    )
    .unwrap_err();
    assert_eq!(e.code, "AMS-ENG-019");
    assert_eq!(std::fs::read(b.codex_path()).unwrap(), before);
    // overwrite: a plan with the diff, applied only on confirmation
    let review = plan(
        &b,
        &view,
        "setup-local",
        ClientId::Codex,
        ConflictChoice::OverwriteTarget,
    )
    .unwrap();
    assert!(!review.targets[0].diff.is_empty());
    assert_eq!(
        std::fs::read(b.codex_path()).unwrap(),
        before,
        "a plan writes nothing"
    );
    let (r, _) = b.apply_review(&review);
    r.unwrap();
    let after = std::fs::read_to_string(b.codex_path()).unwrap();
    assert!(after.contains("setup-demo-pkg") && !after.contains("other-tool"));
}

// ---- TST-74: which clients can receive an import ----

#[test]
fn tst74_read_only_clients_and_unproved_versions_cannot_be_picked_and_show_their_reason() {
    let (_a, _sa, path) = exported("setup-a-targets");
    let b = new_world("setup-b-targets");
    let sb = side(&b);
    let view = sb.import_read(&path.to_string_lossy()).unwrap();
    let t = |c: ClientId| view.targets.iter().find(|t| t.client == c).unwrap();
    for c in [ClientId::CopilotCli, ClientId::CopilotVsCode] {
        assert!(!t(c).pickable);
        assert_eq!(
            t(c).reason.as_ref().unwrap().as_str(),
            "Read only: no verified write row"
        );
    }
    for c in [ClientId::Codex, ClientId::Kilo] {
        assert!(t(c).pickable, "{c:?}");
        assert!(t(c).reason.is_none());
    }
    // a client that is not in the sandbox
    for c in [ClientId::ClaudeCode, ClientId::Cursor, ClientId::Cline] {
        assert!(!t(c).pickable);
        assert!(t(c).reason.is_some());
    }
}

#[test]
fn tst74_only_the_six_proved_rows_are_writable_in_the_shipped_registry() {
    use ams_adapter_api::model::{AdapterId, ArtifactKind as K};
    let reg = ams_app::build_registry().unwrap();
    let mut writable: Vec<&str> = Vec::new();
    for c in ClientId::ALL {
        let id = AdapterId(
            match c {
                ClientId::CopilotCli => "copilot-cli",
                ClientId::CopilotVsCode => "copilot-vscode",
                ClientId::Codex => "codex",
                ClientId::Kiro => "kiro",
                ClientId::Kilo => "kilo",
                ClientId::ClaudeCode => "claude-code",
                ClientId::Cursor => "cursor",
                ClientId::Cline => "cline",
            }
            .to_owned(),
        );
        let has = reg.adapter(&id).is_some_and(|e| {
            e.descriptor
                .rows
                .iter()
                .any(|r| r.artifact == K::McpServer && r.write.is_some())
        });
        if has {
            writable.push(c.label());
        }
    }
    writable.sort_unstable();
    assert_eq!(
        writable,
        ["Claude Code", "Cline", "Codex", "Cursor", "Kilo", "Kiro"],
        "the six proved rows and no other"
    );
}

// ---- TST-76: the named secrets are not stored ----

#[test]
fn tst76_the_named_secrets_are_listed_and_the_new_target_entry_holds_no_credential() {
    let (_a, _sa, path) = exported("setup-a-secrets");
    let b = new_world("setup-b-secrets");
    b.standard();
    let sb = side(&b);
    let view = sb.import_read(&path.to_string_lossy()).unwrap();
    let shown = format!("{view:?}");
    assert!(shown.contains("SETUP_API_KEY_VAR") && shown.contains("SETUP_REMOTE_TOKEN"));
    assert!(!shown.contains(SENTINEL));
    let review = plan(
        &b,
        &view,
        "setup-local",
        ClientId::Codex,
        ConflictChoice::KeepTarget,
    )
    .unwrap();
    let (r, _) = b.apply_review(&review);
    r.unwrap();
    let t = std::fs::read_to_string(b.codex_path()).unwrap();
    let block = t
        .split("[mcp_servers.setup-local")
        .nth(1)
        .unwrap_or_default();
    assert!(
        !block.contains("SETUP_API_KEY_VAR"),
        "no credential binding in the new entry"
    );
    assert!(!t.contains(SENTINEL));
}
