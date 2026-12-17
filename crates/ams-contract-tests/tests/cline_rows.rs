//! TST-41 for the Cline rows (extension 4.1.30, AMS-D115, AMS-D118, AMS-D40, INV-6, INV-7): the
//! current-location MCP write row, on the fixtures of `fixtures/clients/cline` (read only) and on
//! generated documents. The skill rows stay unverified and the instruction rows read-only.
//!
//! Per MCP operation (add, update, disable, remove): render with no change and expect no byte
//! difference; apply each supported change and expect only that field to differ; unknown fields,
//! the other members of the file and credential bindings survive; 10,000 random edit scripts. The
//! file may also hold state beside the servers, so every candidate must leave every byte outside
//! the text of `mcpServers` unchanged, and the plan must carry the file-hash precondition and the
//! plan warning. The rows are the ones `register()` returns, never a test table.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::ops::Range;

use ams_adapter_api::AdapterEntry;
use ams_adapter_api::capability::{Confidence, Maturity, Operation, Support};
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

const SOURCE: &str = "cline.mcp";
const VERSION: &str = "4.1.30";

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
            entry: ams_adapter_cline::register(),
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

    /// The servers of the current source, in file order.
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
    /// rule that every byte outside the text of `mcpServers` is unchanged.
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
                && w.subject.as_ref().map(|s| s.as_str()) == Some("client-saves-file")
        }) {
            return Err("the plan carries no client-saves-file warning".into());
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

/// The candidate equals the original everywhere except inside the text of `mcpServers` (or, when
/// the member is new, at the one place the member is inserted).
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

fn update(a: &McpArtifact, t: Option<Transport>, enabled: Option<bool>) -> Intent {
    Intent::UpdateBinding {
        pointer: a.pointer.clone(),
        change: BindingChange {
            set_enabled: enabled,
            set_transport: t,
        },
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

/// The raw JSON of one entry of the current source.
fn entry_json(bytes: &[u8], name: &str) -> Option<serde_json::Value> {
    json_of(bytes).get("mcpServers")?.get(name).cloned()
}

/// The members of an entry an edit of the transport or of the flag must never touch: the
/// credential maps and every unknown member of the entry and of its transport.
fn untouched(entry: &serde_json::Value) -> Vec<(&'static str, Option<serde_json::Value>)> {
    let t = entry.get("transport");
    vec![
        ("transport.env", t.and_then(|t| t.get("env")).cloned()),
        (
            "transport.headers",
            t.and_then(|t| t.get("headers")).cloned(),
        ),
        (
            "transport.unknown",
            t.and_then(|t| t.get("x_ams_unknown_transport_field"))
                .cloned(),
        ),
        ("unknown", entry.get("x_ams_unknown_field").cloned()),
    ]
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
    format!("cline/mcp/cases/{case}/home/.cline/data/settings/cline_mcp_settings.json")
}

/// Cases on which every operation is proven: the files of the current location.
fn fixtures() -> Vec<String> {
    let mut v: Vec<String> = [
        "valid-layers",
        "unknown-field",
        "binding-diff",
        "bom-prefixed",
        "empty",
        "leftover-temp-files",
    ]
    .iter()
    .map(|c| fx(c))
    .collect();
    v.push(
        "cline/mcp/cases/cline-dir-override/cline-dir/data/settings/cline_mcp_settings.json".into(),
    );
    v
}

/// Cases that block every write.
fn blocked() -> Vec<String> {
    let mut v: Vec<String> = ["duplicate-key", "malformed", "comments-in-json"]
        .iter()
        .map(|c| fx(c))
        .collect();
    // the older flat shape as the current file: the extension is not shown to read it (AMS-D118)
    v.push("cline/mcp/cases/older-flat-shape/home/AppData/Roaming/Code/User/globalStorage/saoudrizwan.claude-dev/settings/cline_mcp_settings.json".into());
    v
}

/// TST-41 on one fixture file: no-op identity, every supported change alone, an add.
fn prove_file(d: &Driver, rel: &str) {
    let bytes = common::fixture_bytes(rel);
    assert!(!bytes.is_empty(), "fixture {rel} is missing");
    let arts = d.artifacts(&bytes);
    let ctx = |op: &str, n: &str| format!("{rel} {op} {n}");

    for a in &arts {
        // a plan that sets what the file already holds changes nothing
        let same = d
            .step(&bytes, update(a, Some(a.transport.clone()), None))
            .unwrap();
        assert!(same.is_none(), "{}", ctx("noop-transport", &a.name));
        if let Some(e) = a.enabled {
            let same = d.step(&bytes, update(a, None, Some(e))).unwrap();
            assert!(same.is_none(), "{}", ctx("noop-enabled", &a.name));
        }

        // render with no change: every change of a real plan set back to its old value renders the same bytes
        for remote in [true, false] {
            let Ok(mut plan) = d.plan(&bytes, update(a, Some(transport(remote, 3)), None)) else {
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

        // every supported change alone
        let ops: Vec<(&str, Intent, &[&str])> = vec![
            (
                "to-local",
                update(a, Some(transport(false, 5)), None),
                &["transport"],
            ),
            (
                "to-remote",
                update(a, Some(transport(true, 6)), None),
                &["transport"],
            ),
            (
                "disable",
                Intent::DisableBinding {
                    pointer: a.pointer.clone(),
                },
                &["enabled"],
            ),
            ("enable", update(a, None, Some(true)), &["enabled"]),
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
                match op {
                    "disable" => assert_eq!(new.enabled, Some(false), "{c}"),
                    "enable" => assert_eq!(new.enabled, Some(true), "{c}"),
                    _ => {}
                }
                // credential bindings and every unknown member of the entry are untouched
                let (o, n) = (entry_json(&bytes, &a.name), entry_json(&next, &a.name));
                for ((k, ov), (_, nv)) in untouched(o.as_ref().unwrap())
                    .into_iter()
                    .zip(untouched(n.as_ref().unwrap()))
                {
                    assert_eq!(ov, nv, "{c}: member {k}");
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
        // a new entry names its transport type
        let e = entry_json(&next, &name).unwrap();
        let ty = e["transport"]["type"].as_str().unwrap().to_owned();
        assert_eq!(ty, if remote { "streamableHttp" } else { "stdio" }, "{c}");
    }
    // an add that starts switched off writes the flag before the transport
    let off = McpArtifactSpec {
        enabled: Some(false),
        ..spec("ams-off", true)
    };
    let next = d
        .step(&bytes, Intent::AddBinding { artifact: off })
        .unwrap()
        .unwrap();
    let n = d
        .artifacts(&next)
        .into_iter()
        .find(|b| b.name == "ams-off")
        .unwrap();
    assert_eq!(n.enabled, Some(false), "{rel}");
    let text = String::from_utf8_lossy(&next).into_owned();
    let at = text.find("\"ams-off\"").unwrap();
    assert!(
        text[at..].find("\"disabled\"") < text[at..].find("\"transport\""),
        "{rel}"
    );
}

#[test]
fn tst41_cline_current_location_fixtures() {
    let d = Driver::shipped();
    for rel in fixtures() {
        prove_file(&d, &rel);
    }
}

#[test]
fn a_file_the_adapter_cannot_safely_edit_blocks_every_write() {
    let d = Driver::shipped();
    for rel in blocked() {
        let bytes = common::fixture_bytes(&rel);
        assert!(!bytes.is_empty(), "{rel}");
        for intent in [
            Intent::AddBinding {
                artifact: spec("ams-x", true),
            },
            Intent::RemoveBinding {
                pointer: NativePointer("mcpServers.dup".into()),
            },
            Intent::RemoveBinding {
                pointer: NativePointer("mcpServers.flat-tool".into()),
            },
            Intent::DisableBinding {
                pointer: NativePointer("mcpServers.flat-tool".into()),
            },
        ] {
            assert!(d.plan(&bytes, intent).is_err(), "{rel} must block a write");
        }
    }
}

#[test]
fn unknown_fields_and_the_other_state_survive_textually() {
    let d = Driver::shipped();
    let bytes = common::fixture_bytes(&fx("unknown-field"));
    let with_extras = d.artifacts(&bytes).remove(0);
    for intent in [
        Intent::AddBinding {
            artifact: spec("ams-added", true),
        },
        update(&with_extras, Some(transport(true, 9)), None),
        update(&with_extras, None, Some(true)),
        Intent::RemoveBinding {
            pointer: NativePointer("mcpServers.ams-none".into()),
        },
    ] {
        let Some(next) = d.step(&bytes, intent).unwrap() else {
            continue;
        };
        let next = String::from_utf8(next).unwrap();
        for kept in [
            r#""x_ams_unknown_top_level_object": { "kept": true }"#,
            r#""x_ams_unknown_field": "kept""#,
        ] {
            assert!(next.contains(kept), "lost {kept}");
        }
    }
    // the unknown member of the transport stays when the transport itself is replaced
    let next = d
        .step(&bytes, update(&with_extras, Some(transport(true, 9)), None))
        .unwrap()
        .unwrap();
    let e = entry_json(&next, "with-extras").unwrap();
    assert_eq!(e["transport"]["x_ams_unknown_transport_field"], "kept");
    assert_eq!(e["transport"]["url"], "https://t9.example.invalid/mcp");
    assert_eq!(e["transport"]["type"], "streamableHttp");
    assert_eq!(
        e["disabled"], true,
        "the flag is not part of a transport edit"
    );
}

#[test]
fn credential_bindings_are_never_edited_even_when_the_transport_changes() {
    let d = Driver::shipped();
    let bytes = common::fixture_bytes(&fx("valid-layers"));
    let before = d.artifacts(&bytes);
    let tool = before.iter().find(|a| a.name == "local-tool").unwrap();
    // a local server with an env binding becomes remote: the env member stays as written
    let next = d
        .step(&bytes, update(tool, Some(transport(true, 1)), None))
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
    // and a remote server with a header binding keeps it through a disable
    let coll = before.iter().find(|a| a.name == "collision").unwrap();
    let off = d
        .step(
            &bytes,
            Intent::DisableBinding {
                pointer: coll.pointer.clone(),
            },
        )
        .unwrap()
        .unwrap();
    let text = String::from_utf8(off).unwrap();
    assert!(text.contains(r#""headers": { "X-Fake-Header": "${AMS_FAKE_TOKEN_ONE}" }"#));
    assert!(text.contains(r#""disabled": true"#));
}

#[test]
fn an_older_location_and_the_state_declaration_are_never_write_targets() {
    let d = Driver::shipped();
    let current = common::fixture_bytes(&fx("valid-layers"));
    let older = common::fixture_bytes(
        "cline/mcp/cases/valid-layers/home/AppData/Roaming/Code/User/globalStorage/saoudrizwan.claude-dev/settings/cline_mcp_settings.json",
    );
    // `secondary-alias` exists only in the older file; a plan reads the current file only, so no
    // operation can address it
    let older_only = NativePointer("mcpServers.secondary-alias".into());
    for intent in [
        Intent::RemoveBinding {
            pointer: older_only.clone(),
        },
        Intent::UpdateBinding {
            pointer: older_only.clone(),
            change: BindingChange {
                set_enabled: None,
                set_transport: Some(transport(true, 1)),
            },
        },
        Intent::DisableBinding {
            pointer: older_only.clone(),
        },
    ] {
        let obs = both(&current, &older);
        assert!(
            d.entry
                .planner
                .as_ref()
                .unwrap()
                .plan(&PlanRequest { intent, base: &obs })
                .is_err()
        );
    }
    // a name that is in both files is an entry of the current file for the plan: the candidate is
    // one file, the current one, and the older bytes are not in it
    let obs = both(&current, &older);
    let plan = d
        .entry
        .planner
        .as_ref()
        .unwrap()
        .plan(&PlanRequest {
            intent: Intent::RemoveBinding {
                pointer: NativePointer("mcpServers.collision".into()),
            },
            base: &obs,
        })
        .unwrap();
    let cand = d
        .entry
        .applier
        .as_ref()
        .unwrap()
        .apply(&plan, &obs)
        .unwrap();
    assert_eq!(cand.files.len(), 1);
    assert_eq!(cand.files[0].source.0, SOURCE);
    assert!(!String::from_utf8_lossy(&cand.files[0].bytes).contains("secondary-alias"));
    // the older file alone is no base for a plan either
    for id in ams_adapter_cline::OLDER
        .into_iter()
        .chain(["cline.mcp.state"])
    {
        let only = ObservationSet {
            sources: vec![ObservedSource::present(
                SourceId(id.into()),
                current.clone(),
                sha(&current),
            )],
            env: common::env(),
        };
        let r = d.entry.planner.as_ref().unwrap().plan(&PlanRequest {
            intent: Intent::AddBinding {
                artifact: spec("x", true),
            },
            base: &only,
        });
        assert!(r.is_err(), "{id}");
    }
}

fn both(current: &[u8], older: &[u8]) -> ObservationSet {
    ObservationSet {
        sources: vec![
            ObservedSource::present(SourceId(SOURCE.into()), current.to_vec(), sha(current)),
            ObservedSource::present(
                SourceId("cline.mcp.older.vscode".into()),
                older.to_vec(),
                sha(older),
            ),
        ],
        env: common::env(),
    }
}

#[test]
fn a_change_of_kind_replaces_the_type_and_a_new_entry_names_it() {
    let d = Driver::shipped();
    let doc = br#"{
  "mcpServers": {
    "loc": {
      "transport": {
        "type": "stdio",
        "command": "ams-fake-tool",
        "args": ["--a"],
        "env": { "AMS_FAKE_LOCAL_TOKEN": "${AMS_FAKE_LOCAL_TOKEN}" },
        "x_ams_unknown_transport_field": 1
      },
      "x_ams_unknown_field": 2
    },
    "rem": {
      "disabled": false,
      "transport": {
        "type": "sse",
        "url": "https://one.example.invalid/mcp",
        "headers": { "X-Fake": "${AMS_FAKE_TOKEN_ONE}" }
      }
    },
    "untyped": {
      "transport": { "command": "ams-fake-tool", "args": [] }
    }
  }
}
"#;
    let by = |n: &str| d.artifacts(doc).into_iter().find(|a| a.name == n).unwrap();
    let to_remote = d
        .step(doc, update(&by("loc"), Some(transport(true, 1)), None))
        .unwrap()
        .unwrap();
    let e = entry_json(&to_remote, "loc").unwrap();
    let t = &e["transport"];
    assert_eq!(t["type"], "streamableHttp");
    assert!(t.get("command").is_none() && t.get("args").is_none());
    assert_eq!(t["url"], "https://t1.example.invalid/mcp");
    assert_eq!(t["env"]["AMS_FAKE_LOCAL_TOKEN"], "${AMS_FAKE_LOCAL_TOKEN}");
    assert_eq!(t["x_ams_unknown_transport_field"], 1);
    assert_eq!(e["x_ams_unknown_field"], 2);
    // `type` keeps its place in the object: it is replaced, not moved
    let text = String::from_utf8(to_remote).unwrap();
    assert!(text.find("\"type\": \"streamableHttp\"").unwrap() < text.find("\"env\"").unwrap());
    // a remote entry that stays remote keeps the spelling of its `type`
    let same_kind = d
        .step(doc, update(&by("rem"), Some(transport(true, 2)), None))
        .unwrap()
        .unwrap();
    let e = entry_json(&same_kind, "rem").unwrap();
    assert_eq!(e["transport"]["type"], "sse");
    assert_eq!(e["transport"]["url"], "https://t2.example.invalid/mcp");
    assert_eq!(e["disabled"], false);
    // a remote entry that becomes local gets `stdio` in place of `sse`
    let to_local = d
        .step(doc, update(&by("rem"), Some(transport(false, 3)), None))
        .unwrap()
        .unwrap();
    let e = entry_json(&to_local, "rem").unwrap();
    let t = &e["transport"];
    assert_eq!(t["type"], "stdio");
    assert!(t.get("url").is_none());
    assert_eq!(t["command"], "ams-fake-tool");
    assert_eq!(t["headers"]["X-Fake"], "${AMS_FAKE_TOKEN_ONE}");
    // an entry that carries no `type` gets none added when it changes kind
    let next = d
        .step(doc, update(&by("untyped"), Some(transport(true, 4)), None))
        .unwrap()
        .unwrap();
    let e = entry_json(&next, "untyped").unwrap();
    assert!(e["transport"].get("type").is_none());
    assert_eq!(e["transport"]["url"], "https://t4.example.invalid/mcp");
    // a new entry carries `type` and `url`, or `type`, `command` and `args`
    for remote in [true, false] {
        let added = d
            .step(
                doc,
                Intent::AddBinding {
                    artifact: spec("added", remote),
                },
            )
            .unwrap()
            .unwrap();
        let e = entry_json(&added, "added").unwrap();
        assert!(e.get("disabled").is_none());
        assert_eq!(e["transport"].get("url").is_some(), remote);
        assert_eq!(e["transport"].get("command").is_some(), !remote);
        assert!(e["transport"].get("type").is_some());
    }
}

#[test]
fn the_disabled_flag_is_set_in_place_and_added_when_absent() {
    let d = Driver::shipped();
    let bytes = common::fixture_bytes(&fx("valid-layers"));
    let arts = d.artifacts(&bytes);
    // `local-tool` has `disabled: false` before its transport: the value is replaced in place
    let tool = arts.iter().find(|a| a.name == "local-tool").unwrap();
    assert_eq!(tool.enabled, Some(true));
    let off = d
        .step(
            &bytes,
            Intent::DisableBinding {
                pointer: tool.pointer.clone(),
            },
        )
        .unwrap()
        .unwrap();
    let e = entry_json(&off, "local-tool").unwrap();
    assert_eq!(e["disabled"], true);
    let members: Vec<String> = e.as_object().unwrap().keys().cloned().collect();
    assert_eq!(members, ["disabled", "transport"], "key order is kept");
    let back = d
        .step(&off, update(&d.artifacts(&off)[2], None, Some(true)))
        .unwrap()
        .unwrap();
    assert_eq!(entry_json(&back, "local-tool").unwrap()["disabled"], false);
    // `collision` has no flag: disabling appends one after the transport
    let coll = arts.iter().find(|a| a.name == "collision").unwrap();
    assert_eq!(coll.enabled, None);
    let off = d
        .step(
            &bytes,
            Intent::DisableBinding {
                pointer: coll.pointer.clone(),
            },
        )
        .unwrap()
        .unwrap();
    let e = entry_json(&off, "collision").unwrap();
    let members: Vec<String> = e.as_object().unwrap().keys().cloned().collect();
    assert_eq!(members, ["transport", "disabled"]);
    assert_eq!(e["disabled"], true);
    // disabling what is already off changes nothing
    let again = d
        .step(
            &off,
            Intent::DisableBinding {
                pointer: coll.pointer.clone(),
            },
        )
        .unwrap();
    assert!(again.is_none());
}

#[test]
fn mixed_line_endings_and_a_linked_file_block_every_write() {
    let d = Driver::shipped();
    let mixed = b"{\r\n  \"mcpServers\": {\n    \"a\": { \"transport\": { \"url\": \"https://h.example.invalid/m\" } }\n  }\r\n}\n";
    assert!(
        d.plan(
            mixed,
            Intent::AddBinding {
                artifact: spec("b", true)
            }
        )
        .is_err()
    );
    let a = common::fixture_bytes(&fx("valid-layers"));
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
            update(art, Some(transport(false, 1)), Some(false)),
            update(art, Some(transport(true, 1)), None),
        ] {
            let r = d.plan(&bytes, intent.clone());
            assert!(!format!("{r:?}").contains("valueone"));
            let obs = d.obs(&bytes);
            let p = d
                .entry
                .planner
                .as_ref()
                .unwrap()
                .plan(&PlanRequest { intent, base: &obs });
            if let Ok(p) = p {
                let c = d.entry.applier.as_ref().unwrap().apply(&p, &obs);
                assert!(!format!("{:?}", c.as_ref().map(|c| &c.flags)).contains("valueone"));
                assert!(!format!("{p:?}").contains("valueone"));
            }
        }
    }
}

// ----------------------------------------------------------- the hash precondition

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
    // the file changed after the plan: one byte after the last member, outside mcpServers
    let mut other = bytes.clone();
    other.push(b'\n');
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

    const PATH: &str = r"C:\Users\test\.cline\data\settings\cline_mcp_settings.json";
    const OLDER_PATH: &str = r"C:\Users\test\AppData\Roaming\Code\User\globalStorage\saoudrizwan.claude-dev\settings\cline_mcp_settings.json";

    fn world() -> World {
        let reg = Arc::new(
            Registry::new(&[ams_adapter_cline::register])
                .map_err(|f| format!("{f:?}"))
                .unwrap(),
        );
        let w = World::with_registry(reg);
        w.rig.discover.declare(
            "cline",
            FakeSource {
                source: SourceId(SOURCE.into()),
                path: TargetPath(PATH.into()),
                display: "$CLINE_DIR/data/settings/cline_mcp_settings.json".into(),
                scope: ScopeKind::User,
                surfaces: ["cline-vscode", "cline-cli"]
                    .iter()
                    .map(|s| SurfaceId((*s).into()))
                    .collect(),
                linked: false,
            },
        );
        // the state declaration observes the same file, as a real scan does
        w.rig.discover.declare(
            "cline",
            FakeSource {
                source: SourceId("cline.mcp.state".into()),
                path: TargetPath(PATH.into()),
                display: "$CLINE_DIR/data/settings/cline_mcp_settings.json".into(),
                scope: ScopeKind::RuntimeState,
                surfaces: vec![SurfaceId("cline-vscode".into())],
                linked: false,
            },
        );
        // the older VS Code storage file, a deprecated source
        w.rig.discover.declare(
            "cline",
            FakeSource {
                source: SourceId("cline.mcp.older.vscode".into()),
                path: TargetPath(OLDER_PATH.into()),
                display: "$APPDATA/Code/User/globalStorage/saoudrizwan.claude-dev/settings/cline_mcp_settings.json".into(),
                scope: ScopeKind::User,
                surfaces: vec![SurfaceId("cline-vscode".into())],
                linked: false,
            },
        );
        // the file holds other state beside the servers, as the raw path must assume
        w.put(PATH, large_state_file(SERVERS).as_bytes());
        w.put(
            OLDER_PATH,
            br#"{ "mcpServers": { "older-only": { "transport": { "type": "stdio", "command": "ams-fake-tool" } } } }"#,
        );
        w
    }

    #[test]
    fn a_raw_edit_cannot_change_anything_outside_mcp_servers() {
        let w = world();
        let original = w.get(PATH);
        let text = String::from_utf8(original.clone()).unwrap();
        // other state, an added top-level member, a removed one, a moved one, and a single byte of
        // whitespace after the last member: nothing outside the text of mcpServers may change
        for bad in [
            text.replace("\"x_ams_counter\": 412", "\"x_ams_counter\": 413"),
            text.replace(
                "\"x_ams_channel\": \"stable\"",
                "\"x_ams_channel\": \"beta\"",
            ),
            text.replace("\"x_ams_tail\"", "\"x_new\": 1, \"x_ams_tail\""),
            text.replace(
                "  \"x_ams_history\": { \"a\": 1, \"b\": 22, \"c\": 333 },\n",
                "",
            ),
            text.replace("\"x_ams_cache000\"", "\"x_ams_cache000\" "),
            format!("{text}\n"),
            format!("\u{feff}{text}"),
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
        assert!(ok.contains("x_ams_counter"));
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
            adapter: AdapterId("cline".into()),
            surface: SurfaceId("cline-vscode".into()),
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
    fn the_plan_names_the_sibling_surfaces_and_the_write_stays_inside_mcp_servers() {
        let w = world();
        let before = w.get(PATH);
        let r = w.review(add());
        // the plan names the siblings that read the same file
        assert!(
            r.plan
                .warnings
                .iter()
                .any(|x| x.kind == WarningKind::SharedSource && x.subject.contains("cline-cli"))
        );
        // and the client-saves-file warning needs an acknowledgement
        assert!(
            r.plan
                .warnings
                .iter()
                .any(|x| x.kind == WarningKind::FieldsNotCarried && x.needs_ack),
            "{:?}",
            r.plan.warnings
        );
        let report = w.run(&w.engine, add()).unwrap();
        let _ = report;
        let after = w.get(PATH);
        outside_servers_unchanged(&before, &after).unwrap();
        assert_ne!(before, after);
        // the older file is as it was
        assert!(
            w.get(OLDER_PATH)
                .starts_with(b"{ \"mcpServers\": { \"older-only\"")
        );
    }

    #[test]
    fn disable_runs_through_the_engine_and_only_the_flag_changes() {
        let w = world();
        let before = w.get(PATH);
        w.run(
            &w.engine,
            Request::DisableBinding {
                target: target(),
                name: "collision".into(),
            },
        )
        .unwrap();
        let after = w.get(PATH);
        outside_servers_unchanged(&before, &after).unwrap();
        let text = String::from_utf8(after).unwrap();
        assert_eq!(
            text.matches("\"disabled\": true").count(),
            1,
            "one entry got the flag"
        );
        assert_eq!(
            text.matches("\"disabled\": false").count(),
            1,
            "the other keeps its own"
        );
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
    fn an_older_location_and_the_state_declaration_are_refused_by_the_engine() {
        let w = world();
        let older = TargetRef {
            source: SourceId("cline.mcp.older.vscode".into()),
            ..target()
        };
        for req in [
            Request::RemoveBinding {
                target: older.clone(),
                name: "older-only".into(),
            },
            Request::DisableBinding {
                target: older.clone(),
                name: "older-only".into(),
            },
            Request::AddBinding {
                target: older,
                artifact: spec("x", true),
                on_conflict: None,
                carried: CarryNote::default(),
            },
        ] {
            assert!(w.engine.create_plan(req).is_err());
        }
        // an entry that exists only in the older file is no entry of the current file
        let rm = Request::RemoveBinding {
            target: target(),
            name: "older-only".into(),
        };
        assert!(w.engine.create_plan(rm).is_err());
        // the state declaration as a target of its own is refused by its read-only row
        let state = TargetRef {
            source: SourceId("cline.mcp.state".into()),
            ..target()
        };
        let rm = Request::RemoveBinding {
            target: state,
            name: "collision".into(),
        };
        assert!(w.engine.create_plan(rm).is_err());
        assert_eq!(w.rig.spy.count("write"), 0);
    }

    #[test]
    fn a_client_version_outside_4_1_30_blocks_the_write() {
        use ams_core::versions::StaticVersions;
        let w = world();
        let authority = ams_core::mode::ModeSwitch::grant_write_after_confirmation();
        let engine = ams_core::engine::Engine::new(w.registry.clone(), w.rig.ports(), &authority)
            .with_versions(Arc::new(StaticVersions::new().with(
                "cline",
                "cline-vscode",
                "4.1.31",
            )));
        let err = engine.create_plan(add()).unwrap_err();
        assert!(matches!(err, EngineError::VersionUnverified), "{err}");
    }
}

// --------------------------------------------------------------- a copy of the whole file

/// A file that holds more than the servers: several members of other state before and after the
/// servers, with escapes and unicode, so a write that touches anything outside `mcpServers` shows.
fn large_state_file(servers: &str) -> String {
    let mut s = String::from("{\n  \"x_ams_counter\": 412,\n  \"x_ams_channel\": \"stable\",\n");
    s.push_str("  \"x_ams_account\": {\n    \"label\": \"ams-fake\",\n    \"display\": \"Fake \\u00e9\\\"quoted\\\"\"\n  },\n");
    for i in 0..500 {
        s.push_str(&format!(
            "  \"x_ams_cache{i:03}\": {{ \"value\": {}, \"list\": [1, 2.5, -3e2, null, true, \"x\\ny\"], \"note\": \"line {i} \\\\ end\" }},\n",
            i % 2 == 0
        ));
    }
    s.push_str("  \"x_ams_history\": { \"a\": 1, \"b\": 22, \"c\": 333 },\n");
    s.push_str(servers);
    s.push_str("  \"x_ams_tail\": { \"list\": [\"a\", \"b\"], \"flag\": true }\n}\n");
    s
}

const SERVERS: &str = "  \"mcpServers\": {\n    \"collision\": {\n      \"transport\": {\n        \"type\": \"streamableHttp\",\n        \"url\": \"https://one.example.invalid/mcp\",\n        \"headers\": { \"X-Fake-Header\": \"${AMS_FAKE_TOKEN_ONE}\" }\n      }\n    },\n    \"local-tool\": {\n      \"disabled\": false,\n      \"transport\": {\n        \"type\": \"stdio\",\n        \"command\": \"ams-fake-tool\",\n        \"args\": [\"--mode\", \"read\"],\n        \"env\": { \"AMS_FAKE_LOCAL_TOKEN\": \"${AMS_FAKE_LOCAL_TOKEN}\" }\n      },\n      \"x_ams_unknown_field\": { \"kept\": [1, 2] }\n    }\n  },\n";

struct Sandbox(std::path::PathBuf);

impl Sandbox {
    fn new() -> Self {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let p = std::env::temp_dir().join(format!("ams-cline-copy-{}-{t}", std::process::id()));
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The proof on a copy of the whole file. The fixture `valid-layers` and a file of about 60 KB with
/// other members around the servers are copied into a sandbox under `%TEMP%`; every operation is
/// planned, applied and written to the copy; only the text of `mcpServers` differs afterwards.
/// The sandbox is deleted at the end.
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
        let copy = sb.0.join(format!("{label}.cline_mcp_settings.json"));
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
            Intent::DisableBinding {
                pointer: NativePointer("mcpServers.ams-added".into()),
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
    ty: u8,        // 0 no `type`, 1 the usual one, 2 the other remote spelling
    flag: u8,      // 0 no `disabled`, 1 false, 2 true
    env: bool,     // env map (local) or headers (remote)
    unknown: bool, // unknown members at both levels
}

#[derive(Clone, Debug)]
struct Doc {
    servers: Vec<Srv>,
    member: u8, // 0 absent, 1 before the state, 2 in the middle, 3 last
    extra: bool,
    crlf: bool,
    final_newline: bool,
    bom: bool,
    indent4: bool,
}

#[derive(Clone, Debug)]
enum Op {
    Add { remote: bool, off: bool },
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
        0u8..3,
        any::<bool>(),
        any::<bool>(),
    )
        .prop_map(|(name, remote, ty, flag, env, unknown)| Srv {
            name,
            remote,
            ty,
            flag,
            env,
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
            |(mut servers, member, extra, crlf, final_newline, bom, indent4)| {
                let mut seen = std::collections::BTreeSet::new();
                servers.retain(|s| seen.insert(s.name.clone()));
                Doc {
                    servers,
                    member,
                    extra,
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
            (any::<bool>(), any::<bool>()).prop_map(|(remote, off)| Op::Add { remote, off }),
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
        "{ind}\"x_ams_counter\": 3,\n{ind}\"x_ams_account\": {{ \"label\": \"ams-fake\" }},\n{ind}\"x_ams_cache\": {{ \"list\": [1, 2.5, null, true, \"x\\ny\"] }}"
    );
    let state_b =
        format!("{ind}\"x_ams_history\": {{ \"a\": 1 }},\n{ind}\"x_ams_channel\": \"stable\"");
    let local = if d.extra {
        format!(
            "{ind}\"x_ams_extra\": {{ \"k\": {{ \"mcpServers\": {{ \"loc\": {{ \"transport\": {{ \"url\": \"https://l.example.invalid/m\" }} }} }} }} }}"
        )
    } else {
        format!("{ind}\"x_ams_extra\": {{}}")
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
            // the members of the transport object
            let mut t: Vec<String> = Vec::new();
            if s.remote {
                if s.ty > 0 {
                    let ty = ["", "streamableHttp", "sse"][usize::from(s.ty)];
                    t.push(format!("\"type\": \"{ty}\""));
                }
                t.push("\"url\": \"${AMS_FAKE_BASE}/mcp\"".into());
                if s.env {
                    t.push("\"headers\": { \"Authorization\": \"Bearer ${AMS_FAKE_KEY}\" }".into());
                }
            } else {
                if s.ty > 0 {
                    t.push("\"type\": \"stdio\"".into());
                }
                t.push("\"command\": \"npx\"".into());
                t.push("\"args\": [\"-y\", \"pkg\"]".into());
                if s.env {
                    t.push("\"env\": { \"KEY_A\": \"valueone\" }".into());
                }
            }
            if s.unknown {
                t.push("\"x_ams_unknown_transport_field\": { \"kept\": [1, 2] }".into());
            }
            let mut m: Vec<String> = Vec::new();
            if s.flag > 0 {
                m.push(format!("\"disabled\": {}", s.flag == 2));
            }
            let mut tt = String::from("\"transport\": {\n");
            for (j, mem) in t.iter().enumerate() {
                let comma = if j + 1 < t.len() { "," } else { "" };
                tt.push_str(&format!("{ind}{ind}{ind}{ind}{mem}{comma}\n"));
            }
            tt.push_str(&format!("{ind}{ind}{ind}}}"));
            m.push(tt);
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
            ty: 1,
            flag: 1,
            env: true,
            unknown: true,
        }],
        member: 2,
        extra: true,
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
        // the flag of the target may change only in the two operations that name it
        let mut flag_may_change = false;
        let (intent, target): (Intent, Option<String>) = match op {
            Op::Add { remote, off } => {
                fresh += 1;
                let name = format!("added{fresh}");
                flag_may_change = true;
                (
                    Intent::AddBinding {
                        artifact: McpArtifactSpec {
                            name: name.clone(),
                            transport: transport(*remote, fresh),
                            enabled: off.then_some(false),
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
                        update(&a, Some(transport(*remote, fresh)), None),
                        Some(a.name),
                    )
                }
                None => continue,
            },
            Op::Disable(i) => match pick(*i) {
                Some(a) => {
                    flag_may_change = true;
                    (
                        Intent::DisableBinding {
                            pointer: a.pointer.clone(),
                        },
                        Some(a.name),
                    )
                }
                None => continue,
            },
            Op::Enable(i) => match pick(*i) {
                Some(a) => {
                    flag_may_change = true;
                    (update(&a, None, Some(true)), Some(a.name))
                }
                None => continue,
            },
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
                let n = new.expect("added entry");
                prop_assert_eq!(&n.transport, &artifact.transport);
                prop_assert_eq!(n.enabled, artifact.enabled);
                prop_assert!(old.is_none());
            }
            Intent::RemoveBinding { .. } => prop_assert!(new.is_none()),
            Intent::UpdateBinding { change, .. } => {
                let n = new.expect("kept");
                if let Some(t) = &change.set_transport {
                    prop_assert_eq!(&n.transport, t);
                }
                if let Some(e) = change.set_enabled {
                    prop_assert_eq!(n.enabled, Some(e));
                }
            }
            Intent::DisableBinding { .. } => {
                prop_assert_eq!(new.expect("kept").enabled, Some(false));
            }
        }
        if let (Some(o), Some(n)) = (old, new) {
            prop_assert_eq!(
                &o.credential_refs,
                &n.credential_refs,
                "credential bindings"
            );
            prop_assert_eq!(&o.unknown_fields, &n.unknown_fields, "unknown fields");
            if !flag_may_change {
                prop_assert_eq!(o.enabled, n.enabled, "the flag changed");
            }
            // the members the edit does not name stay in the raw entry
            let (oj, nj) = (
                entry_json(&bytes, &o.name).unwrap(),
                entry_json(&next, &n.name).unwrap(),
            );
            for ((k, ov), (_, nv)) in untouched(&oj).into_iter().zip(untouched(&nj)) {
                prop_assert_eq!(ov, nv, "member {}", k);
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
    fn tst41_cline_current_location_random_edits(d in doc(), script in ops()) {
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
fn exactly_one_row_declares_a_write_and_it_is_verified_for_4_1_30_only() {
    let e = ams_adapter_cline::register();
    assert!(ams_registry::validate(&e).is_empty());
    let rows = write_rows(&e);
    assert_eq!(rows.len(), 1);
    let r = rows[0];
    assert_eq!(r.surface.0, "cline-vscode");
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
    // only what TST-41 proves above: add, update, remove and disable (the entry has a flag); the
    // whole-file restore is engine-gated (AMS-D128)
    assert_eq!(
        w.operations,
        [
            Operation::AddBinding,
            Operation::UpdateBinding,
            Operation::RemoveBinding,
            Operation::DisableBinding,
            Operation::RestoreSnapshot
        ]
    );
    let range = w.verified_client_range.as_ref().unwrap();
    assert_eq!((range.min.as_str(), range.max.as_str()), (VERSION, VERSION));
}

#[test]
fn every_other_row_is_read_only_or_unverified_and_instructions_never_write() {
    let e = ams_adapter_cline::register();
    for r in &e.descriptor.rows {
        if r.artifact == ArtifactKind::Instruction {
            assert!(r.write.is_none(), "INV-8: {}", r.surface.0);
            assert_eq!(r.read, Support::ReadOnly);
        }
        if r.artifact == ArtifactKind::Skill {
            // AMS-D115: the host has no skills root to observe, so no skill row is verified
            assert!(r.write.is_none(), "{}", r.surface.0);
            assert_eq!(r.read_confidence, Confidence::Unverified, "{}", r.surface.0);
            assert_ne!(r.maturity, Maturity::Verified);
        }
        if r.surface.0 != "cline-vscode" {
            // AMS-D27 and AMS-D115: no install, no verified read, no write
            assert!(r.write.is_none(), "{}", r.surface.0);
            assert_eq!(r.read_confidence, Confidence::Unverified, "{}", r.surface.0);
        }
        if r.scope != ScopeKind::User {
            assert!(r.write.is_none() && r.read == Support::ReadOnly);
        }
    }
    // no row names an older location, the skill roots below the shared folder or a rules folder
    // of a compatibility root with a write
    for r in &e.descriptor.rows {
        assert!(!ams_adapter_cline::OLDER.contains(&r.source.0.as_str()));
    }
    // the sibling surface reads the same file and is named by the plan note
    let reg = ams_registry::Registry::new(&[ams_adapter_cline::register]).unwrap();
    let note = ams_registry::compat::shared_source_note(
        &reg,
        &ams_adapter_api::model::AdapterId("cline".into()),
        &SourceId(SOURCE.into()),
        &ams_adapter_api::model::SurfaceId("cline-vscode".into()),
    )
    .unwrap();
    assert!(note.contains("cline-cli"), "{note}");
    assert!(!note.contains("cline-vscode"), "{note}");
}

#[test]
fn a_version_outside_the_verified_range_reports_version_unverified_and_blocks_the_write() {
    use ams_registry::range::{RangeStatus, client_range_status};
    let reg = ams_registry::Registry::new(&[ams_adapter_cline::register]).unwrap();
    let row = match reg.lookup(
        &ams_adapter_api::model::SurfaceId("cline-vscode".into()),
        ArtifactKind::McpServer,
        ScopeKind::User,
    ) {
        ams_adapter_api::capability::Lookup::Known(r) => r,
        ams_adapter_api::capability::Lookup::Unknown => panic!("no row"),
    };
    assert_eq!(client_range_status(row, Some(VERSION)), RangeStatus::Inside);
    for v in ["4.1.31", "4.1.29", "4.2.0", "3.0.0", "5.1.30"] {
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
        &ams_adapter_api::model::SurfaceId("cline-cli".into()),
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

// ---------------------------------------------------------------------- the skill rows

#[test]
fn no_skill_folder_write_is_declared_as_verified() {
    let e = ams_adapter_cline::register();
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
        assert_eq!(w.source.0, "cline.skills");
        assert_eq!(w.manifest, "SKILL.md");
        assert!(!w.verified, "{}", w.surface.0);
        assert!(w.verified_client_range.is_none());
        assert!(w.proof_tests.is_empty());
        assert!(w.unverified_reason.as_deref().is_some_and(|t| t.len() > 20));
    }
}

#[test]
fn the_instruction_rows_are_read_only_and_the_state_outside_files_is_not_read() {
    let e = ams_adapter_cline::register();
    // the per-rule and per-skill switches are client state; no source names a store for them
    // (AMS-D119), and no source names a credential or provider file
    for s in &e.descriptor.sources {
        let t = s.template.to_ascii_lowercase();
        for banned in ["globalstate", "secrets", "providers", "vscdb"] {
            assert!(!t.contains(banned), "{}", s.template);
        }
    }
    assert!(
        e.descriptor
            .rows
            .iter()
            .any(|r| r.artifact == ArtifactKind::Instruction)
    );
}
