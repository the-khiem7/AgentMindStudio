//! Fixture-driven read tests of the Cursor adapter (TST-1 to TST-21, TST-37 to TST-40, AMS-D115,
//! AMS-D119): every case of `fixtures/clients/cursor` (read only) is read through the real read
//! service over fake file systems, with the real adapter. The project file of a folder the user
//! added is a closer, read-only layer; state kept outside files is not read.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;

use ams_adapter_api::capability::{Lookup, Support};
use ams_adapter_api::model::{ArtifactKind, ParseState, ScopeKind, SourceId, SurfaceId};
use ams_adapter_api::tokens::EnvSnapshot;
use ams_core::inventory::{Inventory, Item, ItemBody, ItemKind, LayerKind};
use ams_core::link::LinkFs;
use ams_core::ports::{FakeFs, FsPort};
use ams_core::process::CancelToken;
use ams_core::scan::{FsRoot, Limits, ReadService};
use ams_registry::Registry;
use ams_registry::custom::CustomPaths;
use common::fixtures::{HOME, case_files, summary};

const PROJECT_DIR: &str = r"C:\custom\project-layer";

fn registry() -> Registry {
    Registry::new(&[ams_adapter_cursor::register])
        .map_err(|f| format!("{f:?}"))
        .unwrap()
}

/// The result of one scan of a fixture case.
struct Scan {
    inv: Inventory,
    before: String,
    after: String,
}

/// Lays the case files out like a profile: `home` is the user profile and `project-layer` a
/// folder the user added.
fn scan(files: &[(String, Vec<u8>)], links: &[&str]) -> Scan {
    let reg = registry();
    let (home, project) = (FakeFs::new(), FakeFs::new());
    let mut has_project = false;
    for (rel, bytes) in files {
        let (top, rest) = rel.split_once('/').unwrap_or((rel, ""));
        match top {
            "home" => home.write_new(rest, bytes).unwrap(),
            "project-layer" => {
                has_project = true;
                project.write_new(rest, bytes).unwrap();
            }
            other => panic!("unknown fixture folder {other}"),
        }
    }
    let digest = |fs: &[&FakeFs]| fs.iter().map(|f| f.digest().unwrap()).collect::<String>();
    let before = digest(&[&home, &project]);
    let roots = vec![
        FsRoot {
            base: HOME.into(),
            fs: LinkFs::new(home, links),
        },
        FsRoot {
            base: PROJECT_DIR.into(),
            fs: LinkFs::new(project, &[]),
        },
    ];
    let env = EnvSnapshot::new(Some(HOME), Some(common::fixtures::APPDATA), &[]);
    let mut custom = CustomPaths::new();
    if has_project {
        custom
            .add(&reg, "cursor", PROJECT_DIR, "project-layer")
            .unwrap();
    }
    let svc = ReadService::new(&reg, roots, Limits::default());
    let inv = svc.scan(&env, custom.as_slice(), &CancelToken::default());
    let after = svc
        .roots()
        .iter()
        .map(|r| r.fs.inner().digest().unwrap())
        .collect::<String>();
    Scan { inv, before, after }
}

fn case(artefact: &str, id: &str) -> Scan {
    let files = case_files("cursor", artefact, id);
    assert!(!files.is_empty(), "cursor/{artefact}/{id} has no files");
    let s = scan(&files, &[]);
    assert_eq!(
        s.before, s.after,
        "{artefact}/{id}: the scan changed the file system"
    );
    s
}

fn src_state(inv: &Inventory, decl: &str, layer: &str) -> Option<ParseState> {
    common::fixtures::source_state(inv, decl, layer)
}

fn items(inv: &Inventory, kind: ItemKind) -> Vec<&Item> {
    inv.items.iter().filter(|i| i.kind == kind).collect()
}

fn names(inv: &Inventory, kind: ItemKind) -> Vec<String> {
    let mut v: Vec<String> = items(inv, kind).iter().map(|i| i.name.clone()).collect();
    v.sort();
    v
}

fn mcp<'a>(inv: &'a Inventory, name: &str, layer: &str) -> &'a Item {
    inv.items
        .iter()
        .find(|i| i.kind == ItemKind::Mcp && i.name == name && i.layer.name == layer)
        .unwrap_or_else(|| panic!("no server {name} in {layer}\n{}", summary(inv, "cursor")))
}

// ------------------------------------------------------------------------------------- MCP

#[test]
fn the_user_file_and_the_project_file_are_separate_layers() {
    let s = case("mcp", "valid-layers");
    let inv = &s.inv;
    assert_eq!(
        src_state(inv, "cursor.mcp", "user"),
        Some(ParseState::Valid)
    );
    assert_eq!(
        src_state(inv, "cursor.mcp", "project-layer"),
        Some(ParseState::Valid)
    );
    for n in ["collision", "primary-alias", "local-tool"] {
        assert!(!mcp(inv, n, "user").read_only, "{n}");
    }
    // the project file holds the colliding name and the second alias; it is a closer layer
    let project: Vec<&Item> = inv
        .items
        .iter()
        .filter(|i| i.kind == ItemKind::Mcp && i.layer.kind == LayerKind::Custom)
        .collect();
    let mut got: Vec<&str> = project.iter().map(|i| i.name.as_str()).collect();
    got.sort_unstable();
    assert_eq!(
        got,
        ["collision", "secondary-alias"],
        "{}",
        summary(inv, "cursor")
    );
    let collision: Vec<_> = inv
        .items
        .iter()
        .filter(|i| i.kind == ItemKind::Mcp && i.name == "collision")
        .collect();
    assert_eq!(collision.len(), 2, "{}", summary(inv, "cursor"));
    // the credential is a name, never a value; `${env:NAME}` is read as the name NAME
    let ItemBody::Mcp(v) = &mcp(inv, "local-tool", "user").body else {
        panic!("not an MCP item")
    };
    assert!(
        v.credential_refs
            .iter()
            .any(|c| c.name == "AMS_FAKE_LOCAL_TOKEN"),
        "{:?}",
        v.credential_refs
    );
    let text = summary(inv, "cursor");
    assert!(!text.contains("env:AMS_FAKE"), "the prefix is not a name");
}

#[test]
fn the_state_declaration_lists_no_server_of_its_own() {
    let s = case("mcp", "valid-layers");
    let n = s
        .inv
        .items
        .iter()
        .filter(|i| i.kind == ItemKind::Mcp && i.layer.name == "user")
        .count();
    assert_eq!(n, 3, "{}", summary(&s.inv, "cursor"));
    assert_eq!(
        src_state(&s.inv, "cursor.mcp.state", "user"),
        Some(ParseState::Valid)
    );
}

#[test]
fn the_state_declaration_has_a_read_only_row_and_the_project_layer_has_no_write_row() {
    let reg = registry();
    let editor = SurfaceId("cursor-editor".into());
    let Lookup::Known(r) = reg.lookup(&editor, ArtifactKind::McpServer, ScopeKind::RuntimeState)
    else {
        panic!("no row for the state declaration")
    };
    assert_eq!(r.source, SourceId("cursor.mcp.state".into()));
    assert_eq!(r.read, Support::ReadOnly);
    assert!(r.write.is_none());
    // every managed or other scope has no row of its own: Cursor has no managed MCP file
    assert!(matches!(
        reg.lookup(&editor, ArtifactKind::McpServer, ScopeKind::Managed),
        Lookup::Unknown
    ));
}

#[test]
fn unknown_fields_credentials_and_interpolation_forms_are_listed_by_name() {
    let s = case("mcp", "unknown-field");
    let ItemBody::Mcp(v) = &mcp(&s.inv, "with-extras", "user").body else {
        panic!()
    };
    assert_eq!(v.unknown_fields, ["x_ams_unknown_field"]);

    let s = case("mcp", "static-oauth");
    assert_eq!(
        names(&s.inv, ItemKind::Mcp),
        ["oauth-server", "stdio-with-envfile"]
    );
    let text = summary(&s.inv, "cursor");
    // the auth object and the env map give names only
    for name in [
        "AMS_FAKE_CLIENT_ID",
        "AMS_FAKE_CLIENT_SECRET",
        "AMS_FAKE_LOCAL_TOKEN",
    ] {
        assert!(text.contains(name), "{name}: {text}");
    }
    // `type`, `envFile` and `auth` are modelled members, not unknown ones
    for n in ["oauth-server", "stdio-with-envfile"] {
        let ItemBody::Mcp(v) = &mcp(&s.inv, n, "user").body else {
            panic!()
        };
        assert!(v.unknown_fields.is_empty(), "{n}: {:?}", v.unknown_fields);
    }
    // folder forms (`${userHome}`, `${workspaceFolder}`) are no credentials
    let ItemBody::Mcp(v) = &mcp(&s.inv, "stdio-with-envfile", "user").body else {
        panic!()
    };
    let refs: Vec<&str> = v.credential_refs.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(refs, ["AMS_FAKE_LOCAL_TOKEN"]);
}

#[test]
fn credential_binding_differences_between_aliases_are_visible_and_not_structural() {
    let s = case("mcp", "binding-diff");
    let text = summary(&s.inv, "cursor");
    assert!(text.contains("AMS_FAKE_TOKEN_A") && text.contains("AMS_FAKE_TOKEN_B"));
    assert!(text.contains("relation"), "{text}");
}

#[test]
fn empty_malformed_comment_duplicate_and_bom_files_report_the_expected_states() {
    let st = |c: &str| src_state(&case("mcp", c).inv, "cursor.mcp", "user");
    assert_eq!(st("empty"), Some(ParseState::Empty));
    assert_eq!(st("malformed"), Some(ParseState::Malformed));
    // comments are not documented for this file (AMS-Q21): the strict reader rejects them
    assert_eq!(st("comments-in-json"), Some(ParseState::Malformed));
    assert_eq!(st("bom-prefixed"), Some(ParseState::Empty));
    // a repeated key is reported and blocks every write (see cursor_rows); the file still reads
    let s = case("mcp", "duplicate-key");
    assert_eq!(
        src_state(&s.inv, "cursor.mcp", "user"),
        Some(ParseState::Valid)
    );
    assert!(summary(&s.inv, "cursor").contains("DuplicateKey"));
}

#[test]
fn a_linked_user_file_is_read_only_and_not_followed() {
    let files = case_files("cursor", "mcp", "valid-layers");
    let s = scan(&files, &[".cursor/mcp.json"]);
    let m = mcp(&s.inv, "collision", "user");
    assert!(m.linked && m.read_only, "{}", summary(&s.inv, "cursor"));
}

// ------------------------------------------------------------------------------------ skills

#[test]
fn skills_are_read_from_the_cursor_root_with_the_shared_rules() {
    let st = |c: &str| -> Inventory { case("skill", c).inv };
    let inv = st("valid");
    assert_eq!(names(&inv, ItemKind::Skill), ["ams-valid-skill"]);
    assert_eq!(items(&inv, ItemKind::Skill)[0].state, ParseState::Valid);
    let ItemBody::Skill(sk) = &items(&inv, ItemKind::Skill)[0].body else {
        panic!()
    };
    assert!(
        sk.unknown_fields
            .contains(&"x-ams-unknown-field".to_owned()),
        "{:?}",
        sk.unknown_fields
    );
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
    assert_eq!(
        src_state(&inv, "cursor.skills", "user"),
        Some(ParseState::Empty)
    );
}

#[test]
fn the_same_skill_name_in_the_cursor_root_and_the_shared_root_lists_both() {
    let inv = case("skill", "duplicate-same-name").inv;
    let dup: Vec<_> = inv
        .items
        .iter()
        .filter(|i| i.kind == ItemKind::Skill && i.name == "ams-dup-skill")
        .collect();
    assert_eq!(dup.len(), 2, "{}", summary(&inv, "cursor"));
}

#[test]
fn the_shared_root_and_the_compatibility_roots_are_listed() {
    assert_eq!(
        names(&case("skill", "agents-root").inv, ItemKind::Skill),
        ["ams-agents-root-skill"]
    );
    assert_eq!(
        names(&case("skill", "compat-roots").inv, ItemKind::Skill),
        ["ams-claude-root-skill", "ams-codex-root-skill"]
    );
}

// Gap for a decision: the read service observes a folder source one level deep, but Cursor walks
// the skills root and the rules folder recursively (SPK-13 section 5.2). Until the observation can
// descend into grouping folders this test is ignored; it states the wanted behaviour.
#[test]
#[ignore = "gap: the read service observes folder sources one level deep (needs a core change)"]
fn a_skill_below_a_grouping_folder_is_found() {
    let s = case("skill", "nested-skill-dirs");
    assert_eq!(
        names(&s.inv, ItemKind::Skill),
        ["land-it"],
        "{}",
        summary(&s.inv, "cursor")
    );
    assert_eq!(
        items(&s.inv, ItemKind::Skill)[0].entry,
        "shipping/land-it/SKILL.md"
    );
}

#[test]
fn a_linked_skill_folder_is_listed_and_marked() {
    let files = case_files("cursor", "skill", "valid");
    let s = scan(&files, &[".cursor/skills/ams-valid-skill"]);
    let sk = items(&s.inv, ItemKind::Skill);
    assert_eq!(sk.len(), 1);
    assert!(sk[0].linked && sk[0].read_only);
}

// ------------------------------------------------------------------------------ instructions

fn instr(inv: &Inventory) -> Vec<(String, String)> {
    let mut v: Vec<_> = items(inv, ItemKind::Instruction)
        .iter()
        .map(|i| {
            let ItemBody::Instruction(b) = &i.body else {
                panic!()
            };
            (i.entry.clone(), format!("{:?}", b.activation))
        })
        .collect();
    v.sort();
    v
}

#[test]
fn the_four_rule_types_of_cursor_are_told_apart_and_every_rule_is_read_only() {
    let inv = case("instruction", "mdc-activation-set").inv;
    let got = instr(&inv);
    assert_eq!(got.len(), 4, "{got:?}");
    let find = |e: &str| got.iter().find(|(n, _)| n == e).map(|(_, a)| a.as_str());
    assert_eq!(find("ams-always.mdc"), Some("Always"));
    assert!(
        find("ams-globs.mdc").is_some_and(|a| a.contains("FileMatch") && a.contains("src/**/*.ts")),
        "{got:?}"
    );
    assert_eq!(find("ams-intelligent.mdc"), Some("Semantic"));
    assert_eq!(find("ams-manual.mdc"), Some("Manual"));
    for i in items(&inv, ItemKind::Instruction) {
        assert!(i.read_only, "INV-8");
    }
}

#[test]
fn a_plain_md_file_in_the_rules_folder_is_not_a_rule() {
    let inv = case("instruction", "md-extension-ignored").inv;
    assert!(
        items(&inv, ItemKind::Instruction).is_empty(),
        "{}",
        summary(&inv, "cursor")
    );
}

#[test]
fn rules_without_front_matter_or_with_a_bad_block_or_nested_or_empty_or_bom() {
    let one = |c: &str| {
        let inv = case("instruction", c).inv;
        let i = items(&inv, ItemKind::Instruction);
        assert_eq!(i.len(), 1, "{c}");
        (
            i[0].state,
            format!("{:?}", i[0].notes),
            instr(&inv)[0].clone(),
        )
    };
    let (state, _, (_, act)) = one("no-front-matter");
    assert_eq!(state, ParseState::Valid);
    assert_eq!(act, "NotStated");
    let (state, notes, (_, act)) = one("malformed-front-matter");
    assert_eq!(state, ParseState::Valid);
    assert!(notes.contains("InvalidFrontMatter"), "{notes}");
    assert_eq!(act, "NotStated");
    assert_eq!(one("empty-file").0, ParseState::Empty);
    let (state, notes, (_, act)) = one("bom-prefixed");
    assert_eq!(state, ParseState::Valid);
    assert!(notes.contains("Bom"), "{notes}");
    assert_eq!(act, "Always");
}

// Same gap as the nested skill folder: a rule below a folder of the rules folder is not observed.
#[test]
#[ignore = "gap: the read service observes folder sources one level deep (needs a core change)"]
fn a_rule_below_a_folder_of_the_rules_folder_is_found() {
    let inv = case("instruction", "nested-rules").inv;
    assert_eq!(instr(&inv)[0].0, "frontend/components.mdc");
}

// ----------------------------------------------------------------------------- not readable

#[test]
fn user_rules_in_the_state_database_are_not_readable_and_no_source_names_a_store() {
    // AMS-D119: the editor keeps User Rules in a binary state database that AMS never opens
    let inv = case("instruction", "user-rules-not-files").inv;
    assert!(items(&inv, ItemKind::Instruction).is_empty());
    assert!(
        ams_adapter_cursor::NOT_READABLE
            .iter()
            .any(|t| t.contains("User Rules"))
    );
    let e = ams_adapter_cursor::register();
    for s in &e.descriptor.sources {
        let t = s.template.to_ascii_lowercase();
        assert!(
            !t.contains("vscdb") && !t.contains("globalstorage") && !t.contains("state."),
            "{}",
            s.template
        );
    }
    // no scanned source is a file of the application data folder either
    for s in &inv.sources {
        let p = s.path.to_ascii_lowercase();
        assert!(!p.contains("appdata") && !p.contains("vscdb"), "{p}");
    }
}
