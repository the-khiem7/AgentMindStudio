//! Read service tests: the scan scenarios of the pack that are not one fixture case (TST-9, 11,
//! 12, 28, 37, 38, 39, 40, 48), the redaction boundary (INV-17, INV-18) and the bounds (AMS-D37).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;

use std::sync::atomic::{AtomicU32, Ordering};

use ams_adapter_api::capability::Support;
use ams_adapter_api::model::{ArtifactKind, ParseState};
use ams_core::inventory::{
    DiagCode, Inventory, Item, ItemBody, ItemKind, LayerKind, RelationKind, Visibility,
};
use ams_core::link::{LinkFs, LinkPort, NodeKind};
use ams_core::ports::{FakeFs, FsPort, LockGuard, PortResult};
use ams_core::process::CancelToken;
use ams_core::scan::{FsRoot, Limits, ReadService};
use common::fixtures::*;

fn f(rel: &str, text: &str) -> (String, Vec<u8>) {
    (rel.to_owned(), text.as_bytes().to_vec())
}

fn count(inv: &Inventory, kind: ItemKind) -> usize {
    inv.items_of(kind).count()
}

#[test]
fn a_malformed_source_gives_a_diagnostic_and_the_scan_continues() {
    // TST-9, TST-37: mixed valid and malformed sources of three clients
    let files = vec![
        f(
            "codex-home/config.toml",
            "[mcp_servers.broken\nurl = \"x\"\n",
        ),
        f(
            "kiro-home/settings/mcp.json",
            r#"{"mcpServers":{"ok":{"url":"https://one.example.invalid/mcp"}}}"#,
        ),
        f("home/.config/kilo/kilo.jsonc", "{ \"mcp\": { "),
        f(
            "home/.agents/skills/ams-fine/SKILL.md",
            "---\nname: ams-fine\ndescription: d\n---\nbody\n",
        ),
        f(
            "home/.agents/skills/Bad Name/SKILL.md",
            "---\nname: Bad Name\n---\n",
        ),
    ];
    let s = scan_files(&files, &[], None);
    let inv = &s.inv;
    assert_eq!(
        source_state(inv, "codex.config", "user"),
        Some(ParseState::Malformed)
    );
    assert_eq!(
        source_state(inv, "kilo.config", "user"),
        Some(ParseState::Malformed)
    );
    assert!(
        inv.find(ItemKind::Mcp, "ok").is_some(),
        "the valid source was still read"
    );
    assert!(inv.find(ItemKind::Skill, "ams-fine").is_some());
    let bad = inv
        .items_of(ItemKind::Skill)
        .find(|i| i.state == ParseState::Malformed);
    assert!(bad.is_some(), "the malformed skill is listed, not dropped");
    let malformed: Vec<_> = inv
        .diagnostics
        .iter()
        .filter(|d| d.code.as_str() == "AMS-ADP-005")
        .collect();
    assert!(
        malformed.len() >= 3,
        "one diagnostic per malformed source: {malformed:?}"
    );
    assert!(
        malformed.iter().any(|d| d.position.is_some()),
        "a parser position is kept"
    );
    assert_eq!(s.fs_digest_before, s.fs_digest_after);
}

#[test]
fn an_absent_client_is_a_valid_empty_state() {
    // TST-38: nothing on disk. No item, no error, every file source is simply not found.
    let s = scan_files(&[], &[], None);
    assert!(s.inv.items.is_empty());
    assert!(s.inv.diagnostics.is_empty(), "{:?}", s.inv.diagnostics);
    assert!(
        s.inv
            .sources
            .iter()
            .all(|x| x.state == ParseState::NotFound)
    );
}

#[test]
fn shared_sources_attach_every_consumer() {
    // TST-11 and INV-36: Codex three surfaces, Kiro two, Kilo three; the shared skill root lists
    // every harness that reads it.
    let files = vec![
        f(
            "codex-home/config.toml",
            "[mcp_servers.a]\nurl = \"https://one.example.invalid/mcp\"\n",
        ),
        f(
            "kiro-home/settings/mcp.json",
            r#"{"mcpServers":{"a":{"url":"https://one.example.invalid/mcp"}}}"#,
        ),
        f(
            "home/.config/kilo/kilo.jsonc",
            r#"{"mcp":{"a":{"type":"remote","url":"https://one.example.invalid/mcp"}}}"#,
        ),
        f(
            "home/.agents/skills/ams-shared/SKILL.md",
            "---\nname: ams-shared\ndescription: d\n---\n",
        ),
    ];
    let inv = scan_files(&files, &[], None).inv;
    let surfaces = |adapter: &str| -> usize {
        inv.items_of(ItemKind::Mcp)
            .find(|i| i.adapters.iter().any(|a| a.0 == adapter))
            .map_or(0, |i| i.surfaces.len())
    };
    assert_eq!(surfaces("codex"), 3);
    assert_eq!(surfaces("kiro"), 2);
    assert_eq!(surfaces("kilo"), 3);
    let skill = inv.find(ItemKind::Skill, "ams-shared").unwrap();
    assert_eq!(
        skill.adapters.len(),
        5,
        "all five harnesses read the shared root: {:?}",
        skill.adapters
    );
    let readers: std::collections::BTreeSet<&str> =
        skill.surfaces.iter().map(|s| s.0.as_str()).collect();
    for s in [
        "codex-cli",
        "copilot-cli",
        "copilot-vscode",
        "kilo-cli",
        "kiro-cli",
    ] {
        assert!(readers.contains(s), "{s} reads the shared root");
    }
    assert!(
        !readers.contains("kiro-ide"),
        "the IDE does not read the shared root"
    );
    let shared = inv
        .sources
        .iter()
        .filter(|s| s.path.ends_with(r".agents\skills"))
        .count();
    assert_eq!(shared, 1, "one source for one resolved path");
}

#[test]
fn layers_shadow_and_relations_are_computed_for_every_client() {
    // TST-2, 3, 4, 12 for each of the five clients, with the closer layer as a custom root
    for (client, adapter) in [
        ("codex", "codex"),
        ("kiro", "kiro"),
        ("kilo", "kilo"),
        ("copilot-cli", "copilot-cli"),
        ("copilot-vscode", "copilot-vscode"),
    ] {
        let files = case_files(client, "mcp", "valid-layers");
        let dir = ["project-layer", "layer-workspace"]
            .into_iter()
            .find(|d| files.iter().any(|(p, _)| p.starts_with(&format!("{d}/"))))
            .unwrap();
        let inv = scan_files(&files, &[], Some((adapter, dir))).inv;
        let mcp: Vec<&Item> = inv.items_of(ItemKind::Mcp).collect();
        assert_eq!(mcp.len(), 5, "{client}");
        let collisions: Vec<&Item> = mcp
            .iter()
            .copied()
            .filter(|i| i.name == "collision")
            .collect();
        assert_eq!(collisions.len(), 2, "{client}");
        let (user, closer) = if collisions[0].layer.kind == LayerKind::User {
            (collisions[0], collisions[1])
        } else {
            (collisions[1], collisions[0])
        };
        assert!(
            user.visibility
                .iter()
                .all(|v| v.visibility == Visibility::Shadowed { by: closer.id }),
            "{client}: the user definition stays visible and is shadowed"
        );
        assert!(
            closer
                .visibility
                .iter()
                .all(|v| v.visibility == Visibility::Effective),
            "{client}"
        );
        assert_eq!(
            inv.relations_of(RelationKind::NameCollision).count(),
            1,
            "{client}"
        );
        assert_eq!(
            inv.relations_of(RelationKind::LinkedAliasCandidate).count(),
            1,
            "{client}"
        );
        assert_eq!(
            inv.relations_of(RelationKind::CredentialBindingsDiffer)
                .count(),
            0,
            "{client}: the alias pair uses the same credential reference"
        );
        // TST-8: the local tool keeps its command, two arguments and the credential by name
        let local = mcp.iter().find(|i| i.name == "local-tool").unwrap();
        let ItemBody::Mcp(m) = &local.body else {
            panic!()
        };
        assert_eq!(m.command.as_ref().unwrap().as_str(), "ams-fake-tool");
        assert_eq!(
            m.args.iter().map(|a| a.as_str()).collect::<Vec<_>>(),
            ["--mode", "read"]
        );
        assert!(
            m.credential_refs
                .iter()
                .any(|c| c.name.contains("AMS_FAKE_LOCAL_TOKEN")
                    || c.name.contains("ams-fake-local-token")),
            "{client}"
        );
    }
}

#[test]
fn linked_sources_are_shown_read_only_and_never_followed_by_the_plain_read() {
    // TST-40, AMS-D38: a linked AGENTS.md and a linked skill folder
    let files = vec![
        f("codex-home/AGENTS.md", "# Global guidance\n"),
        f(
            "home/.agents/skills/ams-link-skill/SKILL.md",
            "---\nname: ams-link-skill\ndescription: d\n---\n",
        ),
        f(
            "home/.agents/skills/ams-real-skill/SKILL.md",
            "---\nname: ams-real-skill\ndescription: d\n---\n",
        ),
    ];
    let s = scan_files(
        &files,
        &[".codex/AGENTS.md", ".agents/skills/ams-link-skill"],
        None,
    );
    let a = s.inv.find(ItemKind::Instruction, "AGENTS.md").unwrap();
    assert!(a.linked && a.read_only);
    let l = s.inv.find(ItemKind::Skill, "ams-link-skill").unwrap();
    assert!(l.linked && l.read_only);
    let r = s.inv.find(ItemKind::Skill, "ams-real-skill").unwrap();
    assert!(!r.linked);
    let src = s
        .inv
        .sources
        .iter()
        .find(|x| x.path.ends_with("AGENTS.md"))
        .unwrap();
    assert!(src.linked);
    // the plain port refuses the link; only the dedicated read reaches it
    let fs = FakeFs::new();
    fs.write_new("a/SKILL.md", b"x").unwrap();
    let lf = LinkFs::new(fs, &["a"]);
    assert_eq!(lf.node_kind("a").unwrap(), NodeKind::Link);
    assert!(lf.read("a/SKILL.md", 8).is_err());
    assert_eq!(lf.read_linked("a/SKILL.md", 8).unwrap(), b"x");
}

/// Counts every call; a write or lock is a failure of read-only mode (TST-48).
struct Spy {
    inner: LinkFs<FakeFs>,
    reads: AtomicU32,
    mutations: AtomicU32,
}

impl FsPort for Spy {
    fn read(&self, rel: &str, max: usize) -> PortResult<Vec<u8>> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        self.inner.read(rel, max)
    }
    fn write_new(&self, rel: &str, bytes: &[u8]) -> PortResult<()> {
        self.mutations.fetch_add(1, Ordering::SeqCst);
        self.inner.write_new(rel, bytes)
    }
    fn replace(&self, rel: &str, bytes: &[u8]) -> PortResult<()> {
        self.mutations.fetch_add(1, Ordering::SeqCst);
        self.inner.replace(rel, bytes)
    }
    fn list(&self, rel: &str) -> PortResult<Vec<String>> {
        self.inner.list(rel)
    }
    fn lock_exclusive(&self, rel: &str) -> PortResult<Box<dyn LockGuard>> {
        self.mutations.fetch_add(1, Ordering::SeqCst);
        self.inner.lock_exclusive(rel)
    }
    fn digest(&self) -> PortResult<String> {
        self.inner.digest()
    }
}

impl LinkPort for Spy {
    fn node_kind(&self, rel: &str) -> PortResult<NodeKind> {
        self.inner.node_kind(rel)
    }
    fn read_linked(&self, rel: &str, max: usize) -> PortResult<Vec<u8>> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        self.inner.read_linked(rel, max)
    }
    fn list_linked(&self, rel: &str) -> PortResult<Vec<String>> {
        self.inner.list_linked(rel)
    }
}

#[test]
fn read_only_scan_makes_no_mutating_call() {
    // TST-48: the scan only reads, lists and classifies
    let fs = FakeFs::new();
    for (rel, bytes) in case_files("codex", "mcp", "valid-layers") {
        if let (false, p) = place(&rel) {
            fs.write_new(&p, &bytes).unwrap();
        }
    }
    let spy = Spy {
        inner: LinkFs::new(fs, &[]),
        reads: AtomicU32::new(0),
        mutations: AtomicU32::new(0),
    };
    let reg = registry();
    let svc = ReadService::new(
        &reg,
        vec![FsRoot {
            base: HOME.into(),
            fs: spy,
        }],
        Limits::default(),
    );
    let inv = svc.scan(&env(), &[], &CancelToken::default());
    assert!(inv.items_of(ItemKind::Mcp).count() >= 3);
    let spy = &svc.roots()[0].fs;
    assert!(spy.reads.load(Ordering::SeqCst) > 0);
    assert_eq!(spy.mutations.load(Ordering::SeqCst), 0);
}

#[test]
fn both_kilo_config_files_are_an_ambiguity_with_both_paths() {
    // TST-39, AMS-D29
    let inv = scan_case("kilo", "mcp", "both-extensions", None).inv;
    let cfg: Vec<_> = inv
        .sources
        .iter()
        .filter(|s| s.state == ParseState::Ambiguous)
        .collect();
    assert_eq!(cfg.len(), 2);
    for s in &cfg {
        assert_eq!(s.ambiguous_with.len(), 1);
        assert_ne!(s.ambiguous_with[0], s.path);
    }
    assert!(
        inv.diagnostics
            .iter()
            .any(|d| d.code.as_str() == "AMS-ADP-016"),
        "the ambiguity has its own code"
    );
    assert!(
        inv.items_of(ItemKind::Mcp)
            .all(|i| i.state == ParseState::Ambiguous)
    );
}

#[test]
fn instruction_rows_are_read_only_and_never_declare_a_write() {
    // TST-28, INV-8
    let reg = registry();
    let mut instruction_rows = 0;
    for e in reg.entries() {
        for r in &e.descriptor.rows {
            if r.artifact == ArtifactKind::Instruction {
                instruction_rows += 1;
                assert_eq!(r.read, Support::ReadOnly, "{}", e.descriptor.id.0);
                assert!(r.write.is_none());
            }
        }
    }
    // one row per surface: codex 3, kiro 2, kilo 3, copilot-cli 1, copilot-vscode 1
    assert_eq!(instruction_rows, 10);
}

#[test]
fn secret_values_never_enter_the_inventory() {
    // INV-17, INV-18: userinfo, query tokens, argument values and literal env values
    let secret_url = r#"{"mcpServers":{
        "r":{"url":"https://user:SENTINEL_PW@one.example.invalid/mcp?token=SENTINEL_QUERY&keep=1",
             "headers":{"Authorization":"Bearer SENTINEL_HEADER"}},
        "l":{"command":"ams-fake-tool","args":["--token","SENTINEL_ARG","--api-key=SENTINEL_ARG2","--mode","read"],
             "env":{"AMS_FAKE_KEY":"SENTINEL_ENV"}}}}"#;
    let clean = r#"{"mcpServers":{"r2":{"url":"https://one.example.invalid/mcp?keep=1"}}}"#;
    let inv = scan_files(&[f("kiro-home/settings/mcp.json", secret_url)], &[], None).inv;
    let all = format!("{inv:?}");
    for s in [
        "SENTINEL_PW",
        "SENTINEL_QUERY",
        "SENTINEL_HEADER",
        "SENTINEL_ARG",
        "SENTINEL_ARG2",
        "SENTINEL_ENV",
    ] {
        assert!(!all.contains(s), "{s} leaked into the inventory");
    }
    let r = inv.find(ItemKind::Mcp, "r").unwrap();
    let ItemBody::Mcp(m) = &r.body else { panic!() };
    assert!(m.credential_in_url, "the fact is kept, the value is not");
    assert!(m.credential_refs.iter().any(|c| c.name == "Authorization"));
    // the fingerprint ignores credentials: the same server without them hashes the same
    let other = scan_files(&[f("kiro-home/settings/mcp.json", clean)], &[], None).inv;
    let ItemBody::Mcp(m2) = &other.find(ItemKind::Mcp, "r2").unwrap().body else {
        panic!()
    };
    assert_eq!(m.fingerprint, m2.fingerprint);
}

#[test]
fn a_reference_outside_the_declared_roots_is_rejected_not_read() {
    // INV-23: `..` and drive paths in an instruction reference never reach the file system
    let up = format!("{0}/{0}/secret.md", "..");
    let files = vec![
        f(
            "home/.config/kilo/kilo.jsonc",
            &format!(r#"{{"instructions":["{up}","C:/x/secret.md","rules/ok.md"]}}"#),
        ),
        f("home/secret.md", "TOP SECRET"),
        f("home/.config/kilo/rules/ok.md", "# ok\n"),
    ];
    let inv = scan_files(&files, &[], None).inv;
    let titles: Vec<&str> = inv
        .items_of(ItemKind::Instruction)
        .map(|i| i.name.as_str())
        .collect();
    assert_eq!(titles, ["ok.md"]);
    let rejected = inv
        .diagnostics
        .iter()
        .filter(|d| d.code == DiagCode::FollowupRejected)
        .count();
    assert_eq!(rejected, 2);
    assert!(!format!("{inv:?}").contains("TOP SECRET"));
}

#[test]
fn limits_and_cancellation_are_honoured() {
    // AMS-D37: an oversized file is a diagnostic and the scan goes on
    let reg = registry();
    let a = FakeFs::new();
    a.write_new(".kiro/settings/mcp.json", &vec![b' '; 4096])
        .unwrap();
    a.write_new(
        ".codex/config.toml",
        b"[mcp_servers.a]\nurl = \"https://one.example.invalid/mcp\"\n",
    )
    .unwrap();
    let svc = ReadService::new(
        &reg,
        vec![FsRoot {
            base: HOME.into(),
            fs: LinkFs::new(a, &[]),
        }],
        Limits {
            max_file_bytes: 1024,
            ..Limits::default()
        },
    );
    let inv = svc.scan(&env(), &[], &CancelToken::default());
    assert!(
        inv.diagnostics
            .iter()
            .any(|d| d.code == DiagCode::SourceTooLarge)
    );
    assert_eq!(
        count(&inv, ItemKind::Mcp),
        1,
        "the small file was still read"
    );
    // a scan that is cancelled before it starts reports it and returns
    let token = CancelToken::default();
    token.cancel();
    let inv = svc.scan(&env(), &[], &token);
    assert!(
        inv.diagnostics
            .iter()
            .any(|d| d.code == DiagCode::Cancelled)
    );
    assert!(inv.items.is_empty());
}

#[test]
fn an_unresolvable_token_is_a_diagnostic_for_that_source_only() {
    // no `%APPDATA%` known: the VS Code sources cannot resolve, the others still scan
    let reg = registry();
    let a = FakeFs::new();
    a.write_new(
        ".kiro/settings/mcp.json",
        br#"{"mcpServers":{"k":{"url":"https://one.example.invalid/mcp"}}}"#,
    )
    .unwrap();
    let svc = ReadService::new(
        &reg,
        vec![FsRoot {
            base: HOME.into(),
            fs: LinkFs::new(a, &[]),
        }],
        Limits::default(),
    );
    let env = ams_adapter_api::tokens::EnvSnapshot::new(Some(HOME), None, &[]);
    let inv = svc.scan(&env, &[], &CancelToken::default());
    assert!(inv.find(ItemKind::Mcp, "k").is_some());
    assert!(inv.diagnostics.iter().any(|d| {
        d.code == DiagCode::PathUnresolved
            && d.adapter.as_ref().is_some_and(|a| a.0 == "copilot-vscode")
    }));
}

#[test]
fn same_name_in_two_profile_candidates_has_no_winner() {
    // AMS-Q19: the active profile is unknown, so two candidates of one name are both contested
    let files = vec![
        f(
            "appdata/Code/User/mcp.json",
            r#"{"servers":{"dup":{"type":"http","url":"https://one.example.invalid/mcp"}}}"#,
        ),
        f(
            "appdata/Code/User/profiles/-1a2b/mcp.json",
            r#"{"servers":{"dup":{"type":"http","url":"https://two.example.invalid/mcp"}}}"#,
        ),
        f(
            "appdata/Code/User/globalStorage/storage.json",
            r#"{"userDataProfiles":[{"location":"-1a2b","name":"P"}]}"#,
        ),
    ];
    let inv = scan_files(&files, &[], None).inv;
    let dups: Vec<&Item> = inv
        .items_of(ItemKind::Mcp)
        .filter(|i| i.name == "dup")
        .collect();
    assert_eq!(
        dups.len(),
        2,
        "the profile file is read once although two follow-ups name it"
    );
    assert!(dups.iter().all(|i| {
        i.visibility
            .iter()
            .all(|v| v.visibility == Visibility::Contested)
    }));
    assert_eq!(inv.relations_of(RelationKind::NameCollision).count(), 1);
}

#[test]
fn a_glob_never_matches_a_folder_and_stays_inside_the_root() {
    // a follow-up wildcard lists names and reads only files
    let files = vec![
        f(
            "home/.config/kilo/kilo.jsonc",
            r#"{"instructions":["rules/*.md"]}"#,
        ),
        f("home/.config/kilo/rules/a.md", "# a\n"),
        f(
            "home/.config/kilo/rules/sub.md/inner.md",
            "# folder named like a file\n",
        ),
    ];
    let inv = scan_files(&files, &[], None).inv;
    let names: Vec<&str> = inv
        .items_of(ItemKind::Instruction)
        .map(|i| i.name.as_str())
        .collect();
    assert_eq!(names, ["a.md"]);
}
