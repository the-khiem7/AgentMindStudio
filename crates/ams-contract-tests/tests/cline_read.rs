//! Fixture-driven read tests of the Cline adapter (TST-1 to TST-21, TST-37 to TST-40, AMS-D115,
//! AMS-D118, AMS-D119): every case of `fixtures/clients/cline` (read only) is read through the real
//! read service over fake file systems, with the real adapter. The older MCP locations are
//! read-only deprecated sources with a warning; state kept outside files is not read.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;

use ams_adapter_api::capability::{Lookup, Support};
use ams_adapter_api::error::ErrorCode;
use ams_adapter_api::model::{ArtifactKind, ParseState, ScopeKind, SourceId, SurfaceId};
use ams_adapter_api::tokens::EnvSnapshot;
use ams_core::inventory::{DiagCode, Inventory, Item, ItemBody, ItemKind};
use ams_core::link::LinkFs;
use ams_core::ports::{FakeFs, FsPort};
use ams_core::process::CancelToken;
use ams_core::scan::{FsRoot, Limits, ReadService};
use ams_registry::Registry;
use common::fixtures::{HOME, case_files, summary};

/// The folder `CLINE_DIR` names in the cases that carry a `cline-dir` folder.
const CLINE_DIR: &str = r"C:\custom\cline-dir";

fn registry() -> Registry {
    Registry::new(&[ams_adapter_cline::register])
        .map_err(|f| format!("{f:?}"))
        .unwrap()
}

/// The result of one scan of a fixture case.
struct Scan {
    inv: Inventory,
    before: String,
    after: String,
}

/// Lays the case files out like a profile: `home` is the user profile and `cline-dir` the folder
/// that `CLINE_DIR` names.
fn scan(files: &[(String, Vec<u8>)], links: &[&str]) -> Scan {
    let reg = registry();
    let (home, dir) = (FakeFs::new(), FakeFs::new());
    let mut has_dir = false;
    for (rel, bytes) in files {
        let (top, rest) = rel.split_once('/').unwrap_or((rel, ""));
        match top {
            "home" => home.write_new(rest, bytes).unwrap(),
            "cline-dir" => {
                has_dir = true;
                dir.write_new(rest, bytes).unwrap();
            }
            other => panic!("unknown fixture folder {other}"),
        }
    }
    let digest = |fs: &[&FakeFs]| fs.iter().map(|f| f.digest().unwrap()).collect::<String>();
    let before = digest(&[&home, &dir]);
    let roots = vec![
        FsRoot {
            base: HOME.into(),
            fs: LinkFs::new(home, links),
        },
        FsRoot {
            base: CLINE_DIR.into(),
            fs: LinkFs::new(dir, &[]),
        },
    ];
    let vars: Vec<(&str, &str)> = if has_dir {
        vec![("CLINE_DIR", CLINE_DIR)]
    } else {
        vec![]
    };
    let env = EnvSnapshot::new(Some(HOME), Some(common::fixtures::APPDATA), &vars);
    let svc = ReadService::new(&reg, roots, Limits::default());
    let inv = svc.scan(&env, &[], &CancelToken::default());
    let after = svc
        .roots()
        .iter()
        .map(|r| r.fs.inner().digest().unwrap())
        .collect::<String>();
    Scan { inv, before, after }
}

fn case(artefact: &str, id: &str) -> Scan {
    let files = case_files("cline", artefact, id);
    assert!(!files.is_empty(), "cline/{artefact}/{id} has no files");
    let s = scan(&files, &[]);
    assert_eq!(
        s.before, s.after,
        "{artefact}/{id}: the scan changed the file system"
    );
    s
}

fn src_state(inv: &Inventory, decl: &str) -> Option<ParseState> {
    common::fixtures::source_state(inv, decl, "user")
}

fn items(inv: &Inventory, kind: ItemKind) -> Vec<&Item> {
    inv.items.iter().filter(|i| i.kind == kind).collect()
}

fn names(inv: &Inventory, kind: ItemKind) -> Vec<String> {
    let mut v: Vec<String> = items(inv, kind).iter().map(|i| i.name.clone()).collect();
    v.sort();
    v
}

/// The server `name` declared by the source `decl`.
fn mcp<'a>(inv: &'a Inventory, name: &str, decl: &str) -> &'a Item {
    inv.items
        .iter()
        .find(|i| {
            i.kind == ItemKind::Mcp
                && i.name == name
                && inv.sources[i.source]
                    .consumers
                    .iter()
                    .any(|c| c.decl.0 == decl)
        })
        .unwrap_or_else(|| panic!("no server {name} in {decl}\n{}", summary(inv, "cline")))
}

fn body(i: &Item) -> &ams_core::inventory::McpView {
    let ItemBody::Mcp(v) = &i.body else {
        panic!("not an MCP item")
    };
    v
}

fn warnings(inv: &Inventory, code: ErrorCode) -> usize {
    inv.diagnostics
        .iter()
        .filter(|d| d.code == DiagCode::Adapter(code))
        .count()
}

// ------------------------------------------------------------------------------------- MCP

#[test]
fn the_nested_transport_shape_is_read_with_its_disabled_flag() {
    let s = case("mcp", "valid-layers");
    let inv = &s.inv;
    assert_eq!(src_state(inv, "cline.mcp"), Some(ParseState::Valid));
    let local = body(mcp(inv, "local-tool", "cline.mcp"));
    assert_eq!(local.command.as_ref().unwrap().as_str(), "ams-fake-tool");
    assert_eq!(local.args.len(), 2);
    assert_eq!(local.enabled, Some(true), "`disabled: false` reads as on");
    let remote = body(mcp(inv, "collision", "cline.mcp"));
    assert!(remote.endpoint.is_some() && remote.command.is_none());
    assert_eq!(remote.enabled, None, "no flag, no statement");
    // the credential is a name, never a value
    assert!(
        local
            .credential_refs
            .iter()
            .any(|c| c.name == "AMS_FAKE_LOCAL_TOKEN"),
        "{:?}",
        local.credential_refs
    );
    assert!(
        remote
            .credential_refs
            .iter()
            .any(|c| c.name == "AMS_FAKE_TOKEN_ONE"),
        "{:?}",
        remote.credential_refs
    );
    // no member of the server or of its transport is unknown here
    assert!(
        local.unknown_fields.is_empty(),
        "{:?}",
        local.unknown_fields
    );
    assert!(remote.unknown_fields.is_empty());
}

#[test]
fn the_older_file_is_a_read_only_deprecated_source_with_a_warning_and_nothing_moves() {
    let s = case("mcp", "valid-layers");
    let inv = &s.inv;
    assert_eq!(
        src_state(inv, "cline.mcp.older.vscode"),
        Some(ParseState::Valid)
    );
    // the same name in the current and in the older file: both are listed, none is merged
    let current = mcp(inv, "collision", "cline.mcp");
    let older = mcp(inv, "collision", "cline.mcp.older.vscode");
    assert_ne!(current.id, older.id);
    // no row names an older source, so the engine refuses it as a write target (see cline_rows)
    let e = ams_adapter_cline::register();
    for id in ams_adapter_cline::OLDER {
        assert!(e.descriptor.rows.iter().all(|r| r.source.0 != id), "{id}");
        assert!(e.descriptor.sources.iter().any(|s| s.id.0 == id), "{id}");
    }
    assert!(!current.linked && !older.linked);
    // a visible warning for the one older file that exists
    assert_eq!(
        warnings(inv, ErrorCode::WriteUnsupported),
        1,
        "{}",
        summary(inv, "cline")
    );
    // no older file means no warning
    let none = case("mcp", "unknown-field");
    assert_eq!(warnings(&none.inv, ErrorCode::WriteUnsupported), 0);
    // `before == after` in `case` proves the scan moved and copied nothing
}

#[test]
fn the_older_flat_shape_is_listed_but_unsupported_until_a_real_file_confirms_it() {
    // AMS-D118: the flat shape stays a recalled fixture
    let s = case("mcp", "older-flat-shape");
    assert_eq!(
        src_state(&s.inv, "cline.mcp.older.vscode"),
        Some(ParseState::UnsupportedSchema),
        "{}",
        summary(&s.inv, "cline")
    );
    assert_eq!(warnings(&s.inv, ErrorCode::SchemaUnsupported), 1);
    let flat = body(mcp(&s.inv, "flat-tool", "cline.mcp.older.vscode"));
    assert_eq!(flat.command.as_ref().unwrap().as_str(), "ams-fake-tool");
    assert_eq!(flat.enabled, Some(true));
    assert_eq!(flat.unknown_fields, ["alwaysAllow", "timeout"]);
}

#[test]
fn the_state_declaration_lists_no_server_of_its_own_and_has_a_read_only_row() {
    let s = case("mcp", "valid-layers");
    let n = s
        .inv
        .items
        .iter()
        .filter(|i| {
            i.kind == ItemKind::Mcp
                && s.inv.sources[i.source]
                    .consumers
                    .iter()
                    .any(|c| c.decl.0 == "cline.mcp")
        })
        .count();
    assert_eq!(n, 3, "{}", summary(&s.inv, "cline"));
    assert_eq!(
        src_state(&s.inv, "cline.mcp.state"),
        Some(ParseState::Valid)
    );
    let reg = registry();
    let vs = SurfaceId("cline-vscode".into());
    let Lookup::Known(r) = reg.lookup(&vs, ArtifactKind::McpServer, ScopeKind::RuntimeState) else {
        panic!("no row for the state declaration")
    };
    assert_eq!(r.source, SourceId("cline.mcp.state".into()));
    assert_eq!(r.read, Support::ReadOnly);
    assert!(r.write.is_none());
    // Cline has no managed MCP file and no project-level one
    for scope in [ScopeKind::Managed, ScopeKind::PluginProvided] {
        assert!(matches!(
            reg.lookup(&vs, ArtifactKind::McpServer, scope),
            Lookup::Unknown
        ));
    }
}

#[test]
fn unknown_members_of_the_server_and_of_the_transport_are_listed_by_name() {
    let s = case("mcp", "unknown-field");
    let v = body(mcp(&s.inv, "with-extras", "cline.mcp"));
    assert_eq!(
        v.unknown_fields,
        [
            "x_ams_unknown_field",
            "transport.x_ams_unknown_transport_field"
        ]
    );
    assert_eq!(v.enabled, Some(false), "`disabled: true` reads as off");
}

#[test]
fn credential_binding_differences_between_aliases_are_visible_and_not_structural() {
    let s = case("mcp", "binding-diff");
    let text = summary(&s.inv, "cline");
    assert!(text.contains("AMS_FAKE_TOKEN_A") && text.contains("AMS_FAKE_TOKEN_B"));
    assert!(text.contains("relation"), "{text}");
}

#[test]
fn empty_malformed_comment_duplicate_and_bom_files_report_the_expected_states() {
    let st = |c: &str| src_state(&case("mcp", c).inv, "cline.mcp");
    assert_eq!(st("empty"), Some(ParseState::Empty));
    assert_eq!(st("malformed"), Some(ParseState::Malformed));
    // comments are not documented for this file: the strict reader rejects them
    assert_eq!(st("comments-in-json"), Some(ParseState::Malformed));
    assert!(matches!(
        st("bom-prefixed"),
        Some(ParseState::Valid | ParseState::Empty)
    ));
    // a repeated key is reported and blocks every write (see cline_rows); the file still reads
    let s = case("mcp", "duplicate-key");
    assert_eq!(src_state(&s.inv, "cline.mcp"), Some(ParseState::Valid));
    assert!(summary(&s.inv, "cline").contains("DuplicateKey"));
}

#[test]
fn temporary_siblings_of_the_settings_file_are_not_sources() {
    let s = case("mcp", "leftover-temp-files");
    // the file itself declares nothing; the two leftovers beside it are never opened
    assert_eq!(src_state(&s.inv, "cline.mcp"), Some(ParseState::Empty));
    for src in &s.inv.sources {
        assert!(!src.path.contains(".tmp."), "{}", src.path);
    }
}

#[test]
fn clines_folder_variable_replaces_the_dot_cline_folder() {
    let s = case("mcp", "cline-dir-override");
    let inv = &s.inv;
    // the file below the variable's folder is the current one; the file below the profile is not read
    let src = inv
        .sources
        .iter()
        .find(|x| x.consumers.iter().any(|c| c.decl.0 == "cline.mcp"))
        .unwrap();
    assert!(
        src.path
            .to_ascii_lowercase()
            .starts_with(&CLINE_DIR.to_ascii_lowercase()),
        "{}",
        src.path
    );
    assert!(
        inv.sources
            .iter()
            .all(|x| !x.path.to_ascii_lowercase().contains(".cline")),
        "{}",
        summary(inv, "cline")
    );
    let servers = names(inv, ItemKind::Mcp);
    assert!(!servers.is_empty(), "{}", summary(inv, "cline"));
}

#[test]
fn a_linked_user_file_is_read_only_and_not_followed() {
    let files = case_files("cline", "mcp", "valid-layers");
    let s = scan(&files, &[".cline/data/settings/cline_mcp_settings.json"]);
    let m = mcp(&s.inv, "collision", "cline.mcp");
    assert!(m.linked && m.read_only, "{}", summary(&s.inv, "cline"));
}

// ------------------------------------------------------------------------------------ skills

#[test]
fn skills_are_read_from_the_cline_root_with_the_shared_rules() {
    let st = |c: &str| -> Inventory { case("skill", c).inv };
    let inv = st("valid");
    assert_eq!(names(&inv, ItemKind::Skill), ["ams-valid-skill"]);
    assert_eq!(items(&inv, ItemKind::Skill)[0].state, ParseState::Valid);
    for (c, expected) in [
        ("malformed", ParseState::Malformed),
        ("yaml-invalid-colon", ParseState::Malformed),
        ("no-front-matter", ParseState::Malformed),
        ("name-dir-mismatch", ParseState::Valid),
        ("bom-prefixed", ParseState::Valid),
    ] {
        assert_eq!(items(&st(c), ItemKind::Skill)[0].state, expected, "{c}");
    }
    // an existing root with no skill folder is a valid empty state (TST-38)
    let inv = st("empty-root");
    assert!(items(&inv, ItemKind::Skill).is_empty());
    assert_eq!(src_state(&inv, "cline.skills"), Some(ParseState::Empty));
}

#[test]
fn the_shared_root_and_the_folder_variable_are_read_and_a_duplicate_lists_both() {
    assert_eq!(
        names(&case("skill", "agents-root").inv, ItemKind::Skill),
        ["ams-agents-root-skill"]
    );
    let dup = case("skill", "duplicate-same-name").inv;
    let n = dup
        .items
        .iter()
        .filter(|i| i.kind == ItemKind::Skill && i.name == "ams-dup-skill")
        .count();
    assert_eq!(n, 2, "{}", summary(&dup, "cline"));
    let env = case("skill", "cline-dir-override").inv;
    assert_eq!(names(&env, ItemKind::Skill), ["ams-env-skill"]);
}

#[test]
fn a_linked_skill_folder_is_listed_and_marked() {
    let files = case_files("cline", "skill", "valid");
    let s = scan(&files, &[".cline/skills/ams-valid-skill"]);
    let sk = items(&s.inv, ItemKind::Skill);
    assert_eq!(sk.len(), 1);
    assert!(sk[0].linked && sk[0].read_only);
}

// ------------------------------------------------------------------------------ instructions

fn titles(inv: &Inventory) -> Vec<String> {
    let mut v: Vec<String> = items(inv, ItemKind::Instruction)
        .iter()
        .map(|i| i.entry.clone())
        .collect();
    v.sort();
    v
}

#[test]
fn rules_of_every_documented_root_and_the_shared_instruction_file_are_listed_read_only() {
    let inv = case("instruction", "rules-roots").inv;
    assert_eq!(
        titles(&inv),
        ["ams-rule-a.md", "ams-rule-b.md"],
        "{}",
        summary(&inv, "cline")
    );
    let inv = case("instruction", "agents-md").inv;
    assert_eq!(items(&inv, ItemKind::Instruction).len(), 1);
    for c in [
        "rules-roots",
        "agents-md",
        "toggle-state-not-a-file",
        "empty-file",
        "whitespace-only",
        "bom-prefixed",
        "cline-dir-override",
    ] {
        for i in items(&case("instruction", c).inv, ItemKind::Instruction) {
            assert!(i.read_only, "INV-8: {c}");
        }
    }
}

#[test]
fn empty_blank_and_bom_rules_report_their_states() {
    let one = |c: &str| {
        let inv = case("instruction", c).inv;
        let i = items(&inv, ItemKind::Instruction);
        assert_eq!(i.len(), 1, "{c}");
        (i[0].state, format!("{:?}", i[0].notes))
    };
    assert_eq!(one("empty-file").0, ParseState::Empty);
    assert_eq!(one("whitespace-only").0, ParseState::Empty);
    let (state, notes) = one("bom-prefixed");
    assert_eq!(state, ParseState::Valid);
    assert!(notes.contains("Bom"), "{notes}");
}

#[test]
fn the_rules_folder_variable_is_read_and_the_profile_clinerules_file_is_not_a_source() {
    let inv = case("instruction", "cline-dir-override").inv;
    assert_eq!(
        titles(&inv),
        ["ams-env-rule.md"],
        "{}",
        summary(&inv, "cline")
    );
    // a `.clinerules` file directly under the profile folder is a project rule file
    let inv = case("instruction", "home-clinerules-file").inv;
    assert!(
        items(&inv, ItemKind::Instruction).is_empty(),
        "{}",
        summary(&inv, "cline")
    );
}

// The read service observes a folder source one level deep, but Cline walks the rules folder
// below its subfolders as well (SPK-13 section 5.3). Until the observation can descend into
// grouping folders this test is ignored; it states the wanted behaviour.
#[test]
#[ignore = "gap: the read service observes folder sources one level deep (needs a core change)"]
fn a_rule_below_a_folder_of_the_rules_folder_is_found() {
    let inv = case("instruction", "nested-rules").inv;
    assert_eq!(titles(&inv), ["frontend/ams-nested.md"]);
}

// ----------------------------------------------------------------------------- not readable

#[test]
fn switches_kept_by_the_client_are_not_readable_and_no_source_names_a_store() {
    // AMS-D119: the per-rule switch lives in the client's own state, which AMS never opens
    let inv = case("instruction", "toggle-state-not-a-file").inv;
    assert_eq!(titles(&inv), ["ams-toggled.md"]);
    assert!(
        ams_adapter_cline::NOT_READABLE
            .iter()
            .any(|t| t.contains("per-rule"))
    );
    assert!(
        ams_adapter_cline::NOT_READABLE
            .iter()
            .any(|t| t.contains("per-skill"))
    );
    let e = ams_adapter_cline::register();
    for s in &e.descriptor.sources {
        let t = s.template.to_ascii_lowercase();
        for banned in ["globalstate", "secrets", "providers", "vscdb", ".tmp."] {
            assert!(!t.contains(banned), "{}", s.template);
        }
        // the one file of the settings folder that a source names is the MCP settings file
        if t.contains("/settings/") {
            assert!(t.ends_with("cline_mcp_settings.json"), "{}", s.template);
        }
    }
    // no scanned source is a credential or state file beside the settings
    let inv = case("mcp", "leftover-temp-files").inv;
    for s in &inv.sources {
        let p = s.path.to_ascii_lowercase();
        assert!(!p.contains("secrets") && !p.contains("globalstate"), "{p}");
    }
}
