//! Fixture-driven read tests of the Claude Code adapter (TST-1 to TST-21, TST-37 to TST-40,
//! AMS-D115 to AMS-D119): every case of `fixtures/clients/claude-code` (read only) is read through
//! the real read service over fake file systems, with the real adapter. The layers of one file
//! (user, local), the project file of a custom folder and the managed file are separate sources;
//! the local and managed layers are read-only rows; state kept outside files is not read.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;

use ams_adapter_api::capability::{Lookup, Support};
use ams_adapter_api::model::{
    ArtifactKind, ParseState, ScopeKind, SourceId, SourceShape, SurfaceId,
};
use ams_adapter_api::tokens::EnvSnapshot;
use ams_core::inventory::{Inventory, Item, ItemBody, ItemKind};
use ams_core::link::LinkFs;
use ams_core::ports::{FakeFs, FsPort};
use ams_core::process::CancelToken;
use ams_core::scan::{FsRoot, Limits, ReadService};
use ams_registry::Registry;
use ams_registry::custom::CustomPaths;
use common::fixtures::{HOME, case_files, summary};

const CONFIG_DIR: &str = r"C:\claude-config";
const PROGRAM_FILES: &str = r"C:\Program Files";
const MANAGED_DIR: &str = r"C:\Program Files\ClaudeCode";
const PROJECT_DIR: &str = r"C:\custom\project-layer";

fn registry() -> Registry {
    Registry::new(&[ams_adapter_claude_code::register])
        .map_err(|f| format!("{f:?}"))
        .unwrap()
}

/// The result of one scan of a fixture case.
struct Scan {
    inv: Inventory,
    before: String,
    after: String,
}

/// Lays the case files out like a profile: `home` is the user profile, `claude-config-dir` the
/// folder `CLAUDE_CONFIG_DIR` names (the variable is set only when the case has such files),
/// `managed-layer` the managed-policy folder and `project-layer` a custom folder.
fn scan(files: &[(String, Vec<u8>)], links: &[&str]) -> Scan {
    let reg = registry();
    let (home, cfg, managed, project) =
        (FakeFs::new(), FakeFs::new(), FakeFs::new(), FakeFs::new());
    let (mut has_cfg, mut has_project) = (false, false);
    for (rel, bytes) in files {
        let (top, rest) = rel.split_once('/').unwrap_or((rel, ""));
        match top {
            "home" => home.write_new(rest, bytes).unwrap(),
            "claude-config-dir" => {
                has_cfg = true;
                cfg.write_new(rest, bytes).unwrap();
            }
            "managed-layer" => managed.write_new(rest, bytes).unwrap(),
            "project-layer" => {
                has_project = true;
                project.write_new(rest, bytes).unwrap();
            }
            other => panic!("unknown fixture folder {other}"),
        }
    }
    let digest = |fs: &[&FakeFs]| fs.iter().map(|f| f.digest().unwrap()).collect::<String>();
    let before = digest(&[&home, &cfg, &managed, &project]);
    let roots = vec![
        FsRoot {
            base: HOME.into(),
            fs: LinkFs::new(home, links),
        },
        FsRoot {
            base: CONFIG_DIR.into(),
            fs: LinkFs::new(cfg, &[]),
        },
        FsRoot {
            base: MANAGED_DIR.into(),
            fs: LinkFs::new(managed, &[]),
        },
        FsRoot {
            base: PROJECT_DIR.into(),
            fs: LinkFs::new(project, &[]),
        },
    ];
    let mut vars = vec![("ProgramFiles", PROGRAM_FILES)];
    if has_cfg {
        vars.push(("CLAUDE_CONFIG_DIR", CONFIG_DIR));
    }
    let env = EnvSnapshot::new(Some(HOME), Some(common::fixtures::APPDATA), &vars);
    let mut custom = CustomPaths::new();
    if has_project {
        custom
            .add(&reg, "claude-code", PROJECT_DIR, "project-layer")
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
    let files = case_files("claude-code", artefact, id);
    assert!(
        !files.is_empty(),
        "claude-code/{artefact}/{id} has no files"
    );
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

fn mcp<'a>(inv: &'a Inventory, name: &str, entry_prefix: &str) -> &'a Item {
    inv.items
        .iter()
        .find(|i| i.kind == ItemKind::Mcp && i.name == name && i.entry.starts_with(entry_prefix))
        .unwrap_or_else(|| {
            panic!(
                "no server {name} under `{entry_prefix}`\n{}",
                summary(inv, "claude-code")
            )
        })
}

// ------------------------------------------------------------------------------------- MCP

#[test]
fn the_user_scope_and_the_local_scope_of_one_file_are_separate_read_layers() {
    let s = case("mcp", "valid-layers");
    let inv = &s.inv;
    assert_eq!(
        src_state(inv, "claude.mcp", "user"),
        Some(ParseState::Valid)
    );
    // user scope: three servers of the top-level object, with their credential names and no values
    for n in ["collision", "primary-alias", "local-tool"] {
        let m = mcp(inv, n, "");
        assert_eq!(m.entry, "", "{n}");
        assert!(!m.read_only || m.linked);
    }
    // local scope: one server under the project key, named by the project path
    let l = mcp(inv, "secondary-alias", "projects/");
    assert_eq!(l.entry, "projects/C:/Users/test/project");
    // the project layer of a custom folder holds the colliding name
    assert_eq!(
        src_state(inv, "claude.mcp.project", "project-layer"),
        Some(ParseState::Valid)
    );
    let collision: Vec<_> = inv
        .items
        .iter()
        .filter(|i| i.kind == ItemKind::Mcp && i.name == "collision")
        .collect();
    assert_eq!(collision.len(), 2, "{}", summary(inv, "claude-code"));
    // credential names only
    let tool = mcp(inv, "local-tool", "");
    let ItemBody::Mcp(v) = &tool.body else {
        panic!("not an MCP item")
    };
    assert!(
        v.credential_refs
            .iter()
            .any(|c| c.name == "AMS_FAKE_LOCAL_TOKEN")
    );
    let text = summary(inv, "claude-code");
    for secret in ["numStartups", "dark", "allowedTools"] {
        assert!(!text.contains(secret), "unrelated state leaked: {secret}");
    }
}

#[test]
fn the_local_scope_has_a_read_only_row_and_the_managed_layer_too() {
    let reg = registry();
    let vs = SurfaceId("claude-code-vscode".into());
    for (scope, source) in [
        (ScopeKind::RuntimeState, "claude.mcp.local"),
        (ScopeKind::Managed, "claude.mcp.managed"),
    ] {
        let Lookup::Known(r) = reg.lookup(&vs, ArtifactKind::McpServer, scope) else {
            panic!("no row for {scope:?}")
        };
        assert_eq!(r.source, SourceId(source.into()));
        assert_eq!(r.read, Support::ReadOnly);
        assert!(r.write.is_none(), "{source} must never be written");
    }
}

#[test]
fn a_server_defined_only_under_a_project_key_is_a_per_project_source() {
    let s = case("mcp", "local-scope-only");
    let inv = &s.inv;
    // the user scope is empty; the one server comes from a project key of the same file
    assert_eq!(names(inv, ItemKind::Mcp), ["project-only"]);
    assert_eq!(
        mcp(inv, "project-only", "projects/").entry,
        "projects/C:/Users/test/project"
    );
}

#[test]
fn the_managed_file_is_an_organization_layer_next_to_the_user_definition() {
    let s = case("mcp", "managed-layer");
    let inv = &s.inv;
    assert_eq!(
        src_state(inv, "claude.mcp.managed", "user"),
        Some(ParseState::Valid)
    );
    let both: Vec<_> = inv.items.iter().filter(|i| i.name == "collision").collect();
    assert_eq!(both.len(), 2, "{}", summary(inv, "claude-code"));
    // the managed source is declared with the managed scope
    let m = inv
        .sources
        .iter()
        .find(|x| x.consumers.iter().any(|c| c.decl.0 == "claude.mcp.managed"))
        .unwrap();
    assert_eq!(m.scope, ScopeKind::Managed);
}

#[test]
fn per_project_toggle_lists_are_state_and_never_servers() {
    let s = case("mcp", "disabled-toggle");
    assert_eq!(names(&s.inv, ItemKind::Mcp), ["local-tool"]);
    let t = mcp(&s.inv, "local-tool", "");
    assert_eq!(t.entry, "");
    let ItemBody::Mcp(v) = &t.body else { panic!() };
    // the entry has no enabled flag: the choice is client state by server name (AMS-D119)
    assert_eq!(v.enabled, None);
}

#[test]
fn unknown_fields_credentials_and_expansion_forms_are_listed_by_name() {
    let s = case("mcp", "unknown-field");
    let ItemBody::Mcp(v) = &mcp(&s.inv, "with-extras", "").body else {
        panic!()
    };
    assert_eq!(v.unknown_fields, ["x_ams_unknown_field"]);

    let s = case("mcp", "type-alias-and-expansion");
    assert_eq!(
        names(&s.inv, ItemKind::Mcp),
        ["alias-type", "events", "local-expanded"]
    );
    let text = summary(&s.inv, "claude-code");
    assert!(
        text.contains("AMS_FAKE_API_KEY") && text.contains("AMS_FAKE_LOCAL_TOKEN"),
        "{text}"
    );
    // the expansion forms are shown as written, never expanded
    assert!(text.contains("${AMS_FAKE_API_BASE:-"), "{text}");
    for n in ["alias-type", "events", "local-expanded"] {
        assert_eq!(mcp(&s.inv, n, "").state, ParseState::Valid);
    }
}

#[test]
fn credential_binding_differences_between_aliases_are_visible_and_not_structural() {
    let s = case("mcp", "binding-diff");
    let text = summary(&s.inv, "claude-code");
    assert!(text.contains("AMS_FAKE_TOKEN_A") && text.contains("AMS_FAKE_TOKEN_B"));
    assert!(text.contains("relation"), "{text}");
}

#[test]
fn empty_malformed_comment_duplicate_and_bom_files_report_the_expected_states() {
    let st = |c: &str| src_state(&case("mcp", c).inv, "claude.mcp", "user");
    assert_eq!(st("empty"), Some(ParseState::Empty));
    assert_eq!(st("malformed"), Some(ParseState::Malformed));
    // comments are not documented for this file (AMS-Q21): the strict reader rejects them
    assert_eq!(st("comments-in-json"), Some(ParseState::Malformed));
    // a file with only a byte-order mark and an empty object declares nothing
    assert_eq!(st("bom-prefixed"), Some(ParseState::Empty));
    // a repeated key is reported and blocks every write (see claude_code_rows); the file still reads
    let s = case("mcp", "duplicate-key");
    assert_eq!(
        src_state(&s.inv, "claude.mcp", "user"),
        Some(ParseState::Valid)
    );
    assert!(summary(&s.inv, "claude-code").contains("DuplicateKey"));
}

#[test]
fn claude_config_dir_replaces_the_home_folder_and_both_files_are_listed() {
    let s = case("mcp", "config-dir-override");
    let inv = &s.inv;
    // both candidate files are read and both carry the ambiguity; nothing picks one (TST-39)
    assert_eq!(
        src_state(inv, "claude.mcp", "user"),
        Some(ParseState::Ambiguous)
    );
    assert_eq!(
        src_state(inv, "claude.mcp.config-dir", "user"),
        Some(ParseState::Ambiguous)
    );
    let amb: Vec<_> = inv
        .sources
        .iter()
        .filter(|x| !x.ambiguous_with.is_empty())
        .collect();
    assert_eq!(amb.len(), 2);
}

#[test]
fn a_linked_user_file_is_read_only_and_not_followed() {
    let files = case_files("claude-code", "mcp", "valid-layers");
    let s = scan(&files, &[".claude.json"]);
    let m = mcp(&s.inv, "collision", "");
    assert!(
        m.linked && m.read_only,
        "{}",
        summary(&s.inv, "claude-code")
    );
}

// ------------------------------------------------------------------------------------ skills

#[test]
fn skills_are_read_from_the_claude_root_with_the_shared_rules() {
    let st = |c: &str| -> Inventory { case("skill", c).inv };
    let inv = st("valid");
    assert_eq!(names(&inv, ItemKind::Skill), ["ams-valid-skill"]);
    assert_eq!(items(&inv, ItemKind::Skill)[0].state, ParseState::Valid);

    let inv = st("client-fields");
    let ItemBody::Skill(sk) = &items(&inv, ItemKind::Skill)[0].body else {
        panic!()
    };
    for f in ["when_to_use", "argument-hint", "context", "paths"] {
        assert!(sk.unknown_fields.contains(&f.to_owned()), "{f}");
    }
    assert_eq!(
        items(&st("malformed"), ItemKind::Skill)[0].state,
        ParseState::Malformed
    );
    assert_eq!(
        items(&st("yaml-invalid-colon"), ItemKind::Skill)[0].state,
        ParseState::Malformed
    );
    assert_eq!(
        items(&st("no-front-matter"), ItemKind::Skill)[0].state,
        ParseState::Malformed
    );
    assert_eq!(
        items(&st("name-dir-mismatch"), ItemKind::Skill)[0].state,
        ParseState::Valid
    );
    assert_eq!(
        items(&st("bom-prefixed"), ItemKind::Skill)[0].state,
        ParseState::Valid
    );
    // an existing root with no skill folder is a valid empty state (TST-38)
    let inv = st("empty-root");
    assert!(items(&inv, ItemKind::Skill).is_empty());
    assert_eq!(
        src_state(&inv, "claude.skills", "user"),
        Some(ParseState::Empty)
    );
}

#[test]
fn the_same_skill_name_in_the_user_root_and_a_project_root_lists_both() {
    let inv = case("skill", "duplicate-same-name").inv;
    let dup: Vec<_> = inv
        .items
        .iter()
        .filter(|i| i.kind == ItemKind::Skill && i.name == "ams-dup-skill")
        .collect();
    assert_eq!(dup.len(), 2, "{}", summary(&inv, "claude-code"));
}

#[test]
fn a_command_file_is_the_single_file_form_of_a_skill() {
    let inv = case("skill", "commands-equivalent").inv;
    assert_eq!(names(&inv, ItemKind::Skill), ["deploy"]);
    assert_eq!(items(&inv, ItemKind::Skill)[0].entry, "deploy.md");
    assert_eq!(items(&inv, ItemKind::Skill)[0].state, ParseState::Valid);
}

#[test]
fn the_config_dir_replaces_the_skill_root_and_the_home_root_is_still_listed() {
    let inv = case("skill", "config-dir-override").inv;
    // both roots are listed (TST-39); the client reads only the first while the variable is set
    assert_eq!(
        names(&inv, ItemKind::Skill),
        ["ams-env-skill", "ams-home-skill"]
    );
    assert_eq!(
        src_state(&inv, "claude.skills", "user"),
        Some(ParseState::Valid)
    );
    let roots: Vec<&str> = inv
        .sources
        .iter()
        .filter(|s| s.shape == SourceShape::SkillRoot)
        .map(|s| s.path.as_str())
        .collect();
    assert!(roots.iter().any(|p| p.starts_with(CONFIG_DIR)), "{roots:?}");
    assert!(roots.iter().any(|p| p.starts_with(HOME)), "{roots:?}");
}

#[test]
fn a_linked_skill_folder_is_listed_and_marked() {
    let files = case_files("claude-code", "skill", "valid");
    let s = scan(&files, &[".claude/skills/ams-valid-skill"]);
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
fn claude_md_is_always_loaded_and_every_instruction_is_read_only() {
    let inv = case("instruction", "claude-md-only").inv;
    assert_eq!(instr(&inv), [("".to_owned(), "Always".to_owned())]);
    for i in items(&inv, ItemKind::Instruction) {
        assert!(i.read_only, "INV-8");
    }
    for c in ["empty-file", "whitespace-only"] {
        let inv = case("instruction", c).inv;
        assert_eq!(
            items(&inv, ItemKind::Instruction)[0].state,
            ParseState::Empty,
            "{c}"
        );
    }
    assert_eq!(
        items(
            &case("instruction", "bom-prefixed").inv,
            ItemKind::Instruction
        )[0]
        .state,
        ParseState::Valid
    );
}

#[test]
fn rules_without_paths_are_always_on_and_rules_with_paths_match_files() {
    let inv = case("instruction", "rules-activation-set").inv;
    let got = instr(&inv);
    assert_eq!(got.len(), 2, "{got:?}");
    assert!(
        got.iter()
            .any(|(e, a)| e == "ams-always.md" && a == "Always"),
        "{got:?}"
    );
    assert!(
        got.iter().any(|(e, a)| e == "ams-paths.md"
            && a.contains("FileMatch")
            && a.contains("src/**/*.ts")),
        "{got:?}"
    );
}

#[test]
fn a_rule_with_a_bad_paths_value_or_bad_front_matter_is_valid_with_a_warning() {
    for c in ["rules-paths-wrong-type", "rules-malformed-front-matter"] {
        let inv = case("instruction", c).inv;
        let i = items(&inv, ItemKind::Instruction);
        assert_eq!(i.len(), 1, "{c}");
        assert_eq!(i[0].state, ParseState::Valid, "{c}");
        assert!(
            format!("{:?}", i[0].notes).contains("InvalidFrontMatter"),
            "{c}: {:?}",
            i[0].notes
        );
    }
}

#[test]
fn the_config_dir_replaces_the_instruction_file_too() {
    let inv = case("instruction", "config-dir-override").inv;
    assert_eq!(items(&inv, ItemKind::Instruction).len(), 1);
    let src = inv
        .sources
        .iter()
        .find(|s| {
            s.consumers
                .iter()
                .any(|c| c.decl.0 == "claude.instructions")
        })
        .unwrap();
    assert!(src.path.starts_with(CONFIG_DIR), "{}", src.path);
}

// ----------------------------------------------------------------------------- not readable

#[test]
fn no_source_declares_a_client_state_store() {
    // AMS-D119: toggles and other state kept outside files are not read; no source names one
    let e = ams_adapter_claude_code::register();
    for s in &e.descriptor.sources {
        let t = s.template.to_ascii_lowercase();
        assert!(
            !t.contains("vscdb") && !t.contains("globalstorage") && !t.contains("credentials"),
            "{}",
            s.template
        );
    }
}
