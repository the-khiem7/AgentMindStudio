//! SPK-5 proofs P5-3, P5-4, P5-5, P5-6: registry rules, determinism, bytes-in adapters, third adapter.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;

use ams_adapter_api::capability::*;
use ams_adapter_api::error::AdapterError;
use ams_adapter_api::model::*;
use ams_adapter_api::{AdapterEntry, CONTRACT_VERSION, ContractVersion, Reader};
use ams_registry::{Finding, Registry, Rule, validate};
use common::*;

fn codex() -> AdapterEntry {
    ams_adapter_codex::register()
}
fn kilo() -> AdapterEntry {
    ams_adapter_kilo::register()
}

fn valid_write() -> WriteDecl {
    WriteDecl {
        operations: vec![Operation::AddBinding, Operation::RestoreSnapshot],
        verified_client_range: Some(VersionRange {
            min: "1.0.0".into(),
            max: "1.9.9".into(),
        }),
        schema_confidence: Confidence::Verified,
        preservation: Preservation {
            unknown_fields: true,
            credential_bindings: true,
            comments: true,
        },
        proof_tests: vec!["TST-41".into()],
    }
}

/// Codex adapter with row 0 turned into a fully valid write row.
fn codex_with_valid_write() -> AdapterEntry {
    let mut e = codex();
    e.descriptor.rows[0].maturity = Maturity::Verified;
    e.descriptor.rows[0].write = Some(valid_write());
    e
}

fn rules(e: &AdapterEntry) -> Vec<Rule> {
    let mut v: Vec<Rule> = validate(e).into_iter().map(|f: Finding| f.rule).collect();
    v.sort();
    v.dedup();
    v
}

// ---- P5-4 ----------------------------------------------------------------------------------

#[test]
fn t1_registry_of_two_adapters_builds_without_per_client_code() {
    let reg = Registry::new(&[ams_adapter_codex::register, ams_adapter_kilo::register])
        .map_err(|f| format!("{f:?}"))
        .unwrap();
    assert_eq!(reg.entries().len(), 2);
    // surface rows are found through the same lookup call for both clients
    for s in [
        "codex-cli",
        "codex-desktop",
        "codex-ide",
        "kilo-cli",
        "kilo-vscode",
        "kilo-jetbrains",
    ] {
        assert!(
            matches!(
                reg.lookup(
                    &SurfaceId(s.into()),
                    ArtifactKind::McpServer,
                    ScopeKind::User
                ),
                Lookup::Known(_)
            ),
            "{s}"
        );
    }
}

#[test]
fn t2_missing_row_lookup_is_unknown() {
    let reg = Registry::new(&[ams_adapter_codex::register, ams_adapter_kilo::register])
        .map_err(|f| format!("{f:?}"))
        .unwrap();
    // no managed-scope skill row on a Codex surface, none for a surface nobody declared
    assert!(matches!(
        reg.lookup(
            &SurfaceId("codex-cli".into()),
            ArtifactKind::Skill,
            ScopeKind::Managed
        ),
        Lookup::Unknown
    ));
    assert!(matches!(
        reg.lookup(
            &SurfaceId("nobody".into()),
            ArtifactKind::McpServer,
            ScopeKind::User
        ),
        Lookup::Unknown
    ));
    assert!(matches!(
        reg.lookup(
            &SurfaceId("codex-cli".into()),
            ArtifactKind::McpServer,
            ScopeKind::Managed
        ),
        Lookup::Unknown
    ));
}

#[test]
fn baseline_valid_write_row_has_no_findings() {
    assert_eq!(rules(&codex_with_valid_write()), vec![]);
}

#[test]
fn t3_v02_write_without_verified_range() {
    let mut e = codex_with_valid_write();
    e.descriptor.rows[0]
        .write
        .as_mut()
        .unwrap()
        .verified_client_range = None;
    assert_eq!(rules(&e), vec![Rule::V02WriteNeedsVerifiedRange]);
}

#[test]
fn t4_v08_instruction_row_with_write() {
    let mut e = kilo();
    let i = e
        .descriptor
        .rows
        .iter()
        .position(|r| r.artifact == ArtifactKind::Instruction)
        .unwrap();
    e.descriptor.rows[i].write = Some(valid_write());
    e.descriptor.rows[i].maturity = Maturity::Verified;
    let r = rules(&e);
    assert!(r.contains(&Rule::V08InstructionCannotWrite), "{r:?}");
    // a read_only row with a write table also trips V15
    assert!(r.contains(&Rule::V15ReadOnlyRowHasWrite), "{r:?}");
}

#[test]
fn t5_v06_comment_format_write_without_comment_proof() {
    // TOML (Codex) and JSONC (Kilo) both need comment preservation
    let mut e = codex_with_valid_write();
    e.descriptor.rows[0]
        .write
        .as_mut()
        .unwrap()
        .preservation
        .comments = false;
    assert_eq!(rules(&e), vec![Rule::V06WriteNeedsCommentPreservation]);
    let mut k = kilo();
    k.descriptor.rows[0].maturity = Maturity::Verified;
    let mut w = valid_write();
    w.preservation.comments = false;
    k.descriptor.rows[0].write = Some(w);
    assert_eq!(rules(&k), vec![Rule::V06WriteNeedsCommentPreservation]);
}

#[test]
fn t6_v07_supported_without_proof_tests() {
    let mut e = codex_with_valid_write();
    e.descriptor.rows[0].maturity = Maturity::Supported;
    e.descriptor.rows[0]
        .write
        .as_mut()
        .unwrap()
        .proof_tests
        .clear();
    assert_eq!(rules(&e), vec![Rule::V07SupportedNeedsProofTests]);
}

#[test]
fn remaining_rules_each_fire_alone() {
    let case = |f: &dyn Fn(&mut AdapterEntry), want: Rule| {
        let mut e = codex_with_valid_write();
        f(&mut e);
        assert_eq!(rules(&e), vec![want]);
    };
    case(
        &|e| {
            e.descriptor.rows[0].write.as_mut().unwrap().operations =
                vec![Operation::RestoreSnapshot]
        },
        Rule::V01WriteNeedsOperation,
    );
    case(
        &|e| {
            e.descriptor.rows[0]
                .write
                .as_mut()
                .unwrap()
                .schema_confidence = Confidence::Compatible
        },
        Rule::V03WriteNeedsVerifiedSchema,
    );
    case(
        &|e| {
            e.descriptor.rows[0]
                .write
                .as_mut()
                .unwrap()
                .preservation
                .unknown_fields = false
        },
        Rule::V04WriteNeedsUnknownFieldPreservation,
    );
    case(
        &|e| {
            e.descriptor.rows[0]
                .write
                .as_mut()
                .unwrap()
                .preservation
                .credential_bindings = false
        },
        Rule::V05WriteNeedsCredentialPreservation,
    );
    case(
        &|e| e.descriptor.rows[0].surface = SurfaceId("nope".into()),
        Rule::V09SurfaceNotDeclared,
    );
    case(
        &|e| e.descriptor.rows[0].source = SourceId("nope".into()),
        Rule::V10SourceNotDeclared,
    );
    case(
        &|e| {
            e.descriptor.sources[0]
                .consumers
                .push(SurfaceId("nope".into()))
        },
        Rule::V11ConsumerNotDeclared,
    );
    case(
        &|e| {
            let r = e.descriptor.rows[0].clone();
            e.descriptor.rows.push(r)
        },
        Rule::V12DuplicateRowKey,
    );
    case(&|e| e.planner = None, Rule::V13WriteNeedsPlannerAndApplier);
    case(&|e| e.applier = None, Rule::V13WriteNeedsPlannerAndApplier);
    case(
        &|e| e.descriptor.rows[0].maturity = Maturity::Implemented,
        Rule::V16MaturityBelowVerifiedHasWrite,
    );
    case(
        &|e| e.descriptor.contract = ContractVersion { major: 2, minor: 0 },
        Rule::V17ContractUnsupported,
    );
    // V14: a readable row without a reader
    let mut e = codex();
    e.reader = None;
    assert_eq!(rules(&e), vec![Rule::V14ReadNeedsReader]);
    // V15 alone: a read_only row that declares write
    let mut e = codex_with_valid_write();
    e.descriptor.rows[0].read = Support::ReadOnly;
    assert_eq!(rules(&e), vec![Rule::V15ReadOnlyRowHasWrite]);
}

#[test]
fn contract_version_rule() {
    let host = ContractVersion { major: 1, minor: 2 };
    assert!(host.accepts(ContractVersion { major: 1, minor: 0 }));
    assert!(host.accepts(ContractVersion { major: 1, minor: 2 }));
    assert!(
        !host.accepts(ContractVersion { major: 1, minor: 3 }),
        "adapter newer than host"
    );
    assert!(
        !host.accepts(ContractVersion { major: 2, minor: 0 }),
        "major differs"
    );
    assert!(
        !host.accepts(ContractVersion { major: 0, minor: 0 }),
        "major differs"
    );
    assert_eq!(CONTRACT_VERSION, ContractVersion { major: 1, minor: 0 });
    // the registry reports the finding instead of registering a half-valid set
    fn bad() -> AdapterEntry {
        let mut e = ams_adapter_codex::register();
        e.descriptor.contract = ContractVersion { major: 9, minor: 0 };
        e
    }
    let err = Registry::new(&[ams_adapter_kilo::register, bad])
        .err()
        .unwrap();
    assert_eq!(
        err.iter().map(|f| f.rule).collect::<Vec<_>>(),
        vec![Rule::V17ContractUnsupported]
    );
}

#[test]
fn t9_descriptors_parse_and_deny_unknown_fields() {
    for e in [codex(), kilo()] {
        assert!(
            !e.descriptor.rows.is_empty(),
            "descriptor fell back to the empty default"
        );
        assert!(!e.descriptor.sources.is_empty());
    }
    // an unknown key in a row is rejected by deny_unknown_fields
    let bad = "id=\"x\"\nharness=\"X\"\ncontract={major=1,minor=0}\nsurfaces=[\"s\"]\nsources=[]\n[[rows]]\nsurface=\"s\"\nartifact=\"mcp_server\"\nscope=\"user\"\nsource=\"a\"\nread=\"supported\"\nmaturity=\"planned\"\nreload=\"none\"\nevidence=[]\nwritable=true\n";
    let r: Result<AdapterDescriptor, _> = toml_edit::de::from_str(bad);
    assert!(r.is_err(), "unknown field `writable` must be rejected");
    // the same text without the extra key parses
    let ok = bad.replace("writable=true\n", "");
    assert!(toml_edit::de::from_str::<AdapterDescriptor>(&ok).is_ok());
}

// ---- P5-5 determinism ----------------------------------------------------------------------

const CODEX_FIXTURES: [&str; 6] = [
    "codex/mcp/cases/comments/codex-home/config.toml",
    "codex/mcp/cases/unknown-field/codex-home/config.toml",
    "codex/mcp/cases/binding-diff/codex-home/config.toml",
    "codex/mcp/cases/malformed/codex-home/config.toml",
    "codex/mcp/cases/empty/codex-home/config.toml",
    "codex/mcp/cases/bom-prefixed/codex-home/config.toml",
];
const KILO_FIXTURES: [&str; 8] = [
    "kilo/mcp/cases/comments/home/.config/kilo/kilo.jsonc",
    "kilo/mcp/cases/trailing-commas/home/.config/kilo/kilo.jsonc",
    "kilo/mcp/cases/unknown-field/home/.config/kilo/kilo.jsonc",
    "kilo/mcp/cases/binding-diff/home/.config/kilo/kilo.jsonc",
    "kilo/mcp/cases/malformed/home/.config/kilo/kilo.jsonc",
    "kilo/mcp/cases/empty/home/.config/kilo/kilo.jsonc",
    "kilo/mcp/cases/bom-prefixed/home/.config/kilo/kilo.jsonc",
    "kilo/mcp/cases/valid-layers/home/.config/kilo/kilo.jsonc",
];

#[test]
fn adapters_read_the_fixtures_as_designed() {
    let c = codex()
        .reader
        .unwrap()
        .read(&obs("codex.config", &fixture_bytes(CODEX_FIXTURES[1])))
        .unwrap();
    assert_eq!(c.mcp.len(), 1);
    assert_eq!(c.mcp[0].name, "with-extras");
    assert!(matches!(&c.mcp[0].transport, Transport::Remote { url } if url.ends_with("/mcp")));
    assert_eq!(
        c.mcp[0].unknown_fields,
        vec!["x_ams_unknown_field"],
        "the documented Codex fields are modelled, only the client-only field is listed"
    );

    let c = codex()
        .reader
        .unwrap()
        .read(&obs("codex.config", &fixture_bytes(CODEX_FIXTURES[2])))
        .unwrap();
    assert_eq!(c.mcp.len(), 2);
    let names: Vec<&str> = c
        .mcp
        .iter()
        .flat_map(|a| a.credential_refs.iter().map(|r| r.name.as_str()))
        .collect();
    assert_eq!(names, ["AMS_FAKE_TOKEN_A", "AMS_FAKE_TOKEN_B"]);
    assert!(c.mcp.iter().all(|a| a.unknown_fields.is_empty()));

    let k = kilo()
        .reader
        .unwrap()
        .read(&obs("kilo.config", &fixture_bytes(KILO_FIXTURES[3])))
        .unwrap();
    assert_eq!(k.mcp.len(), 2);
    assert_eq!(k.mcp[0].credential_refs.len(), 1);
    assert_eq!(k.mcp[0].credential_refs[0].name, "AMS_FAKE_TOKEN_A");
    let k = kilo()
        .reader
        .unwrap()
        .read(&obs("kilo.config", &fixture_bytes(KILO_FIXTURES[1])))
        .unwrap();
    assert_eq!(
        k.parse_states[&SourceId("kilo.config".into())],
        ParseState::Valid,
        "trailing commas are accepted"
    );
    let k = kilo()
        .reader
        .unwrap()
        .read(&obs("kilo.config", &fixture_bytes(KILO_FIXTURES[4])))
        .unwrap();
    assert_eq!(
        k.parse_states[&SourceId("kilo.config".into())],
        ParseState::Malformed
    );
    let k = kilo()
        .reader
        .unwrap()
        .read(&obs("kilo.config", &fixture_bytes(KILO_FIXTURES[6])))
        .unwrap();
    assert_eq!(
        k.parse_states[&SourceId("kilo.config".into())],
        ParseState::Empty,
        "BOM is stripped before parsing; the file declares nothing, so it is empty (TST-1)"
    );
}

#[test]
fn p5_5_read_is_deterministic_1000_times() {
    let c = codex().reader.unwrap();
    for f in CODEX_FIXTURES {
        let o = obs("codex.config", &fixture_bytes(f));
        let first = format!("{:?}", c.read(&o).unwrap());
        for _ in 0..1000 {
            assert_eq!(format!("{:?}", c.read(&o).unwrap()), first, "{f}");
        }
    }
    let k = kilo().reader.unwrap();
    for f in KILO_FIXTURES {
        let o = obs("kilo.config", &fixture_bytes(f));
        let first = format!("{:?}", k.read(&o).unwrap());
        for _ in 0..1000 {
            assert_eq!(format!("{:?}", k.read(&o).unwrap()), first, "{f}");
        }
    }
}

#[test]
fn p5_5_apply_is_deterministic() {
    let intent = || Intent::AddBinding {
        artifact: McpArtifactSpec {
            name: "added".into(),
            transport: Transport::Remote {
                url: "https://x.invalid/mcp".into(),
            },
            enabled: Some(true),
        },
    };
    for (e, id, f) in [
        (codex(), "codex.config", CODEX_FIXTURES[0]),
        (kilo(), "kilo.config", KILO_FIXTURES[0]),
    ] {
        let o = obs(id, &fixture_bytes(f));
        let plan = e
            .planner
            .as_ref()
            .unwrap()
            .plan(&PlanRequest {
                intent: intent(),
                base: &o,
            })
            .unwrap();
        let a = e.applier.as_ref().unwrap();
        let first = a.apply(&plan, &o).unwrap();
        for _ in 0..1000 {
            let again = a.apply(&plan, &o).unwrap();
            assert_eq!(again.files[0].bytes, first.files[0].bytes, "{f}");
        }
        // the adapter's own envelope admits its own candidate in one hunk (SPK-6 section 2)
        let hunks = ams_contract_tests::envelope::check_envelope(
            &o.sources[0].bytes,
            &first.files[0].bytes,
            &first.files[0].envelope,
            1,
        )
        .unwrap();
        assert_eq!(hunks.len(), 1, "{f}");
        // the candidate re-reads as valid and contains the added server
        let re = obs(id, &first.files[0].bytes);
        let out = e.reader.as_ref().unwrap().read(&re).unwrap();
        assert!(out.mcp.iter().any(|m| m.name == "added"), "{f}");
        assert!(a.verify(&plan, &re).unwrap().reread_matches_plan);
        // original comments survive (the candidate is a superset of the original text for an append)
        let orig = String::from_utf8(fixture_bytes(f)).unwrap();
        let cand = String::from_utf8(first.files[0].bytes.clone()).unwrap();
        for line in orig.lines().filter(|l| l.contains("comment")) {
            assert!(cand.contains(line.trim()), "comment lost: {line}");
        }
    }
}

// ---- P5-3 bytes-in only: instruction globs and skill directories -----------------------------

#[test]
fn p5_3_kilo_instruction_globs_through_read_followup() {
    let k = kilo().reader.unwrap();
    let o = obs(
        "kilo.config",
        &fixture_bytes("kilo/instruction/cases/ordered-refs/home/.config/kilo/kilo.jsonc"),
    );
    let first = k.read(&o).unwrap();
    let globs: Vec<&str> = first.followups.iter().map(|f| f.glob.as_str()).collect();
    assert_eq!(
        globs,
        vec![
            "rules/ams-first.md",
            "rules/extra/*.md",
            "rules/ams-missing.md"
        ],
        "order preserved"
    );

    // Core's side of the contract, played by the test: resolve each glob with bounded discovery
    // under the config directory, read the files, and hand back bytes. The adapter never sees a path API.
    let base = fixtures().join("kilo/instruction/cases/ordered-refs/home/.config/kilo");
    let mut more = ObservationSet {
        sources: vec![],
        env: env(),
    };
    for (idx, g) in first.followups.iter().enumerate() {
        let (dir, pat) = g.glob.rsplit_once('/').unwrap();
        let files: Vec<String> = if pat.contains('*') {
            let mut v: Vec<String> = std::fs::read_dir(base.join(dir))
                .unwrap()
                .filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.ends_with(".md"))
                .collect();
            v.sort();
            v.into_iter().map(|n| format!("{dir}/{n}")).collect()
        } else {
            vec![g.glob.clone()]
        };
        for rel in files {
            let mut o = match std::fs::read(base.join(&rel)) {
                Ok(b) => present(&g.source.0, &b),
                Err(_) => ObservedSource::absent(g.source.clone(), ReadState::NotFound),
            };
            o.entry = rel;
            o.followup = Some(idx);
            more.sources.push(o);
        }
    }
    let second = k.read_followup(&first, &more).unwrap();
    let got: Vec<(String, ParseState, Option<u32>)> = second
        .instructions
        .iter()
        .map(|i| {
            let order = match i.activation {
                ams_adapter_api::model::Activation::OrderedReference { order } => Some(order),
                _ => None,
            };
            (i.entry.clone(), i.state, order)
        })
        .collect();
    assert_eq!(
        got,
        vec![
            ("rules/ams-first.md".to_owned(), ParseState::Valid, Some(0)),
            (
                "rules/extra/ams-glob-a.md".to_owned(),
                ParseState::Valid,
                Some(1)
            ),
            (
                "rules/extra/ams-glob-b.md".to_owned(),
                ParseState::Valid,
                Some(1)
            ),
            (
                "rules/ams-missing.md".to_owned(),
                ParseState::NotFound,
                Some(2)
            ),
        ]
    );
    assert_eq!(
        second.instructions[3].notes,
        [ams_adapter_api::model::ArtifactNote::MissingReference]
    );
}
// A skill adapter written against the same trait: it receives the files of one skill directory as
/// observations (SKILL.md plus siblings) and needs no handle.
struct SkillStub;
impl Reader for SkillStub {
    fn read(&self, obs: &ObservationSet) -> Result<ReadOutput, AdapterError> {
        let mut out = ReadOutput::default();
        for s in &obs.sources {
            let st = if s.source.0.ends_with("SKILL.md") {
                match ams_contract_tests::frontmatter::split(&s.bytes) {
                    ams_contract_tests::frontmatter::FrontMatter::Parsed { .. } => {
                        ParseState::Valid
                    }
                    _ => ParseState::Malformed,
                }
            } else {
                ParseState::Valid
            };
            out.parse_states.insert(s.source.clone(), st);
        }
        Ok(out)
    }
}

#[test]
fn p5_3_skill_directory_through_bytes_in() {
    let dir = fixtures().join("kilo/skill/cases/valid/home/.kilo/skills/ams-valid-skill");
    let mut set = ObservationSet {
        sources: vec![],
        env: env(),
    };
    set.sources.push(present(
        "skills/ams-valid-skill/SKILL.md",
        &std::fs::read(dir.join("SKILL.md")).unwrap(),
    ));
    set.sources.push(present(
        "skills/ams-valid-skill/references/note.md",
        &std::fs::read(dir.join("references").join("note.md")).unwrap(),
    ));
    let out = SkillStub.read(&set).unwrap();
    assert_eq!(out.parse_states.len(), 2);
    assert!(out.parse_states.values().all(|s| *s == ParseState::Valid));
}

// ---- P5-6 third adapter -----------------------------------------------------------------------

const KIRO_DESCRIPTOR: &str = r#"
id = "kiro"
harness = "Kiro"
contract = { major = 1, minor = 0 }
surfaces = ["kiro-ide", "kiro-cli"]

[[sources]]
id = "kiro.mcp"
template = "$KIRO_HOME/settings/mcp.json"
format = "json"
consumers = ["kiro-ide", "kiro-cli"]
scope = "user"

[[rows]]
surface = "kiro-ide"
artifact = "mcp_server"
scope = "user"
source = "kiro.mcp"
read = "supported"
maturity = "implemented"
reload = "unknown"
evidence = []

[[rows]]
surface = "kiro-cli"
artifact = "mcp_server"
scope = "user"
source = "kiro.mcp"
read = "supported"
maturity = "implemented"
reload = "unknown"
evidence = []
"#;

struct KiroStub;
impl Reader for KiroStub {
    fn read(&self, obs: &ObservationSet) -> Result<ReadOutput, AdapterError> {
        let mut out = ReadOutput::default();
        let id = SourceId("kiro.mcp".into());
        let Some(src) = obs.get(&id) else {
            return Ok(out);
        };
        let body = src
            .bytes
            .strip_prefix(&[0xEF, 0xBB, 0xBF])
            .unwrap_or(&src.bytes);
        let Ok(v) = serde_json::from_slice::<serde_json::Value>(body) else {
            out.parse_states.insert(id, ParseState::Malformed);
            return Ok(out);
        };
        out.parse_states.insert(id.clone(), ParseState::Valid);
        if let Some(m) = v.get("mcpServers").and_then(|m| m.as_object()) {
            for (name, e) in m {
                let transport = match e.get("url").and_then(|u| u.as_str()) {
                    Some(u) => Transport::Remote { url: u.to_owned() },
                    None => Transport::Local {
                        command: e
                            .get("command")
                            .and_then(|c| c.as_str())
                            .unwrap_or_default()
                            .to_owned(),
                        args: vec![],
                    },
                };
                out.mcp.push(McpArtifact {
                    name: name.clone(),
                    source: id.clone(),
                    pointer: NativePointer(format!("mcpServers.{name}")),
                    entry: String::new(),
                    transport,
                    enabled: None,
                    credential_refs: vec![],
                    unknown_fields: vec![],
                });
            }
        }
        Ok(out)
    }
}

fn kiro() -> AdapterEntry {
    AdapterEntry {
        descriptor: toml_edit::de::from_str(KIRO_DESCRIPTOR).unwrap(),
        tokens: vec![],
        reader: Some(Box::new(KiroStub)),
        planner: None,
        applier: None,
    }
}

#[test]
fn p5_6_third_adapter_registers_without_touching_core() {
    let reg = Registry::new(&[
        ams_adapter_codex::register,
        ams_adapter_kilo::register,
        kiro,
    ])
    .map_err(|f| format!("{f:?}"))
    .unwrap();
    assert_eq!(reg.entries().len(), 3);
    assert!(matches!(
        reg.lookup(
            &SurfaceId("kiro-cli".into()),
            ArtifactKind::McpServer,
            ScopeKind::User
        ),
        Lookup::Known(_)
    ));
    let e = &reg.entries()[2];
    let out = e
        .reader
        .as_ref()
        .unwrap()
        .read(&obs(
            "kiro.mcp",
            &fixture_bytes("kiro/mcp/cases/binding-diff/kiro-home/settings/mcp.json"),
        ))
        .unwrap();
    assert_eq!(out.mcp.len(), 2);
    assert_eq!(out.mcp[0].name, "primary-alias");
}

#[test]
fn codex_apply_keeps_crlf_and_missing_final_newline() {
    let e = codex();
    let intent = Intent::AddBinding {
        artifact: McpArtifactSpec {
            name: "added".into(),
            transport: Transport::Remote {
                url: "https://x.invalid".into(),
            },
            enabled: None,
        },
    };
    let base = String::from_utf8(fixture_bytes(CODEX_FIXTURES[0]))
        .unwrap()
        .replace('\n', "\r\n");
    let o = obs("codex.config", base.as_bytes());
    let plan = e
        .planner
        .as_ref()
        .unwrap()
        .plan(&PlanRequest { intent, base: &o })
        .unwrap();
    let c = e.applier.as_ref().unwrap().apply(&plan, &o).unwrap();
    let s = String::from_utf8(c.files[0].bytes.clone()).unwrap();
    assert!(
        !s.replace("\r\n", "").contains('\n'),
        "every line keeps CRLF"
    );
    assert!(
        !s.ends_with('\n'),
        "fixture has no final newline; none is added"
    );
    ams_contract_tests::envelope::check_envelope(
        base.as_bytes(),
        s.as_bytes(),
        &c.files[0].envelope,
        1,
    )
    .unwrap();
}
