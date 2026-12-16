//! Planner and applier of the Codex TOML source (AMS-D40): add, update, disable and remove one
//! `[mcp_servers.<name>]` table while every other byte survives.
//!
//! * Add and update go through `toml_edit` (decor-preserving value replacement; a new table is
//!   appended). Their result is checked against an envelope derived by a separate line scan.
//! * Remove is a text edit over the line ranges of the table and its sub-tables, so the comment
//!   lines directly above the table stay in the file; the plan then carries the kept-comment flag
//!   (AMS-D28).
//! * A mixed-EOL file, an inline or dotted server and a duplicate key block the write (AMS-ADP-010).
//! * Credential bindings (`env`, `env_vars`, `bearer_token_env_var`, headers) are never edited.
//!
//! Candidate bytes keep the byte-order mark, the dominant line ending and the final-newline state.

#![allow(clippy::single_range_in_vec_init)] // one envelope range per edit

use std::collections::BTreeMap;
use std::ops::Range;

use ams_adapter_api::error::{AdapterError, BoundedName};
use ams_adapter_api::model::*;
use ams_adapter_api::text::{detect, restore};
use ams_adapter_api::verify::{ENTRY_FIELD, changes_hold};
use toml_edit::{Array, DocumentMut, Item, Key, Table, Value, value};

use crate::{CodexAdapter, SOURCE, credentials, string_list};

const PREFIX: &str = "mcp_servers.";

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

fn source_of(base: &ObservationSet) -> Result<&ObservedSource, AdapterError> {
    let src = base
        .get(&SourceId(SOURCE.into()))
        .ok_or(blocked("source-missing"))?;
    if src.state != ReadState::Present {
        return Err(blocked("source-missing"));
    }
    Ok(src)
}

fn body(src: &ObservedSource) -> Result<&str, AdapterError> {
    let b = src
        .bytes
        .strip_prefix(&[0xEF, 0xBB, 0xBF])
        .unwrap_or(&src.bytes);
    std::str::from_utf8(b).map_err(|_| invalid("utf8"))
}

fn name_of(pointer: &NativePointer) -> Result<&str, AdapterError> {
    pointer
        .0
        .strip_prefix(PREFIX)
        .filter(|n| !n.is_empty())
        .ok_or(AdapterError::Internal {
            site: "codex.pointer",
        })
}

fn valid_name(n: &str) -> bool {
    !n.is_empty() && n.chars().count() <= 64 && n.chars().all(|c| !c.is_control())
}

// ------------------------------------------------------------------------------- line scanner

struct Line {
    start: usize,
    end: usize,
    /// Key path of a `[table]` header line; `None` for every other line (and for `[[array]]`).
    header: Option<Vec<String>>,
    comment_only: bool,
}

/// Splits the text into lines and finds the table headers, tracking strings and bracket depth so
/// a `[` inside a multi-line array or string is not taken for a header.
fn scan(text: &str) -> Vec<Line> {
    #[derive(Clone, Copy, PartialEq)]
    enum S {
        Code,
        Basic,
        Literal,
        MlBasic,
        MlLiteral,
    }
    let b = text.as_bytes();
    let mut lines = Vec::new();
    let mut state = S::Code;
    let mut depth: i32 = 0;
    let mut i = 0;
    while i < b.len() {
        let start = i;
        let depth_at_start = depth;
        let state_at_start = state;
        let mut comment_at: Option<usize> = None;
        // lex one line
        while i < b.len() {
            let c = b[i];
            match state {
                S::Code => match c {
                    b'#' => {
                        comment_at = Some(i);
                        while i < b.len() && b[i] != b'\n' {
                            i += 1;
                        }
                        continue;
                    }
                    b'"' => {
                        if b[i..].starts_with(b"\"\"\"") {
                            state = S::MlBasic;
                            i += 3;
                            continue;
                        }
                        state = S::Basic;
                    }
                    b'\'' => {
                        if b[i..].starts_with(b"'''") {
                            state = S::MlLiteral;
                            i += 3;
                            continue;
                        }
                        state = S::Literal;
                    }
                    b'[' | b'{' => depth += 1,
                    b']' | b'}' => depth -= 1,
                    _ => {}
                },
                S::Basic => match c {
                    b'\\' => i += 1,
                    b'"' => state = S::Code,
                    _ => {}
                },
                S::Literal => {
                    if c == b'\'' {
                        state = S::Code;
                    }
                }
                S::MlBasic => match c {
                    b'\\' => i += 1,
                    b'"' if b[i..].starts_with(b"\"\"\"") => {
                        state = S::Code;
                        i += 3;
                        continue;
                    }
                    _ => {}
                },
                S::MlLiteral => {
                    if c == b'\'' && b[i..].starts_with(b"'''") {
                        state = S::Code;
                        i += 3;
                        continue;
                    }
                }
            }
            if c == b'\n' {
                i += 1;
                break;
            }
            i += 1;
        }
        // a single-line string cannot continue past the line
        if matches!(state, S::Basic | S::Literal) {
            state = S::Code;
        }
        let end = i.min(b.len());
        let raw = &text[start..end];
        let code_part = comment_at.map_or(raw, |c| &text[start..c.max(start)]);
        let trimmed = code_part.trim();
        let header = if depth_at_start == 0
            && state_at_start == S::Code
            && trimmed.starts_with('[')
            && !trimmed.starts_with("[[")
            && trimmed.ends_with(']')
        {
            let inner = &trimmed[1..trimmed.len() - 1];
            Key::parse(inner)
                .ok()
                .map(|ks| ks.iter().map(|k| k.get().to_owned()).collect::<Vec<_>>())
        } else {
            None
        };
        let comment_only = depth_at_start == 0
            && state_at_start == S::Code
            && comment_at.is_some()
            && trimmed.is_empty();
        lines.push(Line {
            start,
            end,
            header,
            comment_only,
        });
    }
    lines
}

/// Start of the comment lines directly above line `idx` (the comments that belong to it).
fn attached_start(lines: &[Line], idx: usize) -> usize {
    let mut s = idx;
    while s > 0 && lines[s - 1].comment_only {
        s -= 1;
    }
    lines[s].start
}

/// The line ranges of `[mcp_servers.<name>]` and of every sub-table, and the ranges of the comment
/// groups attached to their headers. A block runs from its header to the comments attached to the
/// next header (or the end of the file).
struct Blocks {
    /// `[header .. next)`; the first is the main table when it exists in table form.
    ranges: Vec<Range<usize>>,
    main: Option<Range<usize>>,
    attached_comments: bool,
}

fn blocks(text: &str, name: &str) -> Blocks {
    let lines = scan(text);
    let mut ranges = Vec::new();
    let mut main = None;
    let mut attached_comments = false;
    for (idx, l) in lines.iter().enumerate() {
        let Some(path) = &l.header else { continue };
        if path.len() < 2 || path[0] != "mcp_servers" || path[1] != name {
            continue;
        }
        let next = lines[idx + 1..]
            .iter()
            .position(|n| n.header.is_some())
            .map(|p| idx + 1 + p);
        // the block ends where the comments attached to the next header begin (or at the end of
        // the file); comment lines after its last content stay in the file
        let limit = next.map_or(text.len(), |n| attached_start(&lines, n));
        let mut e = lines
            .iter()
            .rposition(|x| x.start < limit)
            .map_or(idx + 1, |p| p + 1)
            .max(idx + 1);
        while e > idx + 1
            && (lines[e - 1].comment_only
                || text[lines[e - 1].start..lines[e - 1].end].trim().is_empty())
        {
            e -= 1;
        }
        let content_end = lines[e - 1].end.min(limit);
        let tail_has_comment = lines[e..]
            .iter()
            .take_while(|x| x.start < limit)
            .any(|x| x.comment_only);
        let end = if tail_has_comment {
            attached_comments = true;
            content_end
        } else {
            limit
        };
        let r = l.start..end.max(l.end);
        if path.len() == 2 {
            main = Some(r.clone());
        }
        if attached_start(&lines, idx) < l.start {
            attached_comments = true;
        }
        ranges.push(r);
    }
    Blocks {
        ranges,
        main,
        attached_comments,
    }
}

/// A block that runs to the end of the file also takes the blank lines directly above it, and the line
/// break of the last remaining line when the file has no final newline, so the file keeps its
/// final-newline state and no stray blank line is left.
fn tidy_end_of_file(text: &str, mut ranges: Vec<Range<usize>>) -> Vec<Range<usize>> {
    ranges.sort_by_key(|r| (r.start, r.end));
    let mut merged: Vec<Range<usize>> = Vec::new();
    for r in ranges {
        match merged.last_mut() {
            Some(l) if r.start <= l.end => l.end = l.end.max(r.end),
            _ => merged.push(r),
        }
    }
    let Some(last) = merged.last_mut() else {
        return merged;
    };
    if last.end != text.len() {
        return merged;
    }
    while last.start > 0 {
        let before = &text[..last.start];
        let prev_start = before[..before.len() - 1].rfind('\n').map_or(0, |i| i + 1);
        if before[prev_start..].trim().is_empty() {
            last.start = prev_start;
        } else {
            break;
        }
    }
    if !text.ends_with('\n') {
        if text[..last.start].ends_with("\r\n") {
            last.start -= 2;
        } else if text[..last.start].ends_with('\n') {
            last.start -= 1;
        }
    }
    merged
}

// ----------------------------------------------------------------------------------- values

fn text_of(item: Option<&Item>) -> Option<String> {
    item.and_then(Item::as_str).map(str::to_owned)
}

fn list_value(a: &[String]) -> Value {
    let mut arr = Array::new();
    for s in a {
        arr.push(s.as_str());
    }
    Value::Array(arr)
}

struct Current {
    enabled: Option<bool>,
    url: Option<String>,
    command: Option<String>,
    args: Option<Vec<String>>,
    creds: Vec<CredentialRef>,
}

fn current_of(doc: &DocumentMut, name: &str) -> Result<Current, AdapterError> {
    let servers = doc.get("mcp_servers").and_then(Item::as_table_like).ok_or(
        AdapterError::ValidationFailed {
            rule: "entry missing",
        },
    )?;
    let item = servers.get(name).ok_or(AdapterError::ValidationFailed {
        rule: "entry missing",
    })?;
    // only the plain `[mcp_servers.<name>]` table form is edited in place
    let t = item.as_table().ok_or_else(|| lossy("mcp_servers"))?;
    if t.is_dotted() {
        return Err(lossy("mcp_servers"));
    }
    Ok(Current {
        enabled: t.get("enabled").and_then(Item::as_bool),
        url: text_of(t.get("url")),
        command: text_of(t.get("command")),
        args: t.get("args").map(|a| string_list(Some(a))),
        creds: credentials(t),
    })
}

fn change(
    pointer: &NativePointer,
    field: &str,
    before: Option<FieldValue>,
    after: Option<FieldValue>,
) -> FieldChange {
    FieldChange {
        pointer: pointer.clone(),
        field: field.to_owned(),
        before,
        after,
    }
}

fn transport_changes(
    p: &NativePointer,
    cur: Option<&Current>,
    to: &Transport,
    out: &mut Vec<FieldChange>,
) {
    let t = |s: &Option<String>| s.clone().map(FieldValue::Text);
    match to {
        Transport::Remote { url } => {
            out.push(change(
                p,
                "url",
                cur.and_then(|c| t(&c.url)),
                Some(FieldValue::Text(url.clone())),
            ));
            if let Some(c) = cur {
                if c.command.is_some() {
                    out.push(change(p, "command", t(&c.command), None));
                }
                if let Some(a) = &c.args {
                    out.push(change(p, "args", Some(FieldValue::List(a.clone())), None));
                }
            }
        }
        Transport::Local { command, args } => {
            out.push(change(
                p,
                "command",
                cur.and_then(|c| t(&c.command)),
                Some(FieldValue::Text(command.clone())),
            ));
            out.push(change(
                p,
                "args",
                cur.and_then(|c| c.args.clone()).map(FieldValue::List),
                Some(FieldValue::List(args.clone())),
            ));
            if let Some(c) = cur
                && c.url.is_some()
            {
                out.push(change(p, "url", t(&c.url), None));
            }
        }
    }
}

// ------------------------------------------------------------------------------------ planner

impl CodexAdapter {
    pub(crate) fn plan_write(&self, req: &PlanRequest<'_>) -> Result<PlanOutput, AdapterError> {
        let src = source_of(req.base)?;
        if detect(&src.bytes).eol_mixed() {
            return Err(lossy("line-endings"));
        }
        let text = body(src)?;
        let doc = text
            .parse::<DocumentMut>()
            .map_err(|_| invalid("toml reparse"))?;
        let sid = SourceId(SOURCE.into());
        let mut changes = Vec::new();
        let mut preserved = Vec::new();
        let edits = match &req.intent {
            Intent::AddBinding { artifact } => {
                if !valid_name(&artifact.name) {
                    return Err(invalid("server name"));
                }
                let exists = doc
                    .get("mcp_servers")
                    .and_then(Item::as_table_like)
                    .is_some_and(|t| t.contains_key(&artifact.name));
                if exists {
                    return Err(invalid("entry exists"));
                }
                if doc
                    .get("mcp_servers")
                    .is_some_and(|i| i.as_table().is_none_or(Table::is_dotted))
                {
                    return Err(lossy("mcp_servers"));
                }
                let p = NativePointer(format!("{PREFIX}{}", artifact.name));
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
                let cur = current_of(&doc, name)?;
                if blocks(text, name).main.is_none() {
                    return Err(lossy("mcp_servers"));
                }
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
                    transport_changes(pointer, Some(&cur), t, &mut changes);
                    // drop the entries that do not change
                    changes.retain(|ch| ch.before != ch.after);
                }
                preserved = cur.creds;
                vec![PlannedEdit::SetField {
                    source: sid.clone(),
                    pointer: pointer.clone(),
                    field: "portable".into(),
                }]
            }
            Intent::DisableBinding { pointer } => {
                let name = name_of(pointer)?;
                let cur = current_of(&doc, name)?;
                if blocks(text, name).main.is_none() {
                    return Err(lossy("mcp_servers"));
                }
                if cur.enabled != Some(false) {
                    changes.push(change(
                        pointer,
                        "enabled",
                        cur.enabled.map(FieldValue::Bool),
                        Some(FieldValue::Bool(false)),
                    ));
                }
                preserved = cur.creds;
                vec![PlannedEdit::SetField {
                    source: sid.clone(),
                    pointer: pointer.clone(),
                    field: "enabled".into(),
                }]
            }
            Intent::RemoveBinding { pointer } => {
                let name = name_of(pointer)?;
                let cur = current_of(&doc, name)?;
                if blocks(text, name).main.is_none() {
                    return Err(lossy("mcp_servers"));
                }
                changes.push(change(
                    pointer,
                    ENTRY_FIELD,
                    Some(FieldValue::Text(name.to_owned())),
                    None,
                ));
                if let Some(u) = &cur.url {
                    changes.push(change(
                        pointer,
                        "url",
                        Some(FieldValue::Text(u.clone())),
                        None,
                    ));
                }
                if let Some(cmd) = &cur.command {
                    changes.push(change(
                        pointer,
                        "command",
                        Some(FieldValue::Text(cmd.clone())),
                        None,
                    ));
                }
                if let Some(a) = &cur.args {
                    changes.push(change(
                        pointer,
                        "args",
                        Some(FieldValue::List(a.clone())),
                        None,
                    ));
                }
                // the credential bindings leave with the entry; they are named, never shown
                preserved = Vec::new();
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
        let text = body(src)?;
        let len = src.bytes.len();
        let bom = src.bytes.len() - text.len();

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

        let mut flags = Vec::new();
        let (bytes, envelope): (Vec<u8>, Vec<Range<usize>>) = match entry {
            Some(e) if e.after.is_none() => {
                // remove: delete the table and its sub-tables, keep the comments above them
                let mut b = blocks(text, &name);
                if b.ranges.is_empty() || b.main.is_none() {
                    return Err(lossy("mcp_servers"));
                }
                b.ranges = tidy_end_of_file(text, std::mem::take(&mut b.ranges));
                if b.attached_comments {
                    flags.push(ApplyFlag::CommentKept {
                        pointer: pointer.clone(),
                    });
                }
                let mut out = String::with_capacity(text.len());
                let mut cursor = 0;
                for r in &b.ranges {
                    // ranges can overlap after the end-of-file tidy: never go back
                    if r.start > cursor {
                        out.push_str(&text[cursor..r.start]);
                    }
                    cursor = cursor.max(r.end);
                }
                out.push_str(&text[cursor..]);
                let mut bytes = src.bytes[..bom].to_vec();
                bytes.extend_from_slice(out.as_bytes());
                let env = b
                    .ranges
                    .iter()
                    .map(|r| r.start + bom..r.end + bom)
                    .collect();
                (bytes, env)
            }
            Some(_) => {
                // add: render the new table on its own and append it at the end of the text, so
                // the result is a pure append whatever follows the other server tables
                let mut t = Table::new();
                for f in &fields {
                    let Some(after) = &f.after else { continue };
                    match (f.field.as_str(), after) {
                        ("url", FieldValue::Text(u)) => t["url"] = value(u.as_str()),
                        ("command", FieldValue::Text(c)) => t["command"] = value(c.as_str()),
                        ("args", FieldValue::List(a)) if !a.is_empty() => {
                            t["args"] = Item::Value(list_value(a));
                        }
                        ("enabled", FieldValue::Bool(b)) => t["enabled"] = value(*b),
                        _ => {}
                    }
                }
                let mut parent = Table::new();
                parent.set_implicit(true);
                parent.insert(&name, Item::Table(t));
                let mut snippet_doc = DocumentMut::new();
                snippet_doc.insert("mcp_servers", Item::Table(parent));
                let snippet = snippet_doc.to_string();
                let mut out = text.to_owned();
                if out.trim().is_empty() {
                    out = snippet;
                    let mut bytes = src.bytes[..bom].to_vec();
                    bytes.extend_from_slice(out.as_bytes());
                    (bytes, vec![len..len])
                } else {
                    if !out.ends_with('\n') {
                        out.push('\n');
                    }
                    if !out.ends_with("\n\n") && !out.ends_with("\r\n\r\n") {
                        out.push('\n');
                    }
                    out.push_str(&snippet);
                    (restore(&src.bytes, &out), vec![len..len])
                }
            }
            None => {
                // update: replace values inside the main table; add a missing key at its end
                let b = blocks(text, &name);
                let main = b.main.ok_or_else(|| lossy("mcp_servers"))?;
                let mut doc = text
                    .parse::<DocumentMut>()
                    .map_err(|_| invalid("toml reparse"))?;
                let t = doc
                    .get_mut("mcp_servers")
                    .and_then(|s| s.get_mut(name.as_str()))
                    .and_then(Item::as_table_mut)
                    .ok_or_else(|| lossy("mcp_servers"))?;
                for f in &fields {
                    match &f.after {
                        None => {
                            t.remove(&f.field);
                        }
                        Some(v) => {
                            let new = match v {
                                FieldValue::Bool(b) => Value::from(*b),
                                FieldValue::Text(s) => Value::from(s.as_str()),
                                FieldValue::List(a) => list_value(a),
                            };
                            set_keeping_decor(t, &f.field, new);
                        }
                    }
                }
                let bytes = restore(&src.bytes, &doc.to_string());
                (bytes, vec![main.start + bom..main.end + bom])
            }
        };
        Ok(Candidate {
            files: vec![CandidateFile {
                source: SourceId(SOURCE.into()),
                bytes,
                envelope,
            }],
            flags,
        })
    }

    pub(crate) fn verify_write(
        &self,
        plan: &PlanOutput,
        reread: &ObservationSet,
    ) -> Result<Verification, AdapterError> {
        use ams_adapter_api::Reader;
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

fn set_keeping_decor(t: &mut Table, key: &str, mut v: Value) {
    if let Some(slot) = t.get_mut(key) {
        if let Some(old) = slot.as_value() {
            *v.decor_mut() = old.decor().clone();
        }
        *slot = Item::Value(v);
    } else {
        t.insert(key, Item::Value(v));
    }
}
