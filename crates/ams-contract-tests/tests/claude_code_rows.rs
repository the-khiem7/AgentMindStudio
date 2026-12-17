//! TST-41 for the Claude Code rows (extension 2.1.341, AMS-D116, AMS-D117, AMS-D40, INV-6, INV-7):
//! the user-scope MCP write row and the skill folder row, on the fixtures of
//! `fixtures/clients/claude-code` (read only) and on generated documents.
//!
//! Per MCP operation: render with no change and expect no byte difference; apply each supported
//! change and expect only that field to differ; unknown fields, the other layers, the rest of the
//! state file and credential bindings survive; 10,000 random edit scripts. Because `.claude.json`
//! is the client's own state file, every candidate must also leave every byte outside the text of
//! `mcpServers` unchanged, and the plan must carry the file-hash precondition and the warning.
//! The rows are the ones `register()` returns, never a test table.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::ops::Range;

use ams_adapter_api::AdapterEntry;
use ams_adapter_api::capability::{Confidence, Maturity, Operation, SkillWriteDecl, Support};
use ams_adapter_api::error::ErrorCode;
use ams_adapter_api::model::{
    ArtifactKind, BindingChange, Intent, McpArtifact, McpArtifactSpec, NativePointer,
    ObservationSet, ObservedSource, ParseState, PlanOutput, PlanRequest, ScopeKind, SourceId,
    Transport,
};
use ams_adapter_api::text::detect;
use ams_core::envelope;
use jsonc_parser::common::Ranged;
use jsonc_parser::{CollectOptions, ParseOptions, ast, parse_to_ast};
use proptest::prelude::*;
use sha2::{Digest, Sha256};

const SOURCE: &str = "claude.mcp";
const VERSION: &str = "2.1.341";

fn sha(b: &[u8]) -> [u8; 32] {
    Sha256::digest(b).into()
}

// ----------------------------------------------------------------------------------- the driver

struct Driver {
    entry: AdapterEntry,
}

impl Driver {
    fn shipped() -> Self {
        Self {
            entry: ams_adapter_claude_code::register(),
        }
    }

    fn obs(&self, bytes: &[u8]) -> ObservationSet {
        common::obs(SOURCE, bytes)
    }

    fn read(&self, bytes: &[u8]) -> ams_adapter_api::model::ReadOutput {
        self.entry
            .reader
            .as_ref()
            .unwrap()
            .read(&self.obs(bytes))
            .unwrap()
    }

    /// The user-scope servers of the source, in file order.
    fn artifacts(&self, bytes: &[u8]) -> Vec<McpArtifact> {
        self.read(bytes)
            .mcp
            .into_iter()
            .filter(|m| m.source.0 == SOURCE)
            .collect()
    }

    fn plan(&self, bytes: &[u8], intent: Intent) -> Result<PlanOutput, String> {
        let obs = self.obs(bytes);
        self.entry
            .planner
            .as_ref()
            .unwrap()
            .plan(&PlanRequest { intent, base: &obs })
            .map_err(|e| e.to_string())
    }

    /// One planned and applied edit. `Ok(None)` is a refusal or a plan with nothing to change;
    /// `Ok(Some)` is the candidate, already checked against its envelope, its re-read and the
    /// rule of AMS-D117 (every byte outside the text of `mcpServers` is unchanged).
    fn step(&self, bytes: &[u8], intent: Intent) -> Result<Option<Vec<u8>>, String> {
        let Ok(plan) = self.plan(bytes, intent) else {
            return Ok(None);
        };
        // every plan names the file hash it was made for and carries the client warning
        if plan.preconditions.len() != 1 || plan.preconditions[0].sha256 != sha(bytes) {
            return Err("the plan has no file-hash precondition".into());
        }
        if !plan.loss.iter().any(|w| {
            w.code == ErrorCode::ExternalChange
                && w.subject.as_ref().map(|s| s.as_str()) == Some("client-overwrites-file")
        }) {
            return Err("the plan carries no client-overwrites-file warning".into());
        }
        if plan.changes.is_empty() {
            return Ok(None);
        }
        let obs = self.obs(bytes);
        let cand = self
            .entry
            .applier
            .as_ref()
            .unwrap()
            .apply(&plan, &obs)
            .map_err(|e| format!("apply failed: {e}"))?;
        let f = &cand.files[0];
        if !envelope::within(bytes, &f.bytes, &f.envelope) {
            return Err("candidate leaves its envelope".into());
        }
        outside_servers_unchanged(bytes, &f.bytes)?;
        let after = self.read(&f.bytes);
        if !matches!(
            after.parse_states.get(&SourceId(SOURCE.into())),
            Some(ParseState::Valid | ParseState::Empty)
        ) {
            return Err("candidate does not parse".into());
        }
        let v = self
            .entry
            .applier
            .as_ref()
            .unwrap()
            .verify(&plan, &self.obs(&f.bytes))
            .map_err(|e| format!("verify failed: {e}"))?;
        if !v.reread_matches_plan {
            return Err("the re-read does not show the planned change".into());
        }
        Ok(Some(f.bytes.clone()))
    }
}

fn strict() -> ParseOptions {
    ParseOptions {
        allow_comments: false,
        allow_trailing_commas: false,
        allow_loose_object_property_names: false,
        allow_missing_commas: false,
        allow_single_quoted_strings: false,
        allow_hexadecimal_numbers: false,
        allow_unary_plus_numbers: false,
        allow_bare_decimal_point_numbers: false,
        allow_non_finite_numbers: false,
        allow_extended_string_escapes: false,
    }
}

/// Byte range of the value of the top-level `mcpServers` member (BOM included in the offsets), or,
/// when the member is absent, the position after the last member of the root.
fn servers_span(bytes: &[u8]) -> (Range<usize>, bool) {
    let bom = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        3
    } else {
        0
    };
    let text = std::str::from_utf8(&bytes[bom..]).unwrap();
    let parsed = parse_to_ast(text, &CollectOptions::default(), &strict()).unwrap();
    let Some(ast::Value::Object(root)) = parsed.value else {
        panic!("the root is not an object")
    };
    match root
        .properties
        .iter()
        .find(|p| p.name.as_str() == "mcpServers")
    {
        Some(p) => {
            let r = p.value.range();
            (r.start + bom..r.end + bom, true)
        }
        None => {
            let at = root
                .properties
                .last()
                .map_or(root.range.start + 1, |p| p.range.end)
                + bom;
            (at..at, false)
        }
    }
}

/// AMS-D117: the candidate equals the original everywhere except inside the text of `mcpServers`
/// (or, when the member is new, at the one place the member is inserted).
fn outside_servers_unchanged(before: &[u8], after: &[u8]) -> Result<(), String> {
    let (span, _) = servers_span(before);
    let (head, tail) = (&before[..span.start], &before[span.end..]);
    if !after.starts_with(head) {
        return Err("a byte before the text of mcpServers changed".into());
    }
    if !after.ends_with(tail) || after.len() < head.len() + tail.len() {
        return Err("a byte after the text of mcpServers changed".into());
    }
    Ok(())
}

fn transport(remote: bool, n: usize) -> Transport {
    if remote {
        Transport::Remote {
            url: format!("https://t{n}.example.invalid/mcp"),
        }
    } else {
        Transport::Local {
            command: "ams-fake-tool".into(),
            args: vec![format!("--tool{n}")],
        }
    }
}

fn spec(name: &str, remote: bool) -> McpArtifactSpec {
    McpArtifactSpec {
        name: name.into(),
        transport: transport(remote, 7),
        enabled: None,
    }
}

fn same_model(a: &McpArtifact, b: &McpArtifact) -> bool {
    a.name == b.name
        && a.transport == b.transport
        && a.enabled == b.enabled
        && a.credential_refs == b.credential_refs
        && a.unknown_fields == b.unknown_fields
}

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

fn json_of(bytes: &[u8]) -> serde_json::Value {
    let b = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    serde_json::from_slice(b).unwrap()
}

/// The raw JSON of one user-scope entry.
fn entry_json(bytes: &[u8], name: &str) -> Option<serde_json::Value> {
    json_of(bytes).get("mcpServers")?.get(name).cloned()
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
    assert_eq!(m.final_newline, n.final_newline, "{ctx}: final newline");
}

/// Every top-level member other than `mcpServers` has the same value and the same place.
fn assert_state_same(before: &[u8], after: &[u8], ctx: &str) {
    let (a, b) = (json_of(before), json_of(after));
    let keys = |v: &serde_json::Value| -> Vec<String> {
        v.as_object()
            .unwrap()
            .keys()
            .filter(|k| *k != "mcpServers")
            .cloned()
            .collect()
    };
    assert_eq!(
        keys(&a),
        keys(&b),
        "{ctx}: top-level members or their order"
    );
    for k in keys(&a) {
        assert_eq!(a.get(&k), b.get(&k), "{ctx}: member {k} changed");
    }
}

// ------------------------------------------------------------------------------- the fixtures

fn fx(case: &str) -> String {
    format!("claude-code/mcp/cases/{case}/home/.claude.json")
}

/// Cases on which every operation is proven.
const FIXTURES: [&str; 9] = [
    "valid-layers",
    "unknown-field",
    "binding-diff",
    "bom-prefixed",
    "empty",
    "type-alias-and-expansion",
    "disabled-toggle",
    "local-scope-only",
    "managed-layer",
];

/// Cases that block every write.
const BLOCKED: [&str; 3] = ["duplicate-key", "malformed", "comments-in-json"];

/// TST-41 on one fixture file: no-op identity, every supported change alone, an add.
fn prove_file(d: &Driver, rel: &str) {
    let bytes = common::fixture_bytes(rel);
    assert!(!bytes.is_empty(), "fixture {rel} is missing");
    let arts = d.artifacts(&bytes);
    let ctx = |op: &str, n: &str| format!("{rel} {op} {n}");

    for a in &arts {
        // a plan that sets what the file already holds changes nothing
        let same = d
            .step(
                &bytes,
                Intent::UpdateBinding {
                    pointer: a.pointer.clone(),
                    change: BindingChange {
                        set_enabled: None,
                        set_transport: Some(a.transport.clone()),
                    },
                },
            )
            .unwrap();
        assert!(same.is_none(), "{}", ctx("noop-transport", &a.name));
        // an entry has no enabled flag: "enabled" is the client default and changes nothing
        let on = d
            .step(
                &bytes,
                Intent::UpdateBinding {
                    pointer: a.pointer.clone(),
                    change: BindingChange {
                        set_enabled: Some(true),
                        set_transport: None,
                    },
                },
            )
            .unwrap();
        assert!(on.is_none(), "{}", ctx("noop-enabled", &a.name));

        // render with no change: every change of a real plan set back to its old value renders the same bytes
        for remote in [true, false] {
            let Ok(mut plan) = d.plan(
                &bytes,
                Intent::UpdateBinding {
                    pointer: a.pointer.clone(),
                    change: BindingChange {
                        set_enabled: None,
                        set_transport: Some(transport(remote, 3)),
                    },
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
            let cand = d
                .entry
                .applier
                .as_ref()
                .unwrap()
                .apply(&plan, &d.obs(&bytes))
                .unwrap();
            assert_eq!(
                cand.files[0].bytes,
                bytes,
                "{}",
                ctx("render-no-change", &a.name)
            );
        }

        // disable is not a Claude Code operation: the entry has no disabled field
        assert!(
            d.plan(
                &bytes,
                Intent::DisableBinding {
                    pointer: a.pointer.clone()
                }
            )
            .is_err(),
            "{}",
            ctx("disable", &a.name)
        );

        // every supported change alone
        let ops: Vec<(&str, Intent, &[&str])> = vec![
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
            assert_state_same(&bytes, &next, &c);
            let new = after.iter().find(|b| b.name == a.name);
            if op == "remove" {
                assert!(new.is_none(), "{c}");
            } else {
                let new = new.unwrap_or_else(|| panic!("{c}: entry gone"));
                for f in differing(a, new) {
                    assert!(allowed.contains(&f), "{c}: {f} changed");
                }
                // credential bindings and every unknown member of the entry are untouched
                let (o, n) = (entry_json(&bytes, &a.name), entry_json(&next, &a.name));
                for k in ["env", "headers", "x_ams_unknown_field"] {
                    assert_eq!(
                        o.as_ref().and_then(|v| v.get(k)),
                        n.as_ref().and_then(|v| v.get(k)),
                        "{c}: member {k}"
                    );
                }
                // a second run of the same change adds nothing
                if let Some(again) = d.step(&next, intent).unwrap() {
                    assert_eq!(again, next, "{c}: not idempotent");
                }
            }
        }
    }

    // an add leaves every existing entry and all other state as it is
    for (i, remote) in [true, false].into_iter().enumerate() {
        let name = format!("ams-added-{i}");
        let c = ctx("add", &name);
        let s = spec(&name, remote);
        let next = d
            .step(
                &bytes,
                Intent::AddBinding {
                    artifact: s.clone(),
                },
            )
            .unwrap_or_else(|e| panic!("{c}: {e}"))
            .unwrap_or_else(|| panic!("{c}: no plan"));
        let after = d.artifacts(&next);
        assert_others_same(&arts, &after, &name, &c);
        assert_file_facts(&bytes, &next, &c);
        assert_state_same(&bytes, &next, &c);
        let n = after.iter().find(|b| b.name == name).unwrap();
        assert_eq!(n.transport, s.transport, "{c}");
        assert_eq!(n.enabled, None, "{c}");
    }
}

#[test]
fn tst41_claude_code_user_scope_fixtures() {
    let d = Driver::shipped();
    for case in FIXTURES {
        prove_file(&d, &fx(case));
    }
}

#[test]
fn a_file_the_adapter_cannot_safely_edit_blocks_every_write() {
    let d = Driver::shipped();
    for case in BLOCKED {
        let bytes = common::fixture_bytes(&fx(case));
        assert!(!bytes.is_empty(), "{case}");
        for intent in [
            Intent::AddBinding {
                artifact: spec("ams-x", true),
            },
            Intent::RemoveBinding {
                pointer: NativePointer("mcpServers.dup".into()),
            },
        ] {
            assert!(d.plan(&bytes, intent).is_err(), "{case} must block a write");
        }
    }
}

#[test]
fn unknown_fields_and_the_other_state_survive_textually() {
    let d = Driver::shipped();
    let bytes = common::fixture_bytes(&fx("unknown-field"));
    for intent in [
        Intent::AddBinding {
            artifact: spec("ams-added", true),
        },
        Intent::UpdateBinding {
            pointer: NativePointer("mcpServers.with-extras".into()),
            change: BindingChange {
                set_enabled: None,
                set_transport: Some(transport(true, 9)),
            },
        },
    ] {
        let next = String::from_utf8(d.step(&bytes, intent).unwrap().unwrap()).unwrap();
        for kept in [
            r#""x_ams_unknown_top_level_object": { "kept": true }"#,
            r#""x_ams_unknown_field": "kept""#,
        ] {
            assert!(next.contains(kept), "lost {kept}");
        }
    }
}

#[test]
fn credential_bindings_are_never_edited_even_when_the_transport_changes() {
    let d = Driver::shipped();
    let bytes = common::fixture_bytes(&fx("valid-layers"));
    let before = d.artifacts(&bytes);
    let tool = before.iter().find(|a| a.name == "local-tool").unwrap();
    // a local server with an env binding becomes remote: the env member stays as written
    let next = d
        .step(
            &bytes,
            Intent::UpdateBinding {
                pointer: tool.pointer.clone(),
                change: BindingChange {
                    set_enabled: None,
                    set_transport: Some(transport(true, 1)),
                },
            },
        )
        .unwrap()
        .unwrap();
    let after = d.artifacts(&next);
    let new = after.iter().find(|a| a.name == "local-tool").unwrap();
    assert_eq!(new.credential_refs, tool.credential_refs);
    assert!(
        String::from_utf8(next)
            .unwrap()
            .contains(r#""env": { "AMS_FAKE_LOCAL_TOKEN": "${AMS_FAKE_LOCAL_TOKEN}" }"#)
    );
}

#[test]
fn the_other_layers_are_never_write_targets() {
    let d = Driver::shipped();
    let bytes = common::fixture_bytes(&fx("valid-layers"));
    // the local-scope server of the project key
    // the local scope is a source of its own: the same bytes under its declaration
    let both = ObservationSet {
        sources: vec![
            ObservedSource::present(SourceId(SOURCE.into()), bytes.clone(), sha(&bytes)),
            ObservedSource::present(
                SourceId("claude.mcp.local".into()),
                bytes.clone(),
                sha(&bytes),
            ),
        ],
        env: common::env(),
    };
    let local = d
        .entry
        .reader
        .as_ref()
        .unwrap()
        .read(&both)
        .unwrap()
        .mcp
        .into_iter()
        .find(|m| m.name == "secondary-alias")
        .unwrap();
    assert!(
        local.pointer.0.starts_with("projects."),
        "{}",
        local.pointer.0
    );
    assert_eq!(local.source.0, "claude.mcp.local");
    for intent in [
        Intent::RemoveBinding {
            pointer: local.pointer.clone(),
        },
        Intent::UpdateBinding {
            pointer: local.pointer.clone(),
            change: BindingChange {
                set_enabled: None,
                set_transport: Some(transport(true, 1)),
            },
        },
        Intent::DisableBinding {
            pointer: local.pointer.clone(),
        },
    ] {
        let err = d.plan(&bytes, intent).unwrap_err();
        assert!(
            err.contains("AMS-ADP-009") || err.contains("AMS-ADP-015"),
            "{err}"
        );
    }
    // a write plan against a base that holds no user file at all is refused
    let only_local = ObservationSet {
        sources: vec![ObservedSource::present(
            SourceId("claude.mcp.local".into()),
            bytes.clone(),
            sha(&bytes),
        )],
        env: common::env(),
    };
    let r = d.entry.planner.as_ref().unwrap().plan(&PlanRequest {
        intent: Intent::AddBinding {
            artifact: spec("x", true),
        },
        base: &only_local,
    });
    assert!(r.is_err());
}

#[test]
fn a_disabled_flag_has_no_place_in_the_file() {
    let d = Driver::shipped();
    let bytes = common::fixture_bytes(&fx("valid-layers"));
    let a = d.artifacts(&bytes);
    let p = a[0].pointer.clone();
    for intent in [
        Intent::DisableBinding { pointer: p.clone() },
        Intent::UpdateBinding {
            pointer: p,
            change: BindingChange {
                set_enabled: Some(false),
                set_transport: None,
            },
        },
        Intent::AddBinding {
            artifact: McpArtifactSpec {
                name: "off".into(),
                transport: transport(true, 1),
                enabled: Some(false),
            },
        },
    ] {
        assert!(d.plan(&bytes, intent).is_err());
    }
}

#[test]
fn mixed_line_endings_two_files_and_a_linked_file_block_every_write() {
    let d = Driver::shipped();
    let mixed = b"{\r\n  \"mcpServers\": {\n    \"a\": { \"url\": \"https://h.example.invalid/m\" }\n  }\r\n}\n";
    assert!(
        d.plan(
            mixed,
            Intent::AddBinding {
                artifact: spec("b", true)
            }
        )
        .is_err()
    );

    // both candidate files with different content: an ambiguity, not a choice (TST-39)
    let a = common::fixture_bytes("claude-code/mcp/cases/config-dir-override/home/.claude.json");
    let b = common::fixture_bytes(
        "claude-code/mcp/cases/config-dir-override/claude-config-dir/.claude.json",
    );
    assert_ne!(a, b);
    let both = ObservationSet {
        sources: vec![
            ObservedSource::present(SourceId(SOURCE.into()), a.clone(), sha(&a)),
            ObservedSource::present(SourceId("claude.mcp.config-dir".into()), b.clone(), sha(&b)),
        ],
        env: common::env(),
    };
    for intent in [
        Intent::AddBinding {
            artifact: spec("x", true),
        },
        Intent::RemoveBinding {
            pointer: NativePointer("mcpServers.anything".into()),
        },
    ] {
        let r = d.entry.planner.as_ref().unwrap().plan(&PlanRequest {
            intent,
            base: &both,
        });
        assert!(r.is_err());
    }
    // the same bytes seen through both declarations is one file and stays writable
    let same = ObservationSet {
        sources: vec![
            ObservedSource::present(SourceId(SOURCE.into()), a.clone(), sha(&a)),
            ObservedSource::present(SourceId("claude.mcp.config-dir".into()), a.clone(), sha(&a)),
        ],
        env: common::env(),
    };
    assert!(
        d.entry
            .planner
            .as_ref()
            .unwrap()
            .plan(&PlanRequest {
                intent: Intent::AddBinding {
                    artifact: spec("x", true)
                },
                base: &same
            })
            .is_ok()
    );
    // a linked file is never written through (AMS-D38)
    let mut linked = ObservedSource::present(SourceId(SOURCE.into()), a.clone(), sha(&a));
    linked.linked = true;
    let obs = ObservationSet {
        sources: vec![linked],
        env: common::env(),
    };
    assert!(
        d.entry
            .planner
            .as_ref()
            .unwrap()
            .plan(&PlanRequest {
                intent: Intent::AddBinding {
                    artifact: spec("x", true)
                },
                base: &obs
            })
            .is_err()
    );
}

#[test]
fn no_credential_value_reaches_a_plan_or_an_error() {
    let d = Driver::shipped();
    let bytes = render(&secret_doc());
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
            Intent::UpdateBinding {
                pointer: art.pointer.clone(),
                change: BindingChange {
                    set_enabled: None,
                    set_transport: Some(transport(false, 1)),
                },
            },
        ] {
            let r = d.plan(&bytes, intent);
            assert!(!format!("{r:?}").contains("valueone"));
            let obs = d.obs(&bytes);
            let p = d.entry.planner.as_ref().unwrap().plan(&PlanRequest {
                intent: Intent::RemoveBinding {
                    pointer: art.pointer.clone(),
                },
                base: &obs,
            });
            if let Ok(p) = p {
                let c = d.entry.applier.as_ref().unwrap().apply(&p, &obs);
                assert!(!format!("{:?}", c.as_ref().map(|c| &c.flags)).contains("valueone"));
                assert!(!format!("{p:?}").contains("valueone"));
            }
        }
    }
}

// ----------------------------------------------------------- the hash precondition (AMS-D117)

#[test]
fn a_file_that_changed_between_plan_and_apply_aborts_the_apply() {
    let d = Driver::shipped();
    let bytes = common::fixture_bytes(&fx("valid-layers"));
    let plan = d
        .plan(
            &bytes,
            Intent::AddBinding {
                artifact: spec("ams-added", true),
            },
        )
        .unwrap();
    assert_eq!(plan.preconditions[0].sha256, sha(&bytes));
    assert_eq!(plan.preconditions[0].source.0, SOURCE);
    // the unchanged file applies
    assert!(
        d.entry
            .applier
            .as_ref()
            .unwrap()
            .apply(&plan, &d.obs(&bytes))
            .is_ok()
    );
    // the client rewrote its state file after the plan: one byte of a field outside mcpServers
    let mut other = bytes.clone();
    let i = other
        .windows(7)
        .position(|w| w == b"numStar".as_slice() || w == b"\"theme\"".as_slice())
        .unwrap();
    other[i + 1] ^= 0x01;
    assert_ne!(sha(&other), sha(&bytes));
    let err = d
        .entry
        .applier
        .as_ref()
        .unwrap()
        .apply(&plan, &d.obs(&other))
        .unwrap_err();
    assert_eq!(err.code(), ErrorCode::ExternalChange);
    assert!(err.to_string().contains("AMS-ADP-013"), "{err}");
    // a change inside mcpServers aborts as well
    let mut inside = bytes.clone();
    let (span, _) = servers_span(&bytes);
    inside.insert(span.end - 1, b' ');
    assert!(
        d.entry
            .applier
            .as_ref()
            .unwrap()
            .apply(&plan, &d.obs(&inside))
            .is_err()
    );
}

mod engine {
    //! The same rule through the real engine: the shipped descriptor, the shipped write row and the
    //! engine's own recheck, over the in-memory ports.
    use std::sync::Arc;

    use ams_adapter_api::model::{AdapterId, SurfaceId};
    use ams_core::conflict::CarryNote;
    use ams_core::error::{EngineError, Recovery};
    use ams_core::ops::TargetPath;
    use ams_core::plan::{Request, TargetRef, WarningKind};
    use ams_core::txfakes::FakeSource;
    use ams_registry::Registry;

    use super::*;
    use crate::common::engine::World;

    const PATH: &str = r"C:\Users\test\.claude.json";

    fn world() -> World {
        let reg = Arc::new(
            Registry::new(&[ams_adapter_claude_code::register])
                .map_err(|f| format!("{f:?}"))
                .unwrap(),
        );
        let w = World::with_registry(reg);
        w.rig.discover.declare(
            "claude-code",
            FakeSource {
                source: SourceId(SOURCE.into()),
                path: TargetPath(PATH.into()),
                display: "$HOME/.claude.json".into(),
                scope: ScopeKind::User,
                surfaces: ["claude-code-vscode", "claude-code-cli"]
                    .iter()
                    .map(|s| SurfaceId((*s).into()))
                    .collect(),
                linked: false,
            },
        );
        // the local scope observes the same file, as a real scan does
        w.rig.discover.declare(
            "claude-code",
            FakeSource {
                source: SourceId("claude.mcp.local".into()),
                path: TargetPath(PATH.into()),
                display: "$HOME/.claude.json".into(),
                scope: ScopeKind::RuntimeState,
                surfaces: vec![SurfaceId("claude-code-vscode".into())],
                linked: false,
            },
        );
        w.put(PATH, &common::fixture_bytes(&fx("valid-layers")));
        w
    }

    #[test]
    fn a_raw_edit_cannot_change_anything_outside_mcp_servers() {
        let w = world();
        let original = w.get(PATH);
        let text = String::from_utf8(original.clone()).unwrap();
        // other state, the local scope of a project, and an added top-level member
        for bad in [
            text.replace("\"numStartups\": 3", "\"numStartups\": 4"),
            text.replace("\"allowedTools\": []", "\"allowedTools\": [\"x\"]"),
            text.replace("\"projects\"", "\"x_new\": 1, \"projects\""),
        ] {
            assert_ne!(bad, text);
            let r = Request::RawEdit {
                target: target(),
                bytes: bad.into_bytes(),
            };
            assert!(w.engine.create_plan(r).is_err());
            assert_eq!(w.get(PATH), original, "the file stays untouched");
            assert_eq!(w.rig.spy.count("write"), 0);
        }
        // an edit inside the text of mcpServers still goes through the raw path
        let ok = text.replace(
            "https://one.example.invalid/mcp",
            "https://three.example.invalid/mcp",
        );
        assert_ne!(ok, text);
        w.run(
            &w.engine,
            Request::RawEdit {
                target: target(),
                bytes: ok.into_bytes(),
            },
        )
        .unwrap();
        outside_servers_unchanged(&original, &w.get(PATH)).unwrap();
    }

    fn target() -> TargetRef {
        TargetRef {
            adapter: AdapterId("claude-code".into()),
            surface: SurfaceId("claude-code-vscode".into()),
            source: SourceId(SOURCE.into()),
        }
    }

    fn add() -> Request {
        Request::AddBinding {
            target: target(),
            artifact: spec("ams-added", true),
            on_conflict: None,
            carried: CarryNote::default(),
        }
    }

    #[test]
    fn the_plan_warns_that_the_client_overwrites_the_file_and_the_write_stays_inside_mcp_servers() {
        let w = world();
        let before = w.get(PATH);
        let r = w.review(add());
        assert!(
            r.plan
                .warnings
                .iter()
                .any(|x| x.kind == WarningKind::FieldsNotCarried && x.needs_ack),
            "{:?}",
            r.plan.warnings
        );
        // the plan names the siblings that read the same file
        assert!(
            r.plan
                .warnings
                .iter()
                .any(|x| x.kind == WarningKind::SharedSource
                    && x.subject.contains("claude-code-cli"))
        );
        let report = w.run(&w.engine, add()).unwrap();
        let _ = report;
        let after = w.get(PATH);
        outside_servers_unchanged(&before, &after).unwrap();
        assert_ne!(before, after);
    }

    #[test]
    fn an_edit_after_the_plan_aborts_before_any_write() {
        let w = world();
        let r = w.review(add());
        let edited = {
            let mut b = w.get(PATH);
            b.extend_from_slice(b"\n");
            b
        };
        w.put(PATH, &edited);
        let err = w.apply_review(&r, &mut Vec::new()).unwrap_err();
        assert!(matches!(err.error, EngineError::ExternalChange), "{err}");
        assert_eq!(w.get(PATH), edited, "the external edit is untouched");
        assert_eq!(w.rig.spy.count("write"), 0);
    }

    #[test]
    fn an_edit_at_the_recheck_aborts_with_no_write() {
        let w = world();
        let r = w.review(add());
        let edited = {
            let mut b = w.get(PATH);
            b.extend_from_slice(b"\n\n");
            b
        };
        let disk = w.rig.disk.clone();
        let e2 = edited.clone();
        w.rig.spy.on("fingerprint", 1, move || disk.put(PATH, &e2));
        let err = w.apply_review(&r, &mut Vec::new()).unwrap_err();
        assert!(matches!(err.error, EngineError::ExternalChange), "{err}");
        assert_eq!(err.recovery, Recovery::NotNeeded);
        assert_eq!(w.get(PATH), edited);
        assert_eq!(w.rig.spy.count("write"), 0, "no write was attempted");
    }

    #[test]
    fn an_edit_between_the_recheck_and_the_replace_is_caught_by_the_write_port() {
        let w = world();
        let r = w.review(add());
        let edited = {
            let mut b = w.get(PATH);
            b.extend_from_slice(b"\n\n\n");
            b
        };
        let disk = w.rig.disk.clone();
        let e2 = edited.clone();
        w.rig
            .spy
            .on("write.recheck", 1, move || disk.put(PATH, &e2));
        let err = w.apply_review(&r, &mut Vec::new()).unwrap_err();
        assert!(matches!(err.error, EngineError::ExternalChange), "{err}");
        assert_eq!(w.get(PATH), edited);
    }

    #[test]
    fn disable_and_the_other_layers_are_refused_by_the_engine() {
        let w = world();
        let disable = Request::DisableBinding {
            target: target(),
            name: "collision".into(),
        };
        assert!(w.engine.create_plan(disable).is_err());
        // the local-scope server is not a user-scope entry of the target source
        let rm = Request::RemoveBinding {
            target: target(),
            name: "secondary-alias".into(),
        };
        assert!(w.engine.create_plan(rm).is_err());
        // the local scope as a target of its own is refused by its read-only row
        let local = TargetRef {
            source: SourceId("claude.mcp.local".into()),
            ..target()
        };
        w.rig.discover.declare(
            "claude-code",
            FakeSource {
                source: SourceId("claude.mcp.local".into()),
                path: TargetPath(PATH.into()),
                display: "$HOME/.claude.json".into(),
                scope: ScopeKind::User,
                surfaces: vec![SurfaceId("claude-code-vscode".into())],
                linked: false,
            },
        );
        let rm = Request::RemoveBinding {
            target: local,
            name: "secondary-alias".into(),
        };
        assert!(w.engine.create_plan(rm).is_err());
    }

    #[test]
    fn a_client_version_outside_2_1_341_blocks_the_write() {
        use ams_core::versions::StaticVersions;
        let w = world();
        let authority = ams_core::mode::ModeSwitch::grant_write_after_confirmation();
        let engine = ams_core::engine::Engine::new(w.registry.clone(), w.rig.ports(), &authority)
            .with_versions(Arc::new(StaticVersions::new().with(
                "claude-code",
                "claude-code-vscode",
                "2.1.342",
            )));
        let err = engine.create_plan(add()).unwrap_err();
        assert!(matches!(err, EngineError::VersionUnverified), "{err}");
    }
}

// --------------------------------------------------------------- a copy of the whole file

/// A state file shaped like the real one: an account object, caches with escapes and unicode,
/// feature flags, usage counters, trust decisions per project and the two scopes of servers.
fn large_state_file(servers: &str) -> String {
    let mut s = String::from("{\n  \"numStartups\": 412,\n  \"installMethod\": \"native\",\n");
    s.push_str("  \"oauthAccount\": {\n    \"emailAddress\": \"ams-fake@example.invalid\",\n    \"organizationUuid\": \"00000000-0000-4000-8000-000000000000\",\n    \"displayName\": \"Fake \\u00e9\\\"quoted\\\"\"\n  },\n");
    for i in 0..500 {
        s.push_str(&format!(
            "  \"cachedFlag{i:03}\": {{ \"value\": {}, \"list\": [1, 2.5, -3e2, null, true, \"x\\ny\"], \"note\": \"line {i} \\\\ end\" }},\n",
            i % 2 == 0
        ));
    }
    s.push_str("  \"tipsHistory\": { \"a\": 1, \"b\": 22, \"c\": 333 },\n");
    s.push_str(servers);
    s.push_str("  \"projects\": {\n    \"C:/Users/test/project\": {\n      \"allowedTools\": [],\n      \"disabledMcpServers\": [\"local-tool\"],\n      \"mcpServers\": { \"secondary-alias\": { \"type\": \"http\", \"url\": \"https://shared.example.invalid/mcp\", \"headers\": { \"X-Fake-Header\": \"${AMS_FAKE_TOKEN_A}\" } } },\n      \"hasTrustDialogAccepted\": true\n    }\n  },\n");
    s.push_str("  \"lastReleaseNotesSeen\": \"2.1.341\"\n}\n");
    s
}

const SERVERS: &str = "  \"mcpServers\": {\n    \"collision\": {\n      \"type\": \"http\",\n      \"url\": \"https://one.example.invalid/mcp\",\n      \"headers\": { \"X-Fake-Header\": \"${AMS_FAKE_TOKEN_ONE}\" }\n    },\n    \"local-tool\": {\n      \"type\": \"stdio\",\n      \"command\": \"ams-fake-tool\",\n      \"args\": [\"--mode\", \"read\"],\n      \"env\": { \"AMS_FAKE_LOCAL_TOKEN\": \"${AMS_FAKE_LOCAL_TOKEN}\" },\n      \"x_ams_unknown_field\": { \"kept\": [1, 2] }\n    }\n  },\n";

struct Sandbox(std::path::PathBuf);

impl Sandbox {
    fn new() -> Self {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let p = std::env::temp_dir().join(format!("ams-claude-copy-{}-{t}", std::process::id()));
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Item 5 of the task: the proof on a copy of the whole file. The fixture `valid-layers` (user
/// scope, local scope, unrelated state) and a state file of about 60 KB (the size of the real one on the reference host) are copied into a sandbox
/// under `%TEMP%`; every operation is planned, applied and written to the copy; only the text of
/// `mcpServers` differs afterwards. The sandbox is deleted at the end.
#[test]
fn only_the_text_of_mcp_servers_differs_on_a_copy_of_the_whole_file() {
    let d = Driver::shipped();
    let sb = Sandbox::new();
    let big = large_state_file(SERVERS).into_bytes();
    assert!(big.len() > 50_000, "{}", big.len());
    let sources: Vec<(&str, Vec<u8>)> = vec![
        ("fixture", common::fixture_bytes(&fx("valid-layers"))),
        ("large", big),
    ];
    for (label, original) in sources {
        let copy = sb.0.join(format!("{label}.claude.json"));
        std::fs::write(&copy, &original).unwrap();
        let mut current = original.clone();
        let steps: Vec<Intent> = vec![
            Intent::AddBinding {
                artifact: spec("ams-added", true),
            },
            Intent::UpdateBinding {
                pointer: NativePointer("mcpServers.ams-added".into()),
                change: BindingChange {
                    set_enabled: None,
                    set_transport: Some(transport(false, 2)),
                },
            },
            Intent::AddBinding {
                artifact: spec("ams-second", false),
            },
            Intent::RemoveBinding {
                pointer: NativePointer("mcpServers.ams-added".into()),
            },
            Intent::RemoveBinding {
                pointer: NativePointer("mcpServers.collision".into()),
            },
        ];
        for (n, intent) in steps.into_iter().enumerate() {
            let next = d
                .step(&current, intent)
                .unwrap_or_else(|e| panic!("{label} step {n}: {e}"))
                .unwrap_or_else(|| panic!("{label} step {n}: no change"));
            // the proof reads the copy back from disk, not from memory
            std::fs::write(&copy, &next).unwrap();
            let on_disk = std::fs::read(&copy).unwrap();
            outside_servers_unchanged(&original, &on_disk)
                .unwrap_or_else(|e| panic!("{label} step {n}: {e}"));
            assert_state_same(&original, &on_disk, &format!("{label} step {n}"));
            // the per-project layer is byte for byte the original
            let (a, b) = (json_of(&original), json_of(&on_disk));
            assert_eq!(a.get("projects"), b.get("projects"), "{label} step {n}");
            current = on_disk;
        }
        // the text outside mcpServers is identical to the original, by byte count as well
        let (o_span, _) = servers_span(&original);
        let (c_span, _) = servers_span(&current);
        assert_eq!(original[..o_span.start], current[..c_span.start], "{label}");
        assert_eq!(original[o_span.end..], current[c_span.end..], "{label}");
    }
}

#[test]
fn a_file_without_the_servers_member_gets_only_that_member() {
    let d = Driver::shipped();
    let original = large_state_file("").into_bytes();
    assert!(!servers_span(&original).1);
    let next = d
        .step(
            &original,
            Intent::AddBinding {
                artifact: spec("ams-added", true),
            },
        )
        .unwrap()
        .unwrap();
    assert_state_same(&original, &next, "absent member");
    let (span, present) = servers_span(&next);
    assert!(present);
    // everything but the inserted member is the original text
    let inserted = &next[span.start..span.end];
    assert!(inserted.starts_with(b"{"));
    let rest = [&next[..span.start], &next[span.end..]].concat();
    assert!(rest.len() > original.len());
}

// --------------------------------------------------------------------- generated documents

#[derive(Clone, Debug)]
struct Srv {
    name: String,
    remote: bool,
    ty: u8,
    env: bool,
    headers: bool,
    unknown: bool,
}

#[derive(Clone, Debug)]
struct Doc {
    servers: Vec<Srv>,
    member: u8, // 0 absent, 1 before the state, 2 in the middle, 3 last
    local: bool,
    crlf: bool,
    final_newline: bool,
    bom: bool,
    indent4: bool,
}

#[derive(Clone, Debug)]
enum Op {
    Add { remote: bool },
    Remove(usize),
    SetTransport(usize, bool),
    Disable(usize),
    Enable(usize),
}

fn srv() -> impl Strategy<Value = Srv> {
    (
        "[a-z]{1,6}",
        any::<bool>(),
        0u8..3,
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
    )
        .prop_map(|(name, remote, ty, env, headers, unknown)| Srv {
            name,
            remote,
            ty,
            env,
            headers,
            unknown,
        })
}

fn doc() -> impl Strategy<Value = Doc> {
    (
        proptest::collection::vec(srv(), 0..4),
        0u8..4,
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
    )
        .prop_map(
            |(mut servers, member, local, crlf, final_newline, bom, indent4)| {
                let mut seen = std::collections::BTreeSet::new();
                servers.retain(|s| seen.insert(s.name.clone()));
                Doc {
                    servers,
                    member,
                    local,
                    crlf,
                    final_newline,
                    bom,
                    indent4,
                }
            },
        )
}

fn ops() -> impl Strategy<Value = Vec<Op>> {
    proptest::collection::vec(
        prop_oneof![
            any::<bool>().prop_map(|remote| Op::Add { remote }),
            (0usize..8).prop_map(Op::Remove),
            (0usize..8, any::<bool>()).prop_map(|(i, r)| Op::SetTransport(i, r)),
            (0usize..8).prop_map(Op::Disable),
            (0usize..8).prop_map(Op::Enable),
        ],
        1..6,
    )
}

fn render(d: &Doc) -> Vec<u8> {
    let ind = if d.indent4 { "    " } else { "  " };
    let state_a = format!(
        "{ind}\"numStartups\": 3,\n{ind}\"oauthAccount\": {{ \"emailAddress\": \"ams-fake@example.invalid\" }},\n{ind}\"cachedFlag\": {{ \"list\": [1, 2.5, null, true, \"x\\ny\"] }}"
    );
    let state_b = format!(
        "{ind}\"tipsHistory\": {{ \"a\": 1 }},\n{ind}\"lastReleaseNotesSeen\": \"2.1.341\""
    );
    let local = if d.local {
        format!(
            "{ind}\"projects\": {{ \"C:/Users/test/p\": {{ \"allowedTools\": [], \"disabledMcpServers\": [\"a\"], \"mcpServers\": {{ \"loc\": {{ \"type\": \"http\", \"url\": \"https://l.example.invalid/m\" }} }} }} }}"
        )
    } else {
        format!("{ind}\"projects\": {{}}")
    };
    let mut servers = String::new();
    {
        let n = d.servers.len();
        servers.push_str(&format!("{ind}\"mcpServers\": {{"));
        if n == 0 {
            servers.push('}');
        } else {
            servers.push('\n');
        }
        for (i, s) in d.servers.iter().enumerate() {
            let mut m: Vec<String> = Vec::new();
            let ty = ["http", "sse", "streamable-http"][usize::from(s.ty)];
            if s.remote {
                m.push(format!("\"type\": \"{ty}\""));
                m.push("\"url\": \"${AMS_FAKE_BASE:-https://h.example.invalid}/mcp\"".into());
            } else {
                m.push("\"type\": \"stdio\"".into());
                m.push("\"command\": \"npx\"".into());
                m.push("\"args\": [\"-y\", \"pkg\"]".into());
            }
            if s.headers {
                m.push("\"headers\": { \"Authorization\": \"Bearer ${AMS_FAKE_KEY}\" }".into());
            }
            if s.env {
                m.push("\"env\": { \"KEY_A\": \"valueone\" }".into());
            }
            if s.unknown {
                m.push("\"x_ams_unknown_field\": { \"kept\": [1, 2] }".into());
            }
            servers.push_str(&format!("{ind}{ind}\"{}\": {{\n", s.name));
            let k = m.len();
            for (j, mem) in m.iter().enumerate() {
                let comma = if j + 1 < k { "," } else { "" };
                servers.push_str(&format!("{ind}{ind}{ind}{mem}{comma}\n"));
            }
            let comma = if i + 1 < n { "," } else { "" };
            servers.push_str(&format!("{ind}{ind}}}{comma}\n"));
        }
        if n > 0 {
            servers.push_str(&format!("{ind}}}"));
        }
    }
    let members: Vec<String> = match d.member {
        0 => vec![state_a, local, state_b],
        1 => vec![servers, state_a, local, state_b],
        2 => vec![state_a, servers, local, state_b],
        _ => vec![state_a, local, state_b, servers],
    };
    let text = format!("{{\n{}\n}}\n", members.join(",\n"));
    let mut t = if d.crlf {
        text.replace('\n', "\r\n")
    } else {
        text
    };
    if !d.final_newline {
        while t.ends_with('\n') || t.ends_with('\r') {
            t.pop();
        }
    }
    let mut out = if d.bom {
        vec![0xEF, 0xBB, 0xBF]
    } else {
        Vec::new()
    };
    out.extend_from_slice(t.as_bytes());
    out
}

fn secret_doc() -> Doc {
    Doc {
        servers: vec![Srv {
            name: "s".into(),
            remote: false,
            ty: 0,
            env: true,
            headers: true,
            unknown: true,
        }],
        member: 2,
        local: true,
        crlf: false,
        final_newline: true,
        bom: false,
        indent4: false,
    }
}

/// Runs a script of edits and checks every property after every step.
fn check(d: &Driver, mut bytes: Vec<u8>, script: &[Op]) -> Result<(), TestCaseError> {
    let mut fresh = 0usize;
    for op in script {
        let before = d.artifacts(&bytes);
        let before_meta = detect(&bytes);
        let pick = |i: usize| before.get(i % before.len().max(1)).cloned();
        let (intent, target): (Intent, Option<String>) = match op {
            Op::Add { remote } => {
                fresh += 1;
                let name = format!("added{fresh}");
                (
                    Intent::AddBinding {
                        artifact: McpArtifactSpec {
                            name: name.clone(),
                            transport: transport(*remote, fresh),
                            enabled: None,
                        },
                    },
                    Some(name),
                )
            }
            Op::Remove(i) => match pick(*i) {
                Some(a) => (
                    Intent::RemoveBinding {
                        pointer: a.pointer.clone(),
                    },
                    Some(a.name),
                ),
                None => continue,
            },
            Op::SetTransport(i, remote) => match pick(*i) {
                Some(a) => {
                    fresh += 1;
                    (
                        Intent::UpdateBinding {
                            pointer: a.pointer.clone(),
                            change: BindingChange {
                                set_enabled: None,
                                set_transport: Some(transport(*remote, fresh)),
                            },
                        },
                        Some(a.name),
                    )
                }
                None => continue,
            },
            Op::Disable(i) => {
                if let Some(a) = pick(*i) {
                    // there is no disabled field: the write is refused and nothing changes
                    let refused = d
                        .plan(
                            &bytes,
                            Intent::DisableBinding {
                                pointer: a.pointer.clone(),
                            },
                        )
                        .is_err();
                    prop_assert!(refused);
                }
                continue;
            }
            Op::Enable(i) => {
                if let Some(a) = pick(*i) {
                    let r = d
                        .step(
                            &bytes,
                            Intent::UpdateBinding {
                                pointer: a.pointer.clone(),
                                change: BindingChange {
                                    set_enabled: Some(true),
                                    set_transport: None,
                                },
                            },
                        )
                        .map_err(TestCaseError::fail)?;
                    prop_assert!(r.is_none(), "enabling an entry changed the file");
                }
                continue;
            }
        };
        let Some(next) = d
            .step(&bytes, intent.clone())
            .map_err(TestCaseError::fail)?
        else {
            continue;
        };
        let target = target.unwrap_or_default();
        let after = d.artifacts(&next);
        for a in before.iter().filter(|a| a.name != target) {
            let b = after.iter().find(|b| b.name == a.name);
            prop_assert!(
                b.is_some_and(|b| same_model(a, b)),
                "entry {} changed: {a:?} -> {b:?}",
                a.name
            );
            // the raw entry (credential bindings, unknown members, `type` spelling) is untouched
            prop_assert_eq!(entry_json(&bytes, &a.name), entry_json(&next, &a.name));
        }
        for b in after.iter().filter(|b| b.name != target) {
            prop_assert!(
                before.iter().any(|a| a.name == b.name),
                "entry {} appeared",
                b.name
            );
        }
        let old = before.iter().find(|a| a.name == target);
        let new = after.iter().find(|a| a.name == target);
        match &intent {
            Intent::AddBinding { artifact } => {
                prop_assert_eq!(&new.expect("added entry").transport, &artifact.transport);
                prop_assert!(old.is_none());
            }
            Intent::RemoveBinding { .. } => prop_assert!(new.is_none()),
            Intent::UpdateBinding { change, .. } => {
                let n = new.expect("kept");
                if let Some(t) = &change.set_transport {
                    prop_assert_eq!(&n.transport, t);
                }
            }
            Intent::DisableBinding { .. } => prop_assert!(false, "disable cannot succeed"),
        }
        if let (Some(o), Some(n)) = (old, new) {
            prop_assert_eq!(
                &o.credential_refs,
                &n.credential_refs,
                "credential bindings"
            );
            prop_assert_eq!(&o.unknown_fields, &n.unknown_fields, "unknown fields");
            // the members the edit does not name stay in the raw entry
            let (oj, nj) = (
                entry_json(&bytes, &o.name).unwrap(),
                entry_json(&next, &n.name).unwrap(),
            );
            for k in ["env", "headers", "x_ams_unknown_field"] {
                prop_assert_eq!(oj.get(k), nj.get(k), "member {}", k);
            }
        }
        // the state file around the servers, the byte-order mark and the line endings
        let m = detect(&next);
        prop_assert_eq!(m.bom, before_meta.bom);
        prop_assert!(!m.eol_mixed(), "mixed line endings after an edit");
        if before_meta.crlf + before_meta.lf > 0 && m.crlf + m.lf > 0 {
            prop_assert_eq!(m.crlf_dominant(), before_meta.crlf_dominant());
        }
        prop_assert_eq!(m.final_newline, before_meta.final_newline);
        let (a, b) = (json_of(&bytes), json_of(&next));
        for k in a.as_object().unwrap().keys().filter(|k| *k != "mcpServers") {
            prop_assert_eq!(a.get(k), b.get(k), "member {} changed", k);
        }
        // repeating the same edit changes nothing more
        match &intent {
            Intent::AddBinding { .. } | Intent::RemoveBinding { .. } => {
                prop_assert!(
                    d.step(&next, intent.clone())
                        .map_err(TestCaseError::fail)?
                        .is_none()
                );
            }
            _ => {
                if let Some(again) = d.step(&next, intent.clone()).map_err(TestCaseError::fail)? {
                    prop_assert_eq!(again, next.clone(), "a repeated edit changed the file");
                }
            }
        }
        bytes = next;
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 10_000, .. ProptestConfig::default() })]

    #[test]
    fn tst41_claude_code_user_scope_random_edits(d in doc(), script in ops()) {
        check(&Driver::shipped(), render(&d), &script)?;
    }
}

// ----------------------------------------------------------------- the declared rows (INV-7)

fn write_rows(e: &AdapterEntry) -> Vec<&ams_adapter_api::capability::CapabilityRow> {
    e.descriptor
        .rows
        .iter()
        .filter(|r| r.write.is_some())
        .collect()
}

#[test]
fn exactly_one_row_declares_a_write_and_it_is_verified_for_2_1_341_only() {
    let e = ams_adapter_claude_code::register();
    assert!(ams_registry::validate(&e).is_empty());
    let rows = write_rows(&e);
    assert_eq!(rows.len(), 1);
    let r = rows[0];
    assert_eq!(r.surface.0, "claude-code-vscode");
    assert_eq!(r.artifact, ArtifactKind::McpServer);
    assert_eq!(r.scope, ScopeKind::User);
    assert_eq!(r.source.0, SOURCE);
    assert_eq!(r.maturity, Maturity::Verified);
    assert_eq!(r.read, Support::Supported);
    assert_eq!(r.read_confidence, Confidence::Verified);
    let w = r.write.as_ref().unwrap();
    assert_eq!(w.schema_confidence, Confidence::Verified);
    assert!(
        w.preservation.unknown_fields
            && w.preservation.credential_bindings
            && w.preservation.comments
    );
    assert_eq!(w.proof_tests, ["TST-41"]);
    // only what TST-41 proves: no disable (no disabled field); the whole-file restore is engine-gated (AMS-D128)
    assert_eq!(
        w.operations,
        [
            Operation::AddBinding,
            Operation::UpdateBinding,
            Operation::RemoveBinding,
            Operation::RestoreSnapshot
        ]
    );
    let range = w.verified_client_range.as_ref().unwrap();
    assert_eq!((range.min.as_str(), range.max.as_str()), (VERSION, VERSION));
}

#[test]
fn every_other_row_is_read_only_and_instructions_never_write() {
    let e = ams_adapter_claude_code::register();
    for r in &e.descriptor.rows {
        if r.artifact == ArtifactKind::Instruction {
            assert!(r.write.is_none(), "INV-8: {}", r.surface.0);
            assert_eq!(r.read, Support::ReadOnly);
        }
        if r.surface.0 != "claude-code-vscode" {
            // AMS-D27 and AMS-D115: no install, no verified read, no write
            assert!(r.write.is_none(), "{}", r.surface.0);
            assert_eq!(r.read_confidence, Confidence::Unverified, "{}", r.surface.0);
        }
        if r.scope != ScopeKind::User {
            assert!(r.write.is_none() && r.read == Support::ReadOnly);
        }
    }
    // the sibling surfaces read the same file and are named by the plan note
    let reg = ams_registry::Registry::new(&[ams_adapter_claude_code::register]).unwrap();
    let note = ams_registry::compat::shared_source_note(
        &reg,
        &ams_adapter_api::model::AdapterId("claude-code".into()),
        &SourceId(SOURCE.into()),
        &ams_adapter_api::model::SurfaceId("claude-code-vscode".into()),
    )
    .unwrap();
    for s in [
        "claude-code-cli",
        "claude-code-jetbrains",
        "claude-code-desktop",
    ] {
        assert!(note.contains(s), "{note}");
    }
}

#[test]
fn a_version_outside_the_verified_range_reports_version_unverified_and_blocks_the_write() {
    use ams_registry::range::{RangeStatus, client_range_status};
    let reg = ams_registry::Registry::new(&[ams_adapter_claude_code::register]).unwrap();
    let row = match reg.lookup(
        &ams_adapter_api::model::SurfaceId("claude-code-vscode".into()),
        ArtifactKind::McpServer,
        ScopeKind::User,
    ) {
        ams_adapter_api::capability::Lookup::Known(r) => r,
        ams_adapter_api::capability::Lookup::Unknown => panic!("no row"),
    };
    assert_eq!(client_range_status(row, Some(VERSION)), RangeStatus::Inside);
    // a build suffix keeps the numeric part (an extension folder is `2.1.341-win32-x64`)
    assert_eq!(
        client_range_status(row, Some("2.1.341-win32-x64")),
        RangeStatus::Inside
    );
    for v in ["2.1.342", "2.1.340", "2.1.301", "2.2.0", "3.0.0"] {
        let s = client_range_status(row, Some(v));
        assert_eq!(s, RangeStatus::Outside, "{v}");
        assert!(s.blocks_write());
    }
    for v in [None, Some(""), Some("not a version")] {
        let s = client_range_status(row, v);
        assert_eq!(s, RangeStatus::Unknown);
        assert!(s.blocks_write());
    }
    // a sibling row has no write table: nothing to write
    let sib = match reg.lookup(
        &ams_adapter_api::model::SurfaceId("claude-code-cli".into()),
        ArtifactKind::McpServer,
        ScopeKind::User,
    ) {
        ams_adapter_api::capability::Lookup::Known(r) => r,
        ams_adapter_api::capability::Lookup::Unknown => panic!("no row"),
    };
    assert_eq!(
        client_range_status(sib, Some(VERSION)),
        RangeStatus::NoWrite
    );
}

// ---------------------------------------------------------------------- the skill folder row

fn may_create(w: &SkillWriteDecl, rel: &str) -> bool {
    if rel.is_empty()
        || rel.starts_with('/')
        || rel.contains('\\')
        || rel
            .split('/')
            .any(|s| s == ".." || s.is_empty() || s == ".")
    {
        return false;
    }
    let Some((name, rest)) = rel.split_once('/') else {
        return false;
    };
    w.may_create.iter().any(|p| {
        let Some(tail) = p.strip_prefix("<name>/") else {
            return false;
        };
        if tail == "**" {
            !name.is_empty()
        } else {
            tail == rest
        }
    })
}

fn root_obs(source: &str, files: &[(String, Vec<u8>)]) -> ObservationSet {
    let mut sources = vec![ObservedSource::present(
        SourceId(source.into()),
        Vec::new(),
        sha(&[]),
    )];
    for (rel, bytes) in files {
        let mut o = ObservedSource::present(SourceId(source.into()), bytes.clone(), sha(bytes));
        o.entry = rel.clone();
        sources.push(o);
    }
    ObservationSet {
        sources,
        env: common::env(),
    }
}

fn skill_md(name: &str, description: &str) -> Vec<u8> {
    format!("---\nname: {name}\ndescription: {description}\n---\n\n# {name}\n").into_bytes()
}

fn skill_decl(e: &AdapterEntry, surface: &str) -> SkillWriteDecl {
    e.descriptor
        .skill_writes
        .iter()
        .find(|w| w.surface.0 == surface)
        .cloned()
        .unwrap()
}

#[test]
fn the_skill_declaration_is_verified_for_the_vscode_surface_only() {
    let e = ams_adapter_claude_code::register();
    for row in e
        .descriptor
        .rows
        .iter()
        .filter(|r| r.artifact == ArtifactKind::Skill)
    {
        let n = e
            .descriptor
            .skill_writes
            .iter()
            .filter(|w| w.surface == row.surface && w.source == row.source)
            .count();
        assert_eq!(n, 1, "{}", row.surface.0);
    }
    for w in &e.descriptor.skill_writes {
        assert_eq!(w.source.0, "claude.skills");
        assert_eq!(w.manifest, "SKILL.md");
        if w.surface.0 == "claude-code-vscode" {
            assert!(w.verified);
            let r = w.verified_client_range.as_ref().unwrap();
            assert_eq!((r.min.as_str(), r.max.as_str()), (VERSION, VERSION));
            assert_eq!(w.proof_tests, ["TST-41"]);
        } else {
            assert!(!w.verified, "{}", w.surface.0);
            assert!(w.proof_tests.is_empty());
            assert!(w.unverified_reason.as_deref().is_some_and(|t| t.len() > 20));
        }
    }
}

#[test]
fn the_skill_layout_is_proven_on_the_fixture_and_on_a_generated_skill() {
    let e = ams_adapter_claude_code::register();
    let w = skill_decl(&e, "claude-code-vscode");
    let reader = e.reader.as_ref().unwrap();
    let root = "home/.claude/skills/";
    // 1. the fixture skill sits where the declaration says, and reads back
    let files = common::fixtures::case_files("claude-code", "skill", "valid");
    let manifests: Vec<(String, Vec<u8>)> = files
        .iter()
        .filter_map(|(p, b)| {
            p.strip_prefix(root)
                .filter(|rel| rel.ends_with("/SKILL.md"))
                .map(|rel| (rel.to_owned(), b.clone()))
        })
        .collect();
    assert_eq!(manifests.len(), 1);
    let out = reader.read(&root_obs("claude.skills", &manifests)).unwrap();
    assert_eq!(out.skills.len(), 1);
    assert_eq!(out.skills[0].state, ParseState::Valid);
    assert_eq!(Some(&out.skills[0].dir_name), out.skills[0].name.as_ref());
    for (p, _) in &files {
        if let Some(rel) = p.strip_prefix(root) {
            assert!(
                may_create(&w, rel),
                "fixture file {rel} is outside may_create"
            );
        }
    }
    // 2. nothing outside the declaration is creatable
    for c in [
        "SKILL.md",
        "../x/SKILL.md",
        "/abs/SKILL.md",
        "a\\b/SKILL.md",
        "a//SKILL.md",
        "./a/SKILL.md",
        "a/../../b",
    ] {
        assert!(!may_create(&w, c), "{c}");
    }
    // 3. a folder and manifest name that differ is a read finding, so the writer must refuse it
    let bad = reader
        .read(&root_obs(
            "claude.skills",
            &[("other-dir/SKILL.md".into(), skill_md("ams-generated", "d"))],
        ))
        .unwrap();
    assert!(!bad.skills[0].notes.is_empty());
}

fn skill_name() -> impl Strategy<Value = String> {
    "[a-z][a-z0-9]{0,10}(-[a-z0-9]{1,5}){0,3}"
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 10_000, .. ProptestConfig::default() })]

    #[test]
    fn tst41_claude_code_skill_folder_random_skills(
        name in skill_name(),
        description in "[A-Za-z][A-Za-z0-9 ,.]{0,60}",
        extra in proptest::collection::vec("[a-z]{1,6}(/[a-z]{1,6}){0,2}\\.(md|sh|txt)", 0..4),
    ) {
        let e = ams_adapter_claude_code::register();
        let w = skill_decl(&e, "claude-code-vscode");
        let reader = e.reader.as_ref().unwrap();
        let manifest = format!("{name}/{}", w.manifest);
        prop_assert!(may_create(&w, &manifest));
        for x in &extra {
            prop_assert!(may_create(&w, &format!("{name}/{x}")), "{x}");
        }
        let out = reader
            .read(&root_obs("claude.skills", &[(manifest, skill_md(&name, &description))]))
            .unwrap();
        prop_assert_eq!(out.skills.len(), 1);
        prop_assert_eq!(out.skills[0].name.as_deref(), Some(name.as_str()));
        prop_assert_eq!(&out.skills[0].dir_name, &name);
        prop_assert_eq!(out.skills[0].state, ParseState::Valid);
        prop_assert!(out.skills[0].notes.is_empty(), "{:?}", out.skills[0].notes);
        // a path outside the declaration is never creatable
        let up = format!("{name}/../x");
        let out_of_root = format!("../{name}/SKILL.md");
        prop_assert!(!may_create(&w, &up));
        prop_assert!(!may_create(&w, &out_of_root));
    }
}

// ------------------------------------------------------------------------------ the siblings

#[test]
fn the_instruction_rows_are_read_only_and_the_state_outside_files_is_not_read() {
    let e = ams_adapter_claude_code::register();
    // per-rule and per-skill toggles are client state; no source names a store for them (AMS-D119)
    for s in &e.descriptor.sources {
        assert!(
            !s.template.to_ascii_lowercase().contains("settings.json"),
            "{}",
            s.template
        );
    }
    assert!(
        e.descriptor
            .rows
            .iter()
            .any(|r| r.artifact == ArtifactKind::Instruction)
    );
}
