//! Planner and applier of the Kilo JSONC source (AMS-D40): add, update, disable and remove one
//! entry of the top-level `mcp` object through `jsonc-parser` CST edits, so comments, indentation,
//! trailing commas and every other member survive.
//!
//! * Two config sources side by side (`kilo.jsonc` and `kilo.json`) block every write (AMS-D29).
//! * Removing an entry leaves the comment lines above it in the file and flags them (AMS-D28).
//! * The envelope of each edit is derived from the AST of the original, not from the CST that
//!   produced the candidate, so the minimal-diff check is an independent guard.
//! * Credential bindings (`environment`, `headers`) are never edited.

#![allow(clippy::single_range_in_vec_init, clippy::needless_late_init)] // one envelope range per edit

use std::collections::BTreeMap;
use std::ops::Range;

use ams_adapter_api::Reader;
use ams_adapter_api::error::{AdapterError, BoundedName};
use ams_adapter_api::model::*;
use ams_adapter_api::text::detect;
use ams_adapter_api::verify::{ENTRY_FIELD, changes_hold};
use jsonc_parser::ast::{Object, Value as Ast};
use jsonc_parser::common::Ranged;
use jsonc_parser::cst::{CstInputValue, CstObject, CstRootNode};
use jsonc_parser::{CollectOptions, parse_to_ast};

use crate::{CONFIG_JSON, KiloAdapter, SOURCE, strict_jsonc};

const PREFIX: &str = "mcp.";

fn blocked(reason: &'static str) -> AdapterError {
    AdapterError::WriteBlocked { reason }
}
fn lossy(field: &str) -> AdapterError {
    AdapterError::LossyWriteBlocked {
        field: BoundedName::new(field),
    }
}
fn invalid(rule: &'static str) -> AdapterError {
    AdapterError::ValidationFailed { rule }
}

fn name_of(p: &NativePointer) -> Result<&str, AdapterError> {
    p.0.strip_prefix(PREFIX)
        .filter(|n| !n.is_empty())
        .ok_or(AdapterError::Internal {
            site: "kilo.pointer",
        })
}

fn valid_name(n: &str) -> bool {
    !n.is_empty() && n.chars().count() <= 64 && n.chars().all(|c| !c.is_control())
}

/// The primary source, after the two-source rule (AMS-D29).
fn source_of(base: &ObservationSet) -> Result<&ObservedSource, AdapterError> {
    let present = |id: &str| {
        base.get(&SourceId(id.into()))
            .is_some_and(|o| o.state == ReadState::Present)
    };
    if present(SOURCE) && present(CONFIG_JSON) {
        return Err(blocked("ambiguous-sources"));
    }
    let src = base
        .get(&SourceId(SOURCE.into()))
        .filter(|s| s.state == ReadState::Present)
        .ok_or(blocked("source-missing"))?;
    Ok(src)
}

fn body(src: &ObservedSource) -> Result<(&str, usize), AdapterError> {
    let bom = if src.bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        3
    } else {
        0
    };
    let text = std::str::from_utf8(&src.bytes[bom..]).map_err(|_| invalid("utf8"))?;
    Ok((text, bom))
}

/// Property `name` of an AST object.
fn prop<'a, 'b>(o: &'b Object<'a>, name: &str) -> Option<&'b jsonc_parser::ast::ObjectProp<'a>> {
    o.properties.iter().find(|p| p.name.as_str() == name)
}

/// Byte ranges taken from the AST of the original text.
struct Spans {
    /// Where an appended entry may land inside `mcp`, or inside the root when `mcp` is absent.
    append: Range<usize>,
    /// Range of the whole entry value (the server object content), for an update.
    entry_content: Option<Range<usize>>,
    /// Range a removal may touch: from the end of the previous sibling to the start of the next.
    removal: Option<Range<usize>>,
    /// Comment text sits between the previous sibling and the entry.
    comment_above: bool,
}

/// Where an appended member may land in an object: after its last member up to the closing brace.
/// An object written on one line is expanded to several lines by the edit, which rewrites the text
/// right after the opening brace too, so its whole interior is the envelope.
fn append_range(text: &str, o: &Object<'_>) -> Range<usize> {
    let interior = o.range.start + 1..o.range.end.saturating_sub(1);
    if !text.get(interior.clone()).unwrap_or("").contains('\n') {
        return interior;
    }
    o.properties.last().map_or(interior.start, |p| p.range.end)..interior.end
}

fn spans(text: &str, name: Option<&str>) -> Result<Spans, AdapterError> {
    let parsed = parse_to_ast(text, &CollectOptions::default(), &strict_jsonc())
        .map_err(|_| invalid("jsonc reparse"))?;
    let root = match parsed.value {
        Some(Ast::Object(o)) => o,
        None => {
            return Ok(Spans {
                append: 0..text.len(),
                entry_content: None,
                removal: None,
                comment_above: false,
            });
        }
        Some(_) => return Err(lossy("<root>")),
    };
    let root_append = append_range(text, &root);
    let Some(mcp_prop) = prop(&root, "mcp") else {
        return Ok(Spans {
            append: root_append,
            entry_content: None,
            removal: None,
            comment_above: false,
        });
    };
    let Ast::Object(mcp) = &mcp_prop.value else {
        return Err(lossy("mcp"));
    };
    let append = append_range(text, mcp);
    let mut entry_content = None;
    let mut removal = None;
    let mut comment_above = false;
    if let Some(n) = name {
        let idx = mcp
            .properties
            .iter()
            .position(|p| p.name.as_str() == n)
            .ok_or(invalid("entry missing"))?;
        let p = &mcp.properties[idx];
        if let Ast::Object(o) = &p.value {
            entry_content = Some(o.range.start + 1..o.range.end.saturating_sub(1));
        }
        let from = if idx == 0 {
            mcp.range.start + 1
        } else {
            mcp.properties[idx - 1].range.end
        };
        let to = mcp
            .properties
            .get(idx + 1)
            .map_or(mcp.range.end.saturating_sub(1), |q| q.range.start);
        removal = Some(from..to);
        let gap = text.get(from..p.range.start).unwrap_or("");
        comment_above = gap.contains("//") || gap.contains("/*");
        let _ = p.value.range();
    }
    Ok(Spans {
        append,
        entry_content,
        removal,
        comment_above,
    })
}

fn input_of(spec: &[(&str, CstInputValue)]) -> CstInputValue {
    CstInputValue::Object(
        spec.iter()
            .map(|(k, v)| ((*k).to_owned(), v.clone()))
            .collect(),
    )
}

fn command_array(command: &str, args: &[String]) -> CstInputValue {
    let mut v = vec![CstInputValue::String(command.to_owned())];
    v.extend(args.iter().cloned().map(CstInputValue::String));
    CstInputValue::Array(v)
}

fn change(
    p: &NativePointer,
    field: &str,
    before: Option<FieldValue>,
    after: Option<FieldValue>,
) -> FieldChange {
    FieldChange {
        pointer: p.clone(),
        field: field.to_owned(),
        before,
        after,
    }
}

fn transport_changes(
    p: &NativePointer,
    cur: Option<&McpArtifact>,
    to: &Transport,
    out: &mut Vec<FieldChange>,
) {
    let (cur_url, cur_cmd, cur_args) = match cur.map(|c| &c.transport) {
        Some(Transport::Remote { url }) => (Some(url.clone()), None, None),
        Some(Transport::Local { command, args }) => {
            (None, Some(command.clone()), Some(args.clone()))
        }
        None => (None, None, None),
    };
    let text = |s: &Option<String>| s.clone().map(FieldValue::Text);
    match to {
        Transport::Remote { url } => {
            out.push(change(
                p,
                "type",
                cur.map(|_| {
                    FieldValue::Text(if cur_url.is_some() { "remote" } else { "local" }.into())
                }),
                Some(FieldValue::Text("remote".into())),
            ));
            out.push(change(
                p,
                "url",
                text(&cur_url),
                Some(FieldValue::Text(url.clone())),
            ));
            if cur_cmd.is_some() {
                out.push(change(p, "command", text(&cur_cmd), None));
            }
            if let Some(a) = cur_args {
                out.push(change(p, "args", Some(FieldValue::List(a)), None));
            }
        }
        Transport::Local { command, args } => {
            out.push(change(
                p,
                "type",
                cur.map(|_| {
                    FieldValue::Text(if cur_url.is_some() { "remote" } else { "local" }.into())
                }),
                Some(FieldValue::Text("local".into())),
            ));
            out.push(change(
                p,
                "command",
                text(&cur_cmd),
                Some(FieldValue::Text(command.clone())),
            ));
            out.push(change(
                p,
                "args",
                cur_args.map(FieldValue::List),
                Some(FieldValue::List(args.clone())),
            ));
            if cur_url.is_some() {
                out.push(change(p, "url", text(&cur_url), None));
            }
        }
    }
}

impl KiloAdapter {
    pub(crate) fn plan_write(&self, req: &PlanRequest<'_>) -> Result<PlanOutput, AdapterError> {
        let src = source_of(req.base)?;
        if detect(&src.bytes).eol_mixed() {
            return Err(lossy("line-endings"));
        }
        let (text, _) = body(src)?;
        let read = self.read(req.base)?;
        let sid = SourceId(SOURCE.into());
        match read.parse_states.get(&sid) {
            Some(ParseState::Valid | ParseState::Empty) => {}
            Some(ParseState::Ambiguous) => return Err(blocked("ambiguous-sources")),
            _ => return Err(blocked("source-malformed")),
        }
        let find = |p: &NativePointer| read.mcp.iter().find(|m| m.source == sid && &m.pointer == p);
        let mut changes = Vec::new();
        let mut preserved = Vec::new();
        let edits = match &req.intent {
            Intent::AddBinding { artifact } => {
                if !valid_name(&artifact.name) {
                    return Err(invalid("server name"));
                }
                let p = NativePointer(format!("{PREFIX}{}", artifact.name));
                if find(&p).is_some() {
                    return Err(invalid("entry exists"));
                }
                spans(text, None)?;
                changes.push(change(
                    &p,
                    ENTRY_FIELD,
                    None,
                    Some(FieldValue::Text(artifact.name.clone())),
                ));
                transport_changes(&p, None, &artifact.transport, &mut changes);
                if let Some(e) = artifact.enabled {
                    changes.push(change(&p, "enabled", None, Some(FieldValue::Bool(e))));
                }
                vec![PlannedEdit::InsertNode {
                    source: sid.clone(),
                    pointer: p,
                }]
            }
            Intent::UpdateBinding { pointer, change: c } => {
                let name = name_of(pointer)?;
                let cur = find(pointer).ok_or(invalid("entry missing"))?;
                spans(text, Some(name))?;
                if let Some(e) = c.set_enabled
                    && cur.enabled != Some(e)
                {
                    changes.push(change(
                        pointer,
                        "enabled",
                        cur.enabled.map(FieldValue::Bool),
                        Some(FieldValue::Bool(e)),
                    ));
                }
                if let Some(t) = &c.set_transport {
                    let mut tc = Vec::new();
                    transport_changes(pointer, Some(cur), t, &mut tc);
                    tc.retain(|ch| ch.before != ch.after);
                    changes.extend(tc);
                }
                preserved.clone_from(&cur.credential_refs);
                vec![PlannedEdit::SetField {
                    source: sid.clone(),
                    pointer: pointer.clone(),
                    field: "portable".into(),
                }]
            }
            Intent::DisableBinding { pointer } => {
                let name = name_of(pointer)?;
                let cur = find(pointer).ok_or(invalid("entry missing"))?;
                spans(text, Some(name))?;
                if cur.enabled != Some(false) {
                    changes.push(change(
                        pointer,
                        "enabled",
                        cur.enabled.map(FieldValue::Bool),
                        Some(FieldValue::Bool(false)),
                    ));
                }
                preserved.clone_from(&cur.credential_refs);
                vec![PlannedEdit::SetField {
                    source: sid.clone(),
                    pointer: pointer.clone(),
                    field: "enabled".into(),
                }]
            }
            Intent::RemoveBinding { pointer } => {
                let name = name_of(pointer)?;
                let cur = find(pointer).ok_or(invalid("entry missing"))?;
                spans(text, Some(name))?;
                changes.push(change(
                    pointer,
                    ENTRY_FIELD,
                    Some(FieldValue::Text(name.to_owned())),
                    None,
                ));
                match &cur.transport {
                    Transport::Remote { url } => {
                        changes.push(change(
                            pointer,
                            "url",
                            Some(FieldValue::Text(url.clone())),
                            None,
                        ));
                    }
                    Transport::Local { command, args } => {
                        changes.push(change(
                            pointer,
                            "command",
                            Some(FieldValue::Text(command.clone())),
                            None,
                        ));
                        changes.push(change(
                            pointer,
                            "args",
                            Some(FieldValue::List(args.clone())),
                            None,
                        ));
                    }
                }
                vec![PlannedEdit::RemoveNode {
                    source: sid.clone(),
                    pointer: pointer.clone(),
                }]
            }
        };
        Ok(PlanOutput {
            edits,
            preconditions: vec![Precondition {
                source: sid,
                sha256: src.sha256,
            }],
            compat: Compat::Exact,
            loss: vec![],
            changes,
            preserved,
        })
    }

    pub(crate) fn apply_write(
        &self,
        plan: &PlanOutput,
        base: &ObservationSet,
    ) -> Result<Candidate, AdapterError> {
        let src = source_of(base)?;
        if detect(&src.bytes).eol_mixed() {
            return Err(lossy("line-endings"));
        }
        let (text, bom) = body(src)?;
        let mut groups: BTreeMap<&NativePointer, Vec<&FieldChange>> = BTreeMap::new();
        for c in &plan.changes {
            groups.entry(&c.pointer).or_default().push(c);
        }
        if groups.len() != 1 {
            return Err(invalid("one entry per plan"));
        }
        let (pointer, fields) = groups
            .iter()
            .next()
            .map(|(p, f)| ((*p).clone(), f.clone()))
            .ok_or(invalid("empty plan"))?;
        let name = name_of(&pointer)?.to_owned();
        let entry = fields.iter().find(|c| c.field == ENTRY_FIELD);
        let removing = entry.is_some_and(|e| e.after.is_none());
        let adding = entry.is_some_and(|e| e.after.is_some());
        let sp = spans(text, if adding { None } else { Some(&name) })?;

        let root =
            CstRootNode::parse(text, &strict_jsonc()).map_err(|_| invalid("jsonc reparse"))?;
        let obj = root
            .object_value_or_create()
            .ok_or_else(|| lossy("<root>"))?;
        let mut flags = Vec::new();
        let envelope: Range<usize>;
        if adding {
            let mcp = obj
                .object_value_or_create("mcp")
                .ok_or_else(|| lossy("mcp"))?;
            let mut members: Vec<(&str, CstInputValue)> = Vec::new();
            let mut ty = "local";
            let mut cmd: Option<(String, Vec<String>)> = None;
            let mut url = None;
            let mut enabled = None;
            for f in &fields {
                let Some(a) = &f.after else { continue };
                match (f.field.as_str(), a) {
                    ("type", FieldValue::Text(t)) => {
                        ty = if t == "remote" { "remote" } else { "local" }
                    }
                    ("url", FieldValue::Text(u)) => url = Some(u.clone()),
                    ("command", FieldValue::Text(c)) => {
                        cmd.get_or_insert((String::new(), Vec::new())).0 = c.clone();
                    }
                    ("args", FieldValue::List(l)) => {
                        cmd.get_or_insert((String::new(), Vec::new())).1 = l.clone();
                    }
                    ("enabled", FieldValue::Bool(b)) => enabled = Some(*b),
                    _ => {}
                }
            }
            members.push(("type", CstInputValue::String(ty.to_owned())));
            if let Some(u) = url {
                members.push(("url", CstInputValue::String(u)));
            }
            if let Some((c, a)) = cmd {
                members.push(("command", command_array(&c, &a)));
            }
            if let Some(e) = enabled {
                members.push(("enabled", CstInputValue::Bool(e)));
            }
            mcp.append(&name, input_of(&members));
            envelope = sp.append.clone();
        } else if removing {
            let mcp = obj.object_value("mcp").ok_or_else(|| lossy("mcp"))?;
            let p = mcp.get(&name).ok_or_else(|| invalid("entry missing"))?;
            p.remove();
            if sp.comment_above {
                flags.push(ApplyFlag::CommentKept {
                    pointer: pointer.clone(),
                });
            }
            envelope = sp.removal.clone().ok_or_else(|| invalid("entry missing"))?;
        } else {
            let mcp = obj.object_value("mcp").ok_or_else(|| lossy("mcp"))?;
            let entry_obj = mcp
                .get(&name)
                .and_then(|p| p.object_value())
                .ok_or_else(|| lossy("mcp"))?;
            for f in &fields {
                match &f.after {
                    None => {
                        if f.field == "args" {
                            continue; // part of the command array
                        }
                        if let Some(p) = entry_obj.get(&f.field) {
                            p.remove();
                        }
                    }
                    Some(a) => set_member(&entry_obj, &f.field, a, &fields),
                }
            }
            envelope = sp.entry_content.clone().ok_or_else(|| lossy("mcp"))?;
        }
        let mut bytes = src.bytes[..bom].to_vec();
        bytes.extend_from_slice(root.to_string().as_bytes());
        Ok(Candidate {
            files: vec![CandidateFile {
                source: SourceId(SOURCE.into()),
                bytes,
                envelope: vec![envelope.start + bom..envelope.end + bom],
            }],
            flags,
        })
    }

    pub(crate) fn verify_write(
        &self,
        plan: &PlanOutput,
        reread: &ObservationSet,
    ) -> Result<Verification, AdapterError> {
        let out = self.read(reread)?;
        let state_ok = matches!(
            out.parse_states.get(&SourceId(SOURCE.into())),
            Some(ParseState::Valid | ParseState::Empty)
        );
        Ok(Verification {
            reread_matches_plan: state_ok && changes_hold(&plan.changes, &out),
            findings: out.warnings,
        })
    }
}

/// Sets one member of an entry object, replacing the value in place when it exists.
fn set_member(o: &CstObject, field: &str, v: &FieldValue, all: &[&FieldChange]) {
    let input = match (field, v) {
        ("command", FieldValue::Text(c)) => {
            // the command array holds the program and its arguments
            let args = all
                .iter()
                .find(|f| f.field == "args")
                .and_then(|f| match &f.after {
                    Some(FieldValue::List(l)) => Some(l.clone()),
                    _ => None,
                })
                .unwrap_or_default();
            command_array(c, &args)
        }
        ("args", FieldValue::List(a)) => {
            if all
                .iter()
                .any(|f| f.field == "command" && f.after.is_some())
            {
                return; // written together with the command
            }
            // only the arguments changed: keep the program, which is the first element
            let program = o
                .get("command")
                .and_then(|p| p.array_value())
                .and_then(|arr| {
                    arr.elements()
                        .first()
                        .and_then(|n| n.as_string_lit())
                        .map(|s| s.decoded_value().unwrap_or_default())
                })
                .unwrap_or_default();
            command_array(&program, a)
        }
        (_, FieldValue::Bool(b)) => CstInputValue::Bool(*b),
        (_, FieldValue::Text(t)) => CstInputValue::String(t.clone()),
        (_, FieldValue::List(l)) => {
            CstInputValue::Array(l.iter().cloned().map(CstInputValue::String).collect())
        }
    };
    let field = if field == "args" { "command" } else { field };
    match o.get(field) {
        Some(p) => p.set_value(input),
        None => {
            o.append(field, input);
        }
    }
}
