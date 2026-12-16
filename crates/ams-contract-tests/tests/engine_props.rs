//! Property tests over random edit sequences on generated Codex TOML and Kilo JSONC documents
//! (INV-6, AMS-D40): every edit stays inside its envelope, every other entry keeps its model, every
//! comment-only line survives, credential bindings are untouched, the byte-order mark, line ending
//! and final-newline state are kept, and repeating an edit changes nothing.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use ams_adapter_api::AdapterEntry;
use ams_adapter_api::model::{
    BindingChange, Intent, McpArtifact, McpArtifactSpec, PlanRequest, ReadOutput, SourceId,
    Transport,
};
use ams_adapter_api::text::detect;
use ams_core::envelope;
use proptest::prelude::*;

// ------------------------------------------------------------------------------------ the model

#[derive(Clone, Debug)]
struct Srv {
    name: String,
    remote: bool,
    enabled: Option<bool>,
    comment: Option<String>,
    env: bool,
    unknown: bool,
}

#[derive(Clone, Debug)]
struct Doc {
    servers: Vec<Srv>,
    crlf: bool,
    final_newline: bool,
    bom: bool,
    head_comment: bool,
    tail: bool,
    trailing_comma: bool,
}

#[derive(Clone, Debug)]
enum Op {
    Add { remote: bool, enabled: Option<bool> },
    Disable(usize),
    Enable(usize),
    Remove(usize),
    SetTransport(usize, bool),
}

fn srv() -> impl Strategy<Value = Srv> {
    (
        "[a-z]{1,6}",
        any::<bool>(),
        proptest::option::of(any::<bool>()),
        proptest::option::of("[a-z ]{1,12}"),
        any::<bool>(),
        any::<bool>(),
    )
        .prop_map(|(name, remote, enabled, comment, env, unknown)| Srv {
            name,
            remote,
            enabled,
            comment: comment
                .map(|c| c.trim().to_owned())
                .filter(|c| !c.is_empty()),
            env,
            unknown,
        })
}

fn doc() -> impl Strategy<Value = Doc> {
    (
        proptest::collection::vec(srv(), 0..4),
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
    )
        .prop_map(
            |(mut servers, crlf, final_newline, bom, head_comment, tail, trailing_comma)| {
                let mut seen = std::collections::BTreeSet::new();
                servers.retain(|s| seen.insert(s.name.clone()));
                Doc {
                    servers,
                    crlf,
                    final_newline,
                    bom,
                    head_comment,
                    tail,
                    trailing_comma,
                }
            },
        )
}

fn ops() -> impl Strategy<Value = Vec<Op>> {
    proptest::collection::vec(
        prop_oneof![
            (any::<bool>(), proptest::option::of(any::<bool>()))
                .prop_map(|(remote, enabled)| Op::Add { remote, enabled }),
            (0usize..8).prop_map(Op::Disable),
            (0usize..8).prop_map(Op::Enable),
            (0usize..8).prop_map(Op::Remove),
            (0usize..8, any::<bool>()).prop_map(|(i, r)| Op::SetTransport(i, r)),
        ],
        1..6,
    )
}

fn finish(text: String, d: &Doc) -> Vec<u8> {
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

fn render_toml(d: &Doc) -> Vec<u8> {
    let mut t = String::new();
    if d.head_comment {
        t.push_str("# head comment\n");
    }
    t.push_str("model = \"x\"\n");
    for s in &d.servers {
        t.push('\n');
        if let Some(c) = &s.comment {
            t.push_str(&format!("# {c}\n"));
        }
        t.push_str(&format!("[mcp_servers.{}]\n", s.name));
        if s.remote {
            t.push_str("url = \"https://h.example/mcp\"\n");
        } else {
            t.push_str("command = \"npx\"\nargs = [\"-y\", \"pkg\"]\n");
        }
        if let Some(e) = s.enabled {
            t.push_str(&format!("enabled = {e} # note\n"));
        }
        if s.unknown {
            t.push_str("startup_timeout_sec = 20\n");
        }
        if s.env {
            t.push_str(&format!(
                "\n[mcp_servers.{}.env]\nKEY_A = \"valueone\"\n",
                s.name
            ));
        }
    }
    if d.tail {
        t.push_str("\n# tail note\n[profiles.p]\nmodel = \"y\"\n");
    }
    finish(t, d)
}

fn render_jsonc(d: &Doc) -> Vec<u8> {
    let mut t = String::from("{\n");
    if d.head_comment {
        t.push_str("  // head comment\n");
    }
    t.push_str("  \"model\": \"x\",\n  \"mcp\": {\n");
    let n = d.servers.len();
    for (i, s) in d.servers.iter().enumerate() {
        if let Some(c) = &s.comment {
            t.push_str(&format!("    // {c}\n"));
        }
        t.push_str(&format!("    \"{}\": {{\n", s.name));
        let mut members: Vec<String> = Vec::new();
        if s.remote {
            members.push("\"type\": \"remote\"".into());
            members.push("\"url\": \"https://h.example/mcp\"".into());
        } else {
            members.push("\"type\": \"local\"".into());
            members.push("\"command\": [\"npx\", \"-y\", \"pkg\"]".into());
        }
        if let Some(e) = s.enabled {
            members.push(format!("\"enabled\": {e}"));
        }
        if s.unknown {
            members.push("\"timeout\": 5000".into());
        }
        if s.env {
            members.push("\"environment\": { \"KEY_A\": \"valueone\" }".into());
        }
        let m = members.len();
        for (j, mem) in members.iter().enumerate() {
            let comma = if j + 1 < m || d.trailing_comma {
                ","
            } else {
                ""
            };
            t.push_str(&format!("      {mem}{comma}\n"));
        }
        let comma = if i + 1 < n || d.trailing_comma {
            ","
        } else {
            ""
        };
        t.push_str(&format!("    }}{comma}\n"));
    }
    t.push_str("  },\n  \"instructions\": [\"rules/*.md\"]\n}\n");
    finish(t, d)
}

// ----------------------------------------------------------------------------------- the driver

struct Driver {
    entry: AdapterEntry,
    source: &'static str,
}

impl Driver {
    fn codex() -> Self {
        Self {
            entry: common::engine::codex_entry(),
            source: "codex.config",
        }
    }
    fn kilo() -> Self {
        Self {
            entry: common::engine::kilo_entry(),
            source: "kilo.config",
        }
    }
    fn read(&self, bytes: &[u8]) -> ReadOutput {
        let obs = common::obs(self.source, bytes);
        self.entry.reader.as_ref().unwrap().read(&obs).unwrap()
    }
    fn artifacts(&self, bytes: &[u8]) -> Vec<McpArtifact> {
        self.read(bytes).mcp
    }
    /// One planned and applied edit. `Ok(None)` is a plan with nothing to change or one the
    /// adapter refuses by design; `Ok(Some)` is the candidate, already checked against its envelope.
    fn step(&self, bytes: &[u8], intent: Intent) -> Result<Option<Vec<u8>>, String> {
        let obs = common::obs(self.source, bytes);
        let plan = match self
            .entry
            .planner
            .as_ref()
            .unwrap()
            .plan(&PlanRequest { intent, base: &obs })
        {
            Ok(p) => p,
            Err(_) => return Ok(None),
        };
        if plan.changes.is_empty() {
            return Ok(None);
        }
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
        let after = self.read(&f.bytes);
        let state = after.parse_states.get(&SourceId(self.source.into()));
        if !matches!(
            state,
            Some(
                ams_adapter_api::model::ParseState::Valid
                    | ams_adapter_api::model::ParseState::Empty
            )
        ) {
            return Err(format!("candidate does not parse: {state:?}"));
        }
        let v = self
            .entry
            .applier
            .as_ref()
            .unwrap()
            .verify(&plan, &common::obs(self.source, &f.bytes))
            .map_err(|e| format!("verify failed: {e}"))?;
        if !v.reread_matches_plan {
            return Err("the re-read does not show the planned change".into());
        }
        Ok(Some(f.bytes.clone()))
    }
}

fn comment_lines(bytes: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(bytes)
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with('#') || l.starts_with("//"))
        .map(str::to_owned)
        .collect()
}

fn same_model(a: &McpArtifact, b: &McpArtifact) -> bool {
    a.name == b.name
        && a.transport == b.transport
        && a.enabled == b.enabled
        && a.credential_refs == b.credential_refs
        && a.unknown_fields == b.unknown_fields
}

fn transport(remote: bool, n: usize) -> Transport {
    if remote {
        Transport::Remote {
            url: format!("https://t{n}.example/mcp"),
        }
    } else {
        Transport::Local {
            command: "uvx".into(),
            args: vec![format!("tool{n}")],
        }
    }
}

/// Runs a sequence of edits and checks every property after every step.
fn check(d: &Driver, mut bytes: Vec<u8>, script: &[Op]) -> Result<(), TestCaseError> {
    let mut fresh = 0usize;
    for op in script {
        let before = d.artifacts(&bytes);
        let before_meta = detect(&bytes);
        let before_comments = comment_lines(&bytes);
        let pick = |i: usize| before.get(i % before.len().max(1)).cloned();
        let (intent, target): (Intent, Option<String>) = match op {
            Op::Add { remote, enabled } => {
                fresh += 1;
                let name = format!("added{fresh}");
                (
                    Intent::AddBinding {
                        artifact: McpArtifactSpec {
                            name: name.clone(),
                            transport: transport(*remote, fresh),
                            enabled: *enabled,
                        },
                    },
                    Some(name),
                )
            }
            Op::Disable(i) => match pick(*i) {
                Some(a) => (
                    Intent::DisableBinding {
                        pointer: a.pointer.clone(),
                    },
                    Some(a.name),
                ),
                None => continue,
            },
            Op::Enable(i) => match pick(*i) {
                Some(a) => (
                    Intent::UpdateBinding {
                        pointer: a.pointer.clone(),
                        change: BindingChange {
                            set_enabled: Some(true),
                            set_transport: None,
                        },
                    },
                    Some(a.name),
                ),
                None => continue,
            },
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
        };
        let stepped = d
            .step(&bytes, intent.clone())
            .map_err(TestCaseError::fail)?;
        let Some(next) = stepped else { continue };
        let target = target.unwrap_or_default();
        let after = d.artifacts(&next);

        // every other entry keeps its model
        for a in before.iter().filter(|a| a.name != target) {
            let b = after.iter().find(|b| b.name == a.name);
            prop_assert!(
                b.is_some_and(|b| same_model(a, b)),
                "entry {} changed: {a:?} -> {b:?}",
                a.name
            );
        }
        for b in after.iter().filter(|b| b.name != target) {
            prop_assert!(
                before.iter().any(|a| a.name == b.name),
                "entry {} appeared",
                b.name
            );
        }
        // the targeted entry is as the edit says, and its credential bindings are untouched
        let old = before.iter().find(|a| a.name == target);
        let new = after.iter().find(|a| a.name == target);
        match &intent {
            Intent::AddBinding { artifact } => {
                let n = new.expect("added entry");
                prop_assert_eq!(&n.transport, &artifact.transport);
                prop_assert!(old.is_none());
            }
            Intent::RemoveBinding { .. } => prop_assert!(new.is_none()),
            Intent::DisableBinding { .. } => {
                prop_assert_eq!(new.expect("kept").enabled, Some(false));
            }
            Intent::UpdateBinding { change, .. } => {
                let n = new.expect("kept");
                if let Some(e) = change.set_enabled {
                    prop_assert_eq!(n.enabled, Some(e));
                }
                if let Some(t) = &change.set_transport {
                    prop_assert_eq!(&n.transport, t);
                }
            }
        }
        if let (Some(o), Some(n)) = (old, new) {
            prop_assert_eq!(
                &o.credential_refs,
                &n.credential_refs,
                "credential bindings changed"
            );
            prop_assert_eq!(
                &o.unknown_fields,
                &n.unknown_fields,
                "unknown fields changed"
            );
        }
        // comments survive (the generator keeps them above the entries)
        let after_comments = comment_lines(&next);
        for c in &before_comments {
            prop_assert!(after_comments.contains(c), "comment lost: {c}");
        }
        // byte-order mark, line ending and final-newline state
        let m = detect(&next);
        prop_assert_eq!(m.bom, before_meta.bom);
        prop_assert!(!m.eol_mixed(), "mixed line endings after an edit");
        if before_meta.crlf + before_meta.lf > 0 && m.crlf + m.lf > 0 {
            prop_assert_eq!(m.crlf_dominant(), before_meta.crlf_dominant());
        }
        prop_assert_eq!(m.final_newline, before_meta.final_newline);
        // repeating the same edit changes nothing more
        match &intent {
            Intent::AddBinding { .. } | Intent::RemoveBinding { .. } => {
                prop_assert!(
                    d.step(&next, intent.clone())
                        .map_err(TestCaseError::fail)?
                        .is_none()
                );
            }
            Intent::DisableBinding { .. } | Intent::UpdateBinding { .. } => {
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
    #![proptest_config(ProptestConfig { cases: 96, .. ProptestConfig::default() })]

    #[test]
    fn codex_toml_edits_preserve_everything_else(d in doc(), script in ops()) {
        check(&Driver::codex(), render_toml(&d), &script)?;
    }

    #[test]
    fn kilo_jsonc_edits_preserve_everything_else(d in doc(), script in ops()) {
        check(&Driver::kilo(), render_jsonc(&d), &script)?;
    }
}

// ------------------------------------------------------------------------- the shipped fixtures

fn fixture_cases(adapter: &Driver, files: &[&str]) {
    for f in files {
        let bytes = common::fixture_bytes(f);
        assert!(!bytes.is_empty(), "fixture {f} is missing");
        let arts = adapter.artifacts(&bytes);
        for a in &arts {
            for intent in [
                Intent::DisableBinding {
                    pointer: a.pointer.clone(),
                },
                Intent::RemoveBinding {
                    pointer: a.pointer.clone(),
                },
            ] {
                if let Some(next) = adapter.step(&bytes, intent).expect("a step on a fixture") {
                    let after = adapter.artifacts(&next);
                    for other in arts.iter().filter(|o| o.name != a.name) {
                        assert!(
                            after.iter().any(|x| same_model(x, other)),
                            "{f}: {} changed while editing {}",
                            other.name,
                            a.name
                        );
                    }
                    for c in comment_lines(&bytes) {
                        assert!(comment_lines(&next).contains(&c), "{f}: comment lost: {c}");
                    }
                }
            }
        }
    }
}

#[test]
fn the_codex_fixtures_survive_every_single_edit() {
    fixture_cases(
        &Driver::codex(),
        &[
            "codex/mcp/cases/comments/codex-home/config.toml",
            "codex/mcp/cases/valid-layers/codex-home/config.toml",
            "codex/mcp/cases/unknown-field/codex-home/config.toml",
            "codex/mcp/cases/binding-diff/codex-home/config.toml",
            "codex/mcp/cases/bom-prefixed/codex-home/config.toml",
        ],
    );
}

#[test]
fn the_kilo_fixtures_survive_every_single_edit() {
    fixture_cases(
        &Driver::kilo(),
        &[
            "kilo/mcp/cases/comments/home/.config/kilo/kilo.jsonc",
            "kilo/mcp/cases/trailing-commas/home/.config/kilo/kilo.jsonc",
            "kilo/mcp/cases/valid-layers/home/.config/kilo/kilo.jsonc",
            "kilo/mcp/cases/unknown-field/home/.config/kilo/kilo.jsonc",
            "kilo/mcp/cases/bom-prefixed/home/.config/kilo/kilo.jsonc",
        ],
    );
}
