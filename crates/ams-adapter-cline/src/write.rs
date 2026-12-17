//! Planner and applier of the Cline settings file `cline_mcp_settings.json` (AMS-D40): add, update,
//! disable and remove one entry of the top-level `mcpServers` object through `jsonc-parser` CST
//! edits.
//!
//! An entry holds a `transport` object (`type`, `command`, `args`, `env` or `url`, `headers`) and
//! an optional `disabled` flag. The file may hold members other than the servers, so only the
//! text of the top-level `mcpServers` object (or, when the member is absent, the member itself)
//! may change; every other byte of the file stays, and the envelope of each candidate is derived
//! from the AST of the original so core checks it independently. Therefore:
//!
//! * every plan carries a hash precondition on the file and the plan warning that the client
//!   saves this file on its own, and the applier refuses a base whose hash differs from the plan's;
//! * only the current settings source is a write target. The two older locations and the state
//!   declaration are never targets, and an entry that exists only in an older file is missing for
//!   the plan (AMS-D118);
//! * `enabled` is spelled `disabled`, inverted; a new entry names its transport with `type`, and a
//!   change of kind replaces the `type` member in place;
//! * a linked file, a duplicate key, mixed line endings, an older flat entry and any file the
//!   strict reader rejects block every write;
//! * credential bindings (`env`, `headers`) and every unknown member are never edited.
#![allow(clippy::single_range_in_vec_init, clippy::needless_late_init)] // one envelope range per edit

use std::collections::BTreeMap;
use std::ops::Range;

use ams_adapter_api::Reader;
use ams_adapter_api::error::{AdapterError, BoundedName, ErrorCode, SafeWarning};
use ams_adapter_api::model::*;
use ams_adapter_api::text::detect;
use ams_adapter_api::verify::{ENTRY_FIELD, changes_hold};
use jsonc_parser::ast::{Object, Value as Ast};
use jsonc_parser::cst::{CstInputValue, CstObject, CstRootNode};
use jsonc_parser::{CollectOptions, parse_to_ast};

use crate::{ClineAdapter, SOURCE, strict_json};

const PREFIX: &str = "mcpServers.";
/// Spelling of the `type` member for a new entry.
const TYPE_LOCAL: &str = "stdio";
const TYPE_REMOTE: &str = "streamableHttp";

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

/// The plan warning: the client writes this file through a temporary sibling and, when it starts,
/// copies settings from the two older locations into it, so a change made here can be merged with
/// or replaced by the client's next save.
fn save_warning() -> SafeWarning {
    SafeWarning {
        code: ErrorCode::ExternalChange,
        subject: Some(BoundedName::new("client-saves-file")),
        diag: None,
    }
}

fn name_of(p: &NativePointer) -> Result<&str, AdapterError> {
    p.0.strip_prefix(PREFIX)
        .filter(|n| !n.is_empty())
        .ok_or(AdapterError::Internal {
            site: "cline.pointer",
        })
}
fn valid_name(n: &str) -> bool {
    !n.is_empty() && n.chars().count() <= 64 && n.chars().all(|c| !c.is_control())
}

/// The one file a write may target: the current settings file, read as the user source. A linked
/// file is never written through (AMS-D38).
fn source_of(base: &ObservationSet) -> Result<&ObservedSource, AdapterError> {
    let src = base
        .get(&SourceId(SOURCE.into()))
        .filter(|o| o.state == ReadState::Present)
        .ok_or(blocked("source-missing"))?;
    if src.linked {
        return Err(blocked("linked-source"));
    }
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
    /// Where an appended entry may land inside `mcpServers`, or inside the root when the member
    /// is absent.
    append: Range<usize>,
    /// Range of the whole entry value (the server object content), for an update.
    entry_content: Option<Range<usize>>,
    /// Range a removal may touch: from the end of the previous sibling to the start of the next.
    removal: Option<Range<usize>>,
}

/// Where an appended member may land in an object: after its last member up to the closing brace.
/// An object written on one line is expanded to several lines by the edit, which changes the text
/// right after the opening brace too, so its whole interior is the envelope.
fn append_range(text: &str, o: &Object<'_>) -> Range<usize> {
    let interior = o.range.start + 1..o.range.end.saturating_sub(1);
    if !text.get(interior.clone()).unwrap_or("").contains('\n') {
        return interior;
    }
    o.properties.last().map_or(interior.start, |p| p.range.end)..interior.end
}

fn spans(text: &str, name: Option<&str>) -> Result<Spans, AdapterError> {
    let parsed = parse_to_ast(text, &CollectOptions::default(), &strict_json())
        .map_err(|_| invalid("json reparse"))?;
    let root = match parsed.value {
        Some(Ast::Object(o)) => o,
        None => {
            return Ok(Spans {
                append: 0..text.len(),
                entry_content: None,
                removal: None,
            });
        }
        Some(_) => return Err(lossy("<root>")),
    };
    let root_append = append_range(text, &root);
    let Some(servers_prop) = prop(&root, "mcpServers") else {
        return Ok(Spans {
            append: root_append,
            entry_content: None,
            removal: None,
        });
    };
    let Ast::Object(servers) = &servers_prop.value else {
        return Err(lossy("mcpServers"));
    };
    let append = append_range(text, servers);
    let mut entry_content = None;
    let mut removal = None;
    if let Some(n) = name {
        let idx = servers
            .properties
            .iter()
            .position(|p| p.name.as_str() == n)
            .ok_or(invalid("entry missing"))?;
        let p = &servers.properties[idx];
        if let Ast::Object(o) = &p.value {
            entry_content = Some(o.range.start + 1..o.range.end.saturating_sub(1));
        }
        let from = if idx == 0 {
            servers.range.start + 1
        } else {
            servers.properties[idx - 1].range.end
        };
        let to = servers
            .properties
            .get(idx + 1)
            .map_or(servers.range.end.saturating_sub(1), |q| q.range.start);
        removal = Some(from..to);
    }
    Ok(Spans {
        append,
        entry_content,
        removal,
    })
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

/// The `type` member of the `transport` object of the entry, as written, when it is a string.
fn type_of(text: &str, name: &str) -> Option<String> {
    let parsed = parse_to_ast(text, &CollectOptions::default(), &strict_json()).ok()?;
    let Some(Ast::Object(root)) = parsed.value else {
        return None;
    };
    let Ast::Object(servers) = &prop(&root, "mcpServers")?.value else {
        return None;
    };
    let Ast::Object(entry) = &prop(servers, name)?.value else {
        return None;
    };
    let Ast::Object(t) = &prop(entry, "transport")?.value else {
        return None;
    };
    match &prop(t, "type")?.value {
        Ast::StringLit(s) => Some(s.value.to_string()),
        _ => None,
    }
}

/// True when the entry has a `transport` object, so an edit of the transport has a place to go.
fn has_transport(text: &str, name: &str) -> bool {
    let Ok(parsed) = parse_to_ast(text, &CollectOptions::default(), &strict_json()) else {
        return false;
    };
    let Some(Ast::Object(root)) = parsed.value else {
        return false;
    };
    let Some(Ast::Object(servers)) = prop(&root, "mcpServers").map(|p| &p.value) else {
        return false;
    };
    let Some(Ast::Object(entry)) = prop(servers, name).map(|p| &p.value) else {
        return false;
    };
    matches!(
        prop(entry, "transport").map(|p| &p.value),
        Some(Ast::Object(_))
    )
}

/// The semantic changes of a transport. A new entry carries `type` and `url`, or `type`, `command`
/// and `args`. An entry that changes its kind gets the `type` of the new kind in place of the one
/// it carried (`cur_type`, when it carried one); an entry that keeps its kind keeps its `type`
/// spelling.
fn transport_changes(
    p: &NativePointer,
    cur: Option<&McpArtifact>,
    cur_type: Option<&str>,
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
    let new_type = match to {
        Transport::Remote { .. } => TYPE_REMOTE,
        Transport::Local { .. } => TYPE_LOCAL,
    };
    let kind_changes = match (cur, to) {
        (None, _) => true,
        (Some(_), Transport::Remote { .. }) => cur_cmd.is_some(),
        (Some(_), Transport::Local { .. }) => cur_url.is_some(),
    };
    if kind_changes && (cur.is_none() || cur_type.is_some()) {
        out.push(change(
            p,
            "type",
            cur_type.map(|t| FieldValue::Text(t.to_owned())),
            Some(FieldValue::Text(new_type.to_owned())),
        ));
    }
    match to {
        Transport::Remote { url } => {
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
/// A repeated key makes the client's last-wins reading differ from any single edit.
fn reject_duplicates(read: &ReadOutput, sid: &SourceId) -> Result<(), AdapterError> {
    if read
        .notes
        .iter()
        .any(|n| &n.source == sid && n.note == ArtifactNote::DuplicateKey)
    {
        return Err(lossy("duplicate-key"));
    }
    Ok(())
}

impl ClineAdapter {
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
            _ => return Err(blocked("source-malformed")),
        }
        reject_duplicates(&read, &sid)?;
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
                if let Some(e) = artifact.enabled {
                    changes.push(change(&p, "enabled", None, Some(FieldValue::Bool(e))));
                }
                transport_changes(&p, None, None, &artifact.transport, &mut changes);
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
                    if !has_transport(text, name) {
                        return Err(lossy("transport"));
                    }
                    let mut tc = Vec::new();
                    let cur_type = type_of(text, name);
                    transport_changes(pointer, Some(cur), cur_type.as_deref(), t, &mut tc);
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
            loss: vec![save_warning()],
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
        // a file that changed since the plan was made is never edited
        let sid = SourceId(SOURCE.into());
        if !plan
            .preconditions
            .iter()
            .any(|c| c.source == sid && c.sha256 == src.sha256)
        {
            return Err(AdapterError::ExternalChange {
                source_id: BoundedName::new(SOURCE),
            });
        }
        if detect(&src.bytes).eol_mixed() {
            return Err(lossy("line-endings"));
        }
        let (text, bom) = body(src)?;
        reject_duplicates(&self.read(base)?, &sid)?;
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

        let root = CstRootNode::parse(text, &strict_json()).map_err(|_| invalid("json reparse"))?;
        let obj = root
            .object_value_or_create()
            .ok_or_else(|| lossy("<root>"))?;
        let flags = Vec::new();
        let envelope: Range<usize>;
        if adding {
            let servers = obj
                .object_value_or_create("mcpServers")
                .ok_or_else(|| lossy("mcpServers"))?;
            // the flag first, then the transport object, as the client writes them
            let mut members: Vec<(String, CstInputValue)> = Vec::new();
            if let Some(Some(FieldValue::Bool(e))) = fields
                .iter()
                .find(|f| f.field == "enabled")
                .map(|f| &f.after)
            {
                members.push(("disabled".into(), CstInputValue::Bool(!*e)));
            }
            let mut t: Vec<(String, CstInputValue)> = Vec::new();
            // the transport members in the order the client writes them
            for key in ["type", "url", "command", "args"] {
                let Some(f) = fields.iter().find(|f| f.field == key) else {
                    continue;
                };
                match &f.after {
                    Some(FieldValue::Text(v)) => {
                        t.push((key.into(), CstInputValue::String(v.clone())))
                    }
                    Some(FieldValue::List(l)) => t.push((key.into(), string_array(l))),
                    _ => {}
                }
            }
            members.push(("transport".into(), CstInputValue::Object(t)));
            servers.append(&name, CstInputValue::Object(members));
            envelope = sp.append.clone();
        } else if removing {
            let servers = obj
                .object_value("mcpServers")
                .ok_or_else(|| lossy("mcpServers"))?;
            let p = servers.get(&name).ok_or_else(|| invalid("entry missing"))?;
            p.remove();
            envelope = sp.removal.clone().ok_or_else(|| invalid("entry missing"))?;
        } else {
            let servers = obj
                .object_value("mcpServers")
                .ok_or_else(|| lossy("mcpServers"))?;
            let entry_obj = servers
                .get(&name)
                .and_then(|p| p.object_value())
                .ok_or_else(|| lossy("mcpServers"))?;
            let transport = entry_obj.object_value("transport");
            for f in &fields {
                if f.before == f.after {
                    continue; // a field that keeps its value is not rendered again
                }
                if f.field == "enabled" {
                    if let Some(FieldValue::Bool(e)) = &f.after {
                        set_member(&entry_obj, "disabled", &FieldValue::Bool(!*e));
                    }
                    continue;
                }
                let t = transport.as_ref().ok_or_else(|| lossy("transport"))?;
                match &f.after {
                    None => {
                        if let Some(p) = t.get(&f.field) {
                            p.remove();
                        }
                    }
                    Some(a) => set_member(t, &f.field, a),
                }
            }
            envelope = sp
                .entry_content
                .clone()
                .ok_or_else(|| lossy("mcpServers"))?;
        }
        let mut bytes = src.bytes[..bom].to_vec();
        bytes.extend_from_slice(root.to_string().as_bytes());
        Ok(Candidate {
            files: vec![CandidateFile {
                source: sid,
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

/// Sets one member of an object, replacing the value in place when it exists.
fn set_member(o: &CstObject, field: &str, v: &FieldValue) {
    let input = match v {
        FieldValue::Bool(b) => CstInputValue::Bool(*b),
        FieldValue::Text(t) => CstInputValue::String(t.clone()),
        FieldValue::List(l) => string_array(l),
    };
    match o.get(field) {
        Some(p) => p.set_value(input),
        None => {
            o.append(field, input);
        }
    }
}

fn string_array(l: &[String]) -> CstInputValue {
    CstInputValue::Array(l.iter().cloned().map(CstInputValue::String).collect())
}
