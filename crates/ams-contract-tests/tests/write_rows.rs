//! TST-41 for the three shipped MCP write rows (Codex CLI 0.125.0, Kiro CLI 3.10.3 and the Kilo
//! VS Code extension 7.8.40, AMS-D40, INV-6, INV-7): on the fixtures of `fixtures/clients/` (read
//! only) and on generated documents, read, normalize, render with no change and expect no byte
//! difference; apply each supported change and expect only that field to differ; comments, unknown
//! fields and credential bindings survive; 10,000 random edit scripts per row. The rows are the
//! ones `register()` returns, never a test table. Also: the declared rows pass the registry rules
//! (INV-7, INV-8), the Copilot rows stay read-only and unverified (AMS-D27), and a version outside
//! the verified range blocks the write (AMS-D10).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use ams_adapter_api::AdapterEntry;
use ams_adapter_api::capability::{CapabilityRow, Confidence, Maturity, Operation, Support};
use ams_adapter_api::model::{
    ArtifactKind, BindingChange, Intent, McpArtifact, McpArtifactSpec, NativePointer,
    ObservationSet, ObservedSource, PlanRequest, ScopeKind, SourceId, SurfaceId, Transport,
};
use ams_adapter_api::text::detect;
use ams_registry::range::{RangeStatus, client_range_status};
use common::wprops::*;
use proptest::prelude::*;
use sha2::{Digest, Sha256};

// -------------------------------------------------------------------------- the three rows

struct Row {
    surface: &'static str,
    version: &'static str,
    driver: fn() -> Driver,
    fixtures: &'static [&'static str],
    blocked: &'static [&'static str],
}

const ROWS: [Row; 3] = [
    Row {
        surface: "codex-cli",
        version: "0.125.0",
        driver: Driver::shipped_codex,
        fixtures: &[
            "codex/mcp/cases/comments/codex-home/config.toml",
            "codex/mcp/cases/valid-layers/codex-home/config.toml",
            "codex/mcp/cases/unknown-field/codex-home/config.toml",
            "codex/mcp/cases/binding-diff/codex-home/config.toml",
            "codex/mcp/cases/bom-prefixed/codex-home/config.toml",
            "codex/mcp/cases/empty/codex-home/config.toml",
        ],
        blocked: &[
            "codex/mcp/cases/duplicate-key/codex-home/config.toml",
            "codex/mcp/cases/malformed/codex-home/config.toml",
        ],
    },
    Row {
        surface: "kiro-cli",
        version: "3.10.3",
        driver: Driver::shipped_kiro,
        fixtures: &[
            "kiro/mcp/cases/valid-layers/kiro-home/settings/mcp.json",
            "kiro/mcp/cases/unknown-field/kiro-home/settings/mcp.json",
            "kiro/mcp/cases/binding-diff/kiro-home/settings/mcp.json",
            "kiro/mcp/cases/bom-prefixed/kiro-home/settings/mcp.json",
            "kiro/mcp/cases/empty/kiro-home/settings/mcp.json",
        ],
        blocked: &[
            "kiro/mcp/cases/duplicate-name/kiro-home/settings/mcp.json",
            "kiro/mcp/cases/malformed/kiro-home/settings/mcp.json",
            "kiro/mcp/cases/jsonc-comments-in-json/kiro-home/settings/mcp.json",
        ],
    },
    Row {
        surface: "kilo-vscode",
        version: "7.8.40",
        driver: Driver::shipped_kilo,
        fixtures: &[
            "kilo/mcp/cases/comments/home/.config/kilo/kilo.jsonc",
            "kilo/mcp/cases/trailing-commas/home/.config/kilo/kilo.jsonc",
            "kilo/mcp/cases/valid-layers/home/.config/kilo/kilo.jsonc",
            "kilo/mcp/cases/unknown-field/home/.config/kilo/kilo.jsonc",
            "kilo/mcp/cases/binding-diff/home/.config/kilo/kilo.jsonc",
            "kilo/mcp/cases/bom-prefixed/home/.config/kilo/kilo.jsonc",
            "kilo/mcp/cases/empty/home/.config/kilo/kilo.jsonc",
        ],
        blocked: &["kilo/mcp/cases/malformed/home/.config/kilo/kilo.jsonc"],
    },
];

fn plan_of(d: &Driver, bytes: &[u8], intent: Intent) -> Option<ams_adapter_api::model::PlanOutput> {
    let obs = common::obs(d.source, bytes);
    d.entry
        .planner
        .as_ref()
        .unwrap()
        .plan(&PlanRequest { intent, base: &obs })
        .ok()
}

fn fresh_spec(name: &str, remote: bool, enabled: Option<bool>) -> McpArtifactSpec {
    McpArtifactSpec {
        name: name.into(),
        transport: transport(remote, 7),
        enabled,
    }
}

/// The model fields that differ between two readings of one entry.
fn differing(a: &McpArtifact, b: &McpArtifact) -> Vec<&'static str> {
    let mut out = Vec::new();
    if a.transport != b.transport {
        out.push("transport");
    }
    if a.enabled != b.enabled {
        out.push("enabled");
    }
    if a.credential_refs != b.credential_refs {
        out.push("credentials");
    }
    if a.unknown_fields != b.unknown_fields {
        out.push("unknown");
    }
    out
}

fn assert_others_same(before: &[McpArtifact], after: &[McpArtifact], target: &str, ctx: &str) {
    for a in before.iter().filter(|a| a.name != target) {
        let b = after.iter().find(|b| b.name == a.name);
        assert!(
            b.is_some_and(|b| same_model(a, b)),
            "{ctx}: {} changed",
            a.name
        );
    }
    for b in after.iter().filter(|b| b.name != target) {
        assert!(
            before.iter().any(|a| a.name == b.name),
            "{ctx}: {} appeared",
            b.name
        );
    }
}

fn assert_file_facts(before: &[u8], after: &[u8], ctx: &str) {
    let (m, n) = (detect(before), detect(after));
    assert_eq!(m.bom, n.bom, "{ctx}: byte-order mark");
    assert!(!n.eol_mixed(), "{ctx}: mixed line endings");
    if m.crlf + m.lf > 0 && n.crlf + n.lf > 0 {
        assert_eq!(m.crlf_dominant(), n.crlf_dominant(), "{ctx}: line ending");
    }
    // a file emptied by removing its only entry has no last line left to end
    let emptied = after.len() <= if n.bom { 3 } else { 0 };
    if !emptied {
        assert_eq!(m.final_newline, n.final_newline, "{ctx}: final newline");
    }
    for c in comment_lines(before) {
        assert!(
            comment_lines(after).contains(&c),
            "{ctx}: comment lost: {c}"
        );
    }
}

/// TST-41 on one fixture file: no-op identity, every supported change alone, an add.
fn prove_file(row: &Row, rel: &str) {
    let d = (row.driver)();
    let bytes = common::fixture_bytes(rel);
    assert!(!bytes.is_empty(), "fixture {rel} is missing");
    let arts = d.artifacts(&bytes);
    let ctx = |op: &str, n: &str| format!("{rel} {op} {n}");

    for a in &arts {
        // a plan that sets what the file already holds changes nothing
        if let Some(e) = a.enabled {
            let p = plan_of(
                &d,
                &bytes,
                Intent::UpdateBinding {
                    pointer: a.pointer.clone(),
                    change: BindingChange {
                        set_enabled: Some(e),
                        set_transport: None,
                    },
                },
            );
            assert!(
                p.is_none_or(|p| p.changes.is_empty()),
                "{}",
                ctx("noop-enabled", &a.name)
            );
        }
        let p = plan_of(
            &d,
            &bytes,
            Intent::UpdateBinding {
                pointer: a.pointer.clone(),
                change: BindingChange {
                    set_enabled: None,
                    set_transport: Some(a.transport.clone()),
                },
            },
        );
        assert!(
            p.is_none_or(|p| p.changes.is_empty()),
            "{}",
            ctx("noop-transport", &a.name)
        );

        // render with no change: a plan whose every change keeps its old value renders the same bytes
        let toggle = a.enabled.map(|e| BindingChange {
            set_enabled: Some(!e),
            set_transport: None,
        });
        let swap = BindingChange {
            set_enabled: None,
            set_transport: Some(transport(
                !matches!(a.transport, Transport::Remote { .. }),
                3,
            )),
        };
        for change in toggle.into_iter().chain([swap]) {
            let Some(mut plan) = plan_of(
                &d,
                &bytes,
                Intent::UpdateBinding {
                    pointer: a.pointer.clone(),
                    change,
                },
            ) else {
                continue;
            };
            plan.changes.retain(|c| c.before.is_some());
            for c in &mut plan.changes {
                c.after = c.before.clone();
            }
            if plan.changes.is_empty() {
                continue;
            }
            let obs = common::obs(d.source, &bytes);
            let cand = d
                .entry
                .applier
                .as_ref()
                .unwrap()
                .apply(&plan, &obs)
                .unwrap();
            assert_eq!(
                cand.files[0].bytes,
                bytes,
                "{}",
                ctx("render-no-change", &a.name)
            );
        }

        // every supported change alone
        let ops: Vec<(&str, Intent, &[&str])> = vec![
            (
                "disable",
                Intent::DisableBinding {
                    pointer: a.pointer.clone(),
                },
                &["enabled"],
            ),
            (
                "enable",
                Intent::UpdateBinding {
                    pointer: a.pointer.clone(),
                    change: BindingChange {
                        set_enabled: Some(true),
                        set_transport: None,
                    },
                },
                &["enabled"],
            ),
            (
                "to-local",
                Intent::UpdateBinding {
                    pointer: a.pointer.clone(),
                    change: BindingChange {
                        set_enabled: None,
                        set_transport: Some(transport(false, 5)),
                    },
                },
                &["transport"],
            ),
            (
                "to-remote",
                Intent::UpdateBinding {
                    pointer: a.pointer.clone(),
                    change: BindingChange {
                        set_enabled: None,
                        set_transport: Some(transport(true, 6)),
                    },
                },
                &["transport"],
            ),
            (
                "remove",
                Intent::RemoveBinding {
                    pointer: a.pointer.clone(),
                },
                &[],
            ),
        ];
        for (op, intent, allowed) in ops {
            let Some(next) = d
                .step(&bytes, intent.clone())
                .unwrap_or_else(|e| panic!("{}: {e}", ctx(op, &a.name)))
            else {
                continue;
            };
            let c = ctx(op, &a.name);
            let after = d.artifacts(&next);
            assert_others_same(&arts, &after, &a.name, &c);
            assert_file_facts(&bytes, &next, &c);
            let new = after.iter().find(|b| b.name == a.name);
            if op == "remove" {
                assert!(new.is_none(), "{c}");
            } else {
                let new = new.unwrap_or_else(|| panic!("{c}: entry gone"));
                for f in differing(a, new) {
                    assert!(allowed.contains(&f), "{c}: {f} changed");
                }
                // a second run of the same change adds nothing
                if let Some(again) = d.step(&next, intent).unwrap() {
                    assert_eq!(again, next, "{c}: not idempotent");
                }
            }
        }
    }

    // an add leaves every existing entry as it is
    for (i, (remote, enabled)) in [(true, None), (false, Some(false))].into_iter().enumerate() {
        let name = format!("ams-added-{i}");
        let c = ctx("add", &name);
        let spec = fresh_spec(&name, remote, enabled);
        let Some(next) = d
            .step(
                &bytes,
                Intent::AddBinding {
                    artifact: spec.clone(),
                },
            )
            .unwrap()
        else {
            panic!("{c}: no plan");
        };
        let after = d.artifacts(&next);
        assert_others_same(&arts, &after, &name, &c);
        assert_file_facts(&bytes, &next, &c);
        let n = after.iter().find(|b| b.name == name).unwrap();
        assert_eq!(n.transport, spec.transport, "{c}");
        if enabled.is_some() {
            assert_eq!(n.enabled, enabled, "{c}");
        }
    }
}

#[test]
fn tst41_codex_cli_fixtures() {
    for f in ROWS[0].fixtures {
        prove_file(&ROWS[0], f);
    }
}

#[test]
fn tst41_kiro_cli_fixtures() {
    for f in ROWS[1].fixtures {
        prove_file(&ROWS[1], f);
    }
}

#[test]
fn tst41_kilo_vscode_fixtures() {
    for f in ROWS[2].fixtures {
        prove_file(&ROWS[2], f);
    }
}

#[test]
fn unknown_fields_and_the_sibling_object_survive_every_edit_textually() {
    // Kiro: the `powers` object and the per-server members stay byte for byte
    let d = Driver::shipped_kiro();
    let rel = "kiro/mcp/cases/unknown-field/kiro-home/settings/mcp.json";
    let bytes = common::fixture_bytes(rel);
    let text = String::from_utf8(bytes.clone()).unwrap();
    for intent in [
        Intent::AddBinding {
            artifact: fresh_spec("ams-added", true, None),
        },
        Intent::DisableBinding {
            pointer: NativePointer("mcpServers.with-extras".into()),
        },
    ] {
        let next = d.step(&bytes, intent).unwrap().unwrap();
        let next = String::from_utf8(next).unwrap();
        for kept in [
            r#""autoApprove": ["tool_a"]"#,
            r#""disabledTools": ["tool_b"]"#,
            r#""timeout": 20000"#,
            r#""x_ams_unknown_field": "kept""#,
            r#""powers": { "x_ams_unknown_top_level_object": {} }"#,
        ] {
            assert!(next.contains(kept), "lost {kept}");
        }
    }
    // Codex: comments and unrelated tables stay byte for byte
    let d = Driver::shipped_codex();
    let bytes = common::fixture_bytes("codex/mcp/cases/comments/codex-home/config.toml");
    let text0 = String::from_utf8(bytes.clone()).unwrap();
    let a = d.artifacts(&bytes);
    let last = a.last().unwrap();
    let next = d
        .step(
            &bytes,
            Intent::DisableBinding {
                pointer: last.pointer.clone(),
            },
        )
        .unwrap()
        .unwrap();
    let next = String::from_utf8(next).unwrap();
    for line in text0.lines().filter(|l| l.trim_start().starts_with('#')) {
        assert!(next.contains(line.trim_end()), "lost {line}");
    }
    let _ = text;
}

// -------------------------------------------------------------------- blocked and safe cases

#[test]
fn a_file_the_adapter_cannot_safely_edit_blocks_every_write() {
    for row in &ROWS {
        let d = (row.driver)();
        for rel in row.blocked {
            let bytes = common::fixture_bytes(rel);
            assert!(!bytes.is_empty(), "{rel}");
            let intent = Intent::AddBinding {
                artifact: fresh_spec("ams-x", true, None),
            };
            assert!(
                plan_of(&d, &bytes, intent).is_none(),
                "{rel} must block a write"
            );
        }
    }
}

#[test]
fn two_kilo_config_sources_block_every_write() {
    // AMS-D29: both `kilo.jsonc` and `kilo.json` present
    let d = Driver::shipped_kilo();
    let a = common::fixture_bytes("kilo/mcp/cases/both-extensions/home/.config/kilo/kilo.jsonc");
    let b = common::fixture_bytes("kilo/mcp/cases/both-extensions/home/.config/kilo/kilo.json");
    let sha = |x: &[u8]| -> [u8; 32] { Sha256::digest(x).into() };
    let obs = ObservationSet {
        sources: vec![
            ObservedSource::present(SourceId("kilo.config".into()), a.clone(), sha(&a)),
            ObservedSource::present(SourceId("kilo.config.json".into()), b.clone(), sha(&b)),
        ],
        env: common::env(),
    };
    for intent in [
        Intent::AddBinding {
            artifact: fresh_spec("ams-x", true, None),
        },
        Intent::DisableBinding {
            pointer: NativePointer("mcp.anything".into()),
        },
        Intent::RemoveBinding {
            pointer: NativePointer("mcp.anything".into()),
        },
    ] {
        let err = d
            .entry
            .planner
            .as_ref()
            .unwrap()
            .plan(&PlanRequest { intent, base: &obs });
        assert!(err.is_err());
    }
    // a lone `kilo.json` is not the primary source: nothing is written to a guessed file
    let only = ObservationSet {
        sources: vec![ObservedSource::present(
            SourceId("kilo.config.json".into()),
            b.clone(),
            sha(&b),
        )],
        env: common::env(),
    };
    assert!(
        d.entry
            .planner
            .as_ref()
            .unwrap()
            .plan(&PlanRequest {
                intent: Intent::AddBinding {
                    artifact: fresh_spec("ams-x", true, None)
                },
                base: &only
            })
            .is_err()
    );
}

#[test]
fn mixed_line_endings_block_every_write() {
    let docs: [(&str, &[u8]); 3] = [
        ("codex.config", b"model = \"x\"\r\n[mcp_servers.a]\nurl = \"https://h.example/m\"\n"),
        ("kiro.mcp", b"{\r\n  \"mcpServers\": {\n    \"a\": { \"url\": \"https://h.example/m\" }\n  }\r\n}\n"),
        ("kilo.config", b"{\r\n  \"mcp\": {\n    \"a\": { \"type\": \"remote\", \"url\": \"https://h.example/m\" }\n  }\r\n}\n"),
    ];
    for (row, (source, bytes)) in ROWS.iter().zip(docs) {
        let d = (row.driver)();
        assert_eq!(d.source, source);
        assert!(
            plan_of(
                &d,
                bytes,
                Intent::AddBinding {
                    artifact: fresh_spec("b", true, None)
                }
            )
            .is_none()
        );
    }
}

#[test]
fn no_credential_value_reaches_a_plan_or_an_error() {
    let cases: [(Driver, Vec<u8>); 3] = [
        (Driver::shipped_codex(), render_toml(&secret_doc())),
        (Driver::shipped_kiro(), render_json(&secret_doc())),
        (Driver::shipped_kilo(), render_jsonc(&secret_doc())),
    ];
    for (d, bytes) in cases {
        let a = d.artifacts(&bytes);
        assert!(!a.is_empty());
        for art in &a {
            for intent in [
                Intent::DisableBinding {
                    pointer: art.pointer.clone(),
                },
                Intent::RemoveBinding {
                    pointer: art.pointer.clone(),
                },
                Intent::UpdateBinding {
                    pointer: art.pointer.clone(),
                    change: BindingChange {
                        set_enabled: Some(false),
                        set_transport: Some(transport(false, 1)),
                    },
                },
            ] {
                let obs = common::obs(d.source, &bytes);
                let r = d
                    .entry
                    .planner
                    .as_ref()
                    .unwrap()
                    .plan(&PlanRequest { intent, base: &obs });
                let shown = format!("{r:?}");
                assert!(
                    !shown.contains("valueone"),
                    "a credential value reached a plan"
                );
                if let Ok(p) = r {
                    let c = d.entry.applier.as_ref().unwrap().apply(&p, &obs);
                    assert!(!format!("{:?}", c.as_ref().map(|c| &c.flags)).contains("valueone"));
                }
            }
        }
    }
}

fn secret_doc() -> Doc {
    Doc {
        servers: vec![Srv {
            name: "s".into(),
            remote: false,
            enabled: Some(true),
            comment: None,
            env: true,
            unknown: true,
        }],
        crlf: false,
        final_newline: true,
        bom: false,
        head_comment: false,
        tail: false,
        trailing_comma: false,
    }
}

// ------------------------------------------------------------------- generated: 10,000 per row

proptest! {
    #![proptest_config(ProptestConfig { cases: 10_000, .. ProptestConfig::default() })]

    #[test]
    fn tst41_codex_cli_random_edits(d in doc(), script in ops()) {
        check(&Driver::shipped_codex(), render_toml(&d), &script)?;
    }

    #[test]
    fn tst41_kiro_cli_random_edits(d in doc(), script in ops()) {
        check(&Driver::shipped_kiro(), render_json(&d), &script)?;
    }

    #[test]
    fn tst41_kilo_vscode_random_edits(d in doc(), script in ops()) {
        check(&Driver::shipped_kilo(), render_jsonc(&d), &script)?;
    }
}

// ----------------------------------------------------- the declared rows and the version gate

fn shipped() -> Vec<AdapterEntry> {
    vec![
        ams_adapter_codex::register(),
        ams_adapter_kiro::register(),
        ams_adapter_kilo::register(),
        ams_adapter_copilot_cli::register(),
        ams_adapter_copilot_vscode::register(),
    ]
}

fn write_rows(e: &AdapterEntry) -> Vec<&CapabilityRow> {
    e.descriptor
        .rows
        .iter()
        .filter(|r| r.write.is_some())
        .collect()
}

#[test]
fn exactly_three_rows_declare_a_write_and_each_one_is_verified() {
    let mut found = Vec::new();
    for e in shipped() {
        for r in write_rows(&e) {
            found.push((e.descriptor.id.0.clone(), r.surface.0.clone()));
            let w = r.write.as_ref().unwrap();
            // INV-7: range, schema, an explicit mutation, proven preservation
            assert_eq!(r.artifact, ArtifactKind::McpServer);
            assert_eq!(r.scope, ScopeKind::User);
            assert_eq!(r.maturity, Maturity::Verified);
            assert_eq!(r.read, Support::Supported);
            assert_eq!(r.read_confidence, Confidence::Verified);
            assert_eq!(w.schema_confidence, Confidence::Verified);
            assert!(
                w.preservation.unknown_fields
                    && w.preservation.credential_bindings
                    && w.preservation.comments
            );
            assert_eq!(w.proof_tests, ["TST-41"]);
            for op in [
                Operation::AddBinding,
                Operation::UpdateBinding,
                Operation::DisableBinding,
                Operation::RemoveBinding,
            ] {
                assert!(w.operations.contains(&op), "{op:?}");
            }
            // the range is the one version read on the reference host, nothing wider
            let range = w.verified_client_range.as_ref().unwrap();
            assert_eq!(range.min, range.max);
            assert!(e.planner.is_some() && e.applier.is_some());
        }
    }
    found.sort();
    assert_eq!(
        found,
        [
            ("codex".into(), "codex-cli".into()),
            ("kilo".into(), "kilo-vscode".into()),
            ("kiro".into(), "kiro-cli".into()),
        ] as [(String, String); 3]
    );
    for (row, (_, surface)) in
        ROWS.iter()
            .zip([("", "codex-cli"), ("", "kiro-cli"), ("", "kilo-vscode")])
    {
        assert_eq!(row.surface, surface);
    }
}

#[test]
fn instruction_rows_never_write_and_copilot_rows_stay_read_only_and_unverified() {
    for e in shipped() {
        for r in &e.descriptor.rows {
            if r.artifact == ArtifactKind::Instruction {
                assert!(r.write.is_none(), "INV-8: {}", r.surface.0);
                assert_eq!(r.read, Support::ReadOnly);
            }
            if e.descriptor.id.0.starts_with("copilot") {
                assert!(r.write.is_none(), "AMS-D27: {}", r.surface.0);
            }
        }
        for w in &e.descriptor.skill_writes {
            if e.descriptor.id.0.starts_with("copilot") {
                assert!(!w.verified);
            }
        }
    }
    let reg = common::fixtures::registry();
    for e in reg.entries() {
        assert!(
            ams_registry::validate(e).is_empty(),
            "{}",
            e.descriptor.id.0
        );
    }
}

#[test]
fn a_version_outside_the_verified_range_reports_version_unverified_and_blocks_the_write() {
    let reg = common::fixtures::registry();
    for row in &ROWS {
        let r = row_of(&reg, row.surface);
        // inside: exactly the version that was read
        assert_eq!(
            client_range_status(r, Some(row.version)),
            RangeStatus::Inside
        );
        assert!(!RangeStatus::Inside.blocks_write());
        let v = row.version;
        let (maj, rest) = v.split_once('.').unwrap();
        let newer_patch = {
            let mut p: Vec<u64> = v.split('.').map(|x| x.parse().unwrap()).collect();
            *p.last_mut().unwrap() += 1;
            p.iter().map(u64::to_string).collect::<Vec<_>>().join(".")
        };
        let older_patch = {
            let mut p: Vec<u64> = v.split('.').map(|x| x.parse().unwrap()).collect();
            let last = p.last_mut().unwrap();
            *last = last.saturating_sub(1);
            if p.iter().all(|x| *x == 0) {
                "0.0.0".into()
            } else {
                p.iter().map(u64::to_string).collect::<Vec<_>>().join(".")
            }
        };
        for out in [
            newer_patch,
            older_patch,
            format!("{}.{rest}", maj.parse::<u64>().unwrap() + 1),
            format!("{v}-beta"),
        ] {
            let s = client_range_status(r, Some(&out));
            // a build suffix keeps the numeric part (7.8.40-win32-x64 is 7.8.40)
            if out.starts_with(v) {
                assert_eq!(s, RangeStatus::Inside, "{out}");
            } else {
                assert_eq!(s, RangeStatus::Outside, "{out}");
                assert!(s.blocks_write());
            }
        }
        for unknown in [None, Some(""), Some("not a version")] {
            let s = client_range_status(r, unknown);
            assert_eq!(s, RangeStatus::Unknown);
            assert!(s.blocks_write());
        }
    }
    // a row without a write table has no range: nothing to write
    let sib = row_of(&reg, "codex-desktop");
    assert_eq!(
        client_range_status(sib, Some("0.125.0")),
        RangeStatus::NoWrite
    );
    assert!(RangeStatus::NoWrite.blocks_write());
}

fn row_of<'r>(reg: &'r ams_registry::Registry, surface: &str) -> &'r CapabilityRow {
    match reg.lookup(
        &SurfaceId(surface.into()),
        ArtifactKind::McpServer,
        ScopeKind::User,
    ) {
        ams_adapter_api::capability::Lookup::Known(r) => r,
        ams_adapter_api::capability::Lookup::Unknown => panic!("no row for {surface}"),
    }
}

#[test]
fn the_sibling_surfaces_of_a_shared_source_stay_read_only() {
    let reg = common::fixtures::registry();
    for s in [
        "codex-desktop",
        "codex-ide",
        "kiro-ide",
        "kilo-cli",
        "kilo-jetbrains",
        "copilot-cli",
        "copilot-vscode",
    ] {
        assert!(row_of(&reg, s).write.is_none(), "{s}");
    }
}
