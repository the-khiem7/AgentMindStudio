//! Shared read of JSON and JSONC MCP files (Kiro, Copilot CLI, Copilot in VS Code, Kilo). One
//! parser builds a small tree that keeps duplicate keys (a `serde_json::Value` would drop them),
//! and one function turns a servers object into `McpArtifact`s described by a `Layout`.
//! Credential values are never copied: only reference names and key names leave this module.
use crate::error::{ErrorCode, ParseDiag, SafeWarning, line_col};
use crate::model::{
    ArtifactNote, CredentialForm, CredentialRef, EntryState, McpArtifact, NativePointer,
    ObservationSet, ObservedSource, ParseState, ReadOutput, ReadState, SourceId, SourceNote,
    Transport,
};
use jsonc_parser::ParseOptions;
use jsonc_parser::ast::{ObjectPropName, Value};

/// A parsed JSON value. Objects keep their keys in file order, duplicates included.
#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Num(String),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    /// The value of the last member named `key` (the one a typical parser keeps).
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Self::Obj(m) => m.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }
    pub fn as_arr(&self) -> Option<&[Json]> {
        match self {
            Self::Arr(a) => Some(a),
            _ => None,
        }
    }
    pub fn as_obj(&self) -> Option<&[(String, Json)]> {
        match self {
            Self::Obj(m) => Some(m),
            _ => None,
        }
    }
}

/// Which grammar a file is read under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialect {
    /// Strict JSON: comments and trailing commas are errors.
    Json,
    /// Comments and trailing commas only; no other JSON5 extra (the client would reject them).
    Jsonc,
}

fn options(d: Dialect) -> ParseOptions {
    let jsonc = d == Dialect::Jsonc;
    ParseOptions {
        allow_comments: jsonc,
        allow_trailing_commas: jsonc,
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

fn convert(v: &Value<'_>) -> Json {
    match v {
        Value::StringLit(s) => Json::Str(s.value.to_string()),
        Value::NumberLit(n) => Json::Num(n.value.to_string()),
        Value::BooleanLit(b) => Json::Bool(b.value),
        Value::NullKeyword(_) => Json::Null,
        Value::Array(a) => Json::Arr(a.elements.iter().map(convert).collect()),
        Value::Object(o) => Json::Obj(
            o.properties
                .iter()
                .map(|p| {
                    let name = match &p.name {
                        ObjectPropName::String(s) => s.value.to_string(),
                        ObjectPropName::Word(w) => w.value.to_string(),
                    };
                    (name, convert(&p.value))
                })
                .collect(),
        ),
    }
}

/// Parses `bytes` (a leading byte-order mark is skipped). `Ok(None)` means the text is blank.
/// The error carries a position and a closed kind only, never text of the file.
pub fn parse(bytes: &[u8], d: Dialect) -> Result<Option<Json>, ParseDiag> {
    let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let kind = if d == Dialect::Json {
        "json syntax"
    } else {
        "jsonc syntax"
    };
    let Ok(text) = std::str::from_utf8(body) else {
        return Err(ParseDiag {
            line: 1,
            column: 1,
            kind: "invalid utf-8",
        });
    };
    if text.trim().is_empty() {
        return Ok(None);
    }
    match jsonc_parser::parse_to_ast(text, &jsonc_parser::CollectOptions::default(), &options(d)) {
        Ok(r) => Ok(r.value.as_ref().map(convert)),
        Err(e) => {
            let (line, column) = line_col(text, e.range().start);
            Err(ParseDiag { line, column, kind })
        }
    }
}

/// Command line shape of a local server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandShape {
    /// `command` string plus `args` array.
    StringAndArgs,
    /// One `command` array: first element is the program (Kilo).
    Array,
}

/// How `enabled` is spelled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnabledField {
    /// The client has no such flag.
    None,
    /// `enabled: bool`.
    Enabled,
    /// `disabled: bool`, inverted.
    Disabled,
}

/// What differs between the clients that share this reader.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    /// Top-level member holding the servers (`mcpServers`, `servers`, `mcp`).
    pub servers_key: &'static str,
    pub command: CommandShape,
    /// Member holding the environment map (`env`, `environment`).
    pub env_key: &'static str,
    pub enabled: EnabledField,
    /// Members the adapter models; any other member of a server is listed as unknown.
    pub known: &'static [&'static str],
}

/// Reference names found in `value`: `${input:ID}`, `${NAME}`, `${NAME:-default}`, `{env:NAME}`
/// and `$NAME`. Default texts and everything else in the value are dropped.
pub fn references(value: &str) -> Vec<(CredentialForm, String)> {
    let mut out = Vec::new();
    let b = value.as_bytes();
    let mut i = 0;
    let is_name = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    while i < b.len() {
        if value[i..].starts_with("${") {
            if let Some(end) = value[i + 2..].find('}') {
                let inner = &value[i + 2..i + 2 + end];
                if let Some(id) = inner.strip_prefix("input:") {
                    out.push((CredentialForm::InputPlaceholder, id.to_owned()));
                } else {
                    let name = inner.split(":-").next().unwrap_or_default();
                    if !name.is_empty() && name.bytes().all(is_name) {
                        out.push((CredentialForm::EnvName, name.to_owned()));
                    }
                }
                i += 2 + end + 1;
                continue;
            }
        } else if value[i..].starts_with("{env:") {
            if let Some(end) = value[i + 5..].find('}') {
                out.push((
                    CredentialForm::EnvName,
                    value[i + 5..i + 5 + end].to_owned(),
                ));
                i += 5 + end + 1;
                continue;
            }
        } else if b[i] == b'$' && i + 1 < b.len() && is_name(b[i + 1]) {
            let mut j = i + 1;
            while j < b.len() && is_name(b[j]) {
                j += 1;
            }
            out.push((CredentialForm::EnvName, value[i + 1..j].to_owned()));
            i = j;
            continue;
        }
        i += value[i..].chars().next().map_or(1, char::len_utf8);
    }
    out
}

fn creds_of(map: Option<&Json>, literal_form: CredentialForm, out: &mut Vec<CredentialRef>) {
    let Some(members) = map.and_then(Json::as_obj) else {
        return;
    };
    for (key, v) in members {
        let refs = v.as_str().map(references).unwrap_or_default();
        if refs.is_empty() {
            out.push(CredentialRef {
                form: literal_form,
                name: key.clone(),
            });
        } else {
            for (form, name) in refs {
                let form = if form == CredentialForm::EnvName
                    && literal_form == CredentialForm::HeaderTokenRef
                {
                    CredentialForm::HeaderTokenRef
                } else {
                    form
                };
                out.push(CredentialRef { form, name });
            }
        }
    }
}

fn strings(v: Option<&Json>) -> Vec<String> {
    v.and_then(Json::as_arr)
        .map(|a| {
            a.iter()
                .filter_map(|e| e.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// Appends one `McpArtifact` per server of `root[layout.servers_key]` to `out`, and a
/// `DuplicateKey` note when a server name or a top-level key repeats. `input_ids` are the ids
/// declared in an `inputs` array (VS Code); a reference to any other id gets `UndeclaredInput`.
pub fn read_servers(
    source: &SourceId,
    entry: &str,
    root: &Json,
    layout: &Layout,
    out: &mut ReadOutput,
) {
    let note = |out: &mut ReadOutput, n: ArtifactNote| {
        out.notes.push(SourceNote {
            source: source.clone(),
            entry: entry.to_owned(),
            note: n,
        });
    };
    if let Json::Obj(top) = root {
        let mut seen = std::collections::BTreeSet::new();
        if top.iter().any(|(k, _)| !seen.insert(k.as_str())) {
            note(out, ArtifactNote::DuplicateKey);
        }
    }
    let Some(servers) = root.get(layout.servers_key).and_then(Json::as_obj) else {
        return;
    };
    let declared: Option<Vec<String>> = root.get("inputs").and_then(Json::as_arr).map(|a| {
        a.iter()
            .filter_map(|i| i.get("id").and_then(Json::as_str).map(str::to_owned))
            .collect()
    });
    let mut seen = std::collections::BTreeSet::new();
    let mut dup = false;
    for (name, srv) in servers {
        if !seen.insert(name.as_str()) {
            dup = true;
        }
        let Json::Obj(members) = srv else { continue };
        let transport = if let Some(url) = srv.get("url").and_then(Json::as_str) {
            Transport::Remote {
                url: url.to_owned(),
            }
        } else {
            match layout.command {
                CommandShape::StringAndArgs => Transport::Local {
                    command: srv
                        .get("command")
                        .and_then(Json::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                    args: strings(srv.get("args")),
                },
                CommandShape::Array => {
                    let mut parts = strings(srv.get("command"));
                    let command = if parts.is_empty() {
                        String::new()
                    } else {
                        parts.remove(0)
                    };
                    Transport::Local {
                        command,
                        args: parts,
                    }
                }
            }
        };
        let mut creds = Vec::new();
        creds_of(
            srv.get(layout.env_key),
            CredentialForm::EnvValueBinding,
            &mut creds,
        );
        creds_of(
            srv.get("headers"),
            CredentialForm::HeaderTokenRef,
            &mut creds,
        );
        creds.sort();
        creds.dedup();
        if let Some(ids) = &declared {
            let undeclared = creds
                .iter()
                .any(|c| c.form == CredentialForm::InputPlaceholder && !ids.contains(&c.name));
            if undeclared {
                note(out, ArtifactNote::UndeclaredInput);
            }
        } else if creds
            .iter()
            .any(|c| c.form == CredentialForm::InputPlaceholder)
        {
            note(out, ArtifactNote::UndeclaredInput);
        }
        let enabled = match layout.enabled {
            EnabledField::None => None,
            EnabledField::Enabled => srv.get("enabled").and_then(Json::as_bool),
            EnabledField::Disabled => srv.get("disabled").and_then(Json::as_bool).map(|d| !d),
        };
        let unknown_fields = members
            .iter()
            .map(|(k, _)| k.as_str())
            .filter(|k| !layout.known.contains(k))
            .map(str::to_owned)
            .collect();
        out.mcp.push(McpArtifact {
            name: name.clone(),
            source: source.clone(),
            pointer: NativePointer(format!("{}.{}", layout.servers_key, name)),
            entry: entry.to_owned(),
            transport,
            enabled,
            credential_refs: creds,
            unknown_fields,
        });
    }
    if dup {
        note(out, ArtifactNote::DuplicateKey);
    }
}

/// Reads one MCP file source end to end: observation state, byte-order mark, empty file, parse
/// failure (a safe warning with a position, never text), then the servers. A file that parses
/// and declares no server is `Empty` (TST-1).
pub fn read_source(
    id: &SourceId,
    obs: &ObservationSet,
    dialect: Dialect,
    layout: &Layout,
) -> ReadOutput {
    match obs.get(id) {
        Some(src) => read_observed(id, src, dialect, layout),
        None => ReadOutput::default(),
    }
}

/// Same as `read_source` for one given observation (a follow-up file below a base folder). The
/// parse state goes to `entry_states` when the observation has an entry path.
pub fn read_observed(
    id: &SourceId,
    src: &ObservedSource,
    dialect: Dialect,
    layout: &Layout,
) -> ReadOutput {
    let mut out = ReadOutput::default();
    let set = |out: &mut ReadOutput, state: ParseState| {
        if src.entry.is_empty() {
            out.parse_states.insert(id.clone(), state);
        } else {
            out.entry_states.push(EntryState {
                source: id.clone(),
                entry: src.entry.clone(),
                state,
            });
        }
    };
    let state = match src.state {
        ReadState::NotFound => ParseState::NotFound,
        ReadState::Unreadable | ReadState::TooLarge => ParseState::Unreadable,
        ReadState::Present => ParseState::Valid,
    };
    if state != ParseState::Valid {
        set(&mut out, state);
        return out;
    }
    if src.bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        out.notes.push(SourceNote {
            source: id.clone(),
            entry: src.entry.clone(),
            note: ArtifactNote::Bom,
        });
    }
    match parse(&src.bytes, dialect) {
        Ok(None) => set(&mut out, ParseState::Empty),
        Err(diag) => {
            out.warnings.push(SafeWarning {
                code: ErrorCode::SourceMalformed,
                subject: None,
                diag: Some(diag),
            });
            set(&mut out, ParseState::Malformed);
        }
        Ok(Some(root)) => {
            if !matches!(root, Json::Obj(_)) {
                out.warnings.push(SafeWarning {
                    code: ErrorCode::SchemaUnsupported,
                    subject: None,
                    diag: None,
                });
                set(&mut out, ParseState::UnsupportedSchema);
                return out;
            }
            read_servers(id, &src.entry, &root, layout, &mut out);
            let state = if out.mcp.is_empty() {
                ParseState::Empty
            } else {
                ParseState::Valid
            };
            set(&mut out, state);
        }
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_forms() {
        let r = references("${AMS_A}");
        assert_eq!(r, [(CredentialForm::EnvName, "AMS_A".into())]);
        let r = references("Bearer ${input:ams-id}");
        assert_eq!(r, [(CredentialForm::InputPlaceholder, "ams-id".into())]);
        let r = references("${NAME:-fake-default}");
        assert_eq!(r, [(CredentialForm::EnvName, "NAME".into())]);
        assert!(!format!("{r:?}").contains("fake-default"));
        let r = references("{env:AMS_B}");
        assert_eq!(r, [(CredentialForm::EnvName, "AMS_B".into())]);
        let r = references("$AMS_C/x");
        assert_eq!(r, [(CredentialForm::EnvName, "AMS_C".into())]);
        assert!(references("plain value").is_empty());
    }

    #[test]
    fn duplicates_are_kept_and_strict_json_rejects_comments() {
        let j = parse(br#"{"a": {"d": 1, "d": 2}}"#, Dialect::Json)
            .unwrap()
            .unwrap();
        assert_eq!(j.get("a").unwrap().as_obj().unwrap().len(), 2);
        assert!(parse(b"{ // c\n}", Dialect::Json).is_err());
        assert!(parse(b"{ // c\n}", Dialect::Jsonc).is_ok());
        assert!(parse(b"{\"a\": 1,}", Dialect::Json).is_err());
        assert!(parse(b"{\"a\": 1,}", Dialect::Jsonc).is_ok());
        assert_eq!(parse(b"  \n", Dialect::Json).unwrap(), None);
        let e = parse(b"{\"a\": \"secret-value", Dialect::Json).unwrap_err();
        assert!(!format!("{e:?}").contains("secret-value"));
    }
}
