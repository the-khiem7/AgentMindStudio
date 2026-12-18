//! Format 1 of the setup file: the strict reader, the limits and the writer (AMS-D133, AMS-D135).
//!
//! Check order, stopping at the first failure: size (`AMS-SET-003`), JSON syntax and top-level shape
//! (`AMS-SET-004`), the `format` number (`AMS-SET-001`, read before the checksum), the checksum
//! (`AMS-SET-002`), then limits (`AMS-SET-003`) and member rules (`AMS-SET-004`).

use std::sync::OnceLock;

use regex::Regex;
use serde_json::{Map, Value, json};

use super::canon::{self, J};
use super::error::SetupError;

pub const FORMAT: i128 = 1;
pub const TOOL_NAME: &str = "AgentMindStudio";
/// The file is at most 256 KiB.
pub const MAX_BYTES: usize = 262_144;
pub const MAX_SERVERS: usize = 64;
pub const MAX_NAME_CHARS: usize = 128;
pub const MAX_ARGS: usize = 64;
pub const MAX_ARG_BYTES: usize = 2_048;
pub const MAX_URL_BYTES: usize = 2_048;
pub const MAX_SECRETS: usize = 32;
pub const MAX_NESTING: usize = 6;
/// Not fixed by the decision: the same bound as an argument.
pub const MAX_COMMAND_BYTES: usize = 2_048;
/// Not fixed by the decision: a version text is short.
pub const MAX_VERSION_CHARS: usize = 64;
/// The longest field name `env.<KEY>` or `header.<NAME>`, and the longest variable name.
pub const MAX_FIELD_CHARS: usize = 256;
pub const MAX_REF_CHARS: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transport {
    Local,
    Remote,
}

impl Transport {
    pub fn as_str(self) -> &'static str {
        match self {
            Transport::Local => "local",
            Transport::Remote => "remote",
        }
    }
}

/// A secret the client config pointed to: where it goes (`env.KEY` or `header.NAME`) and the name of
/// the variable. Never a value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecretRef {
    pub field: String,
    pub ref_name: String,
}

/// One server by its portable fields (what `compare_view` shows).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetupServer {
    pub name: String,
    pub transport: Transport,
    pub enabled: bool,
    /// `local` only.
    pub command: Option<String>,
    /// `local` only; the original order.
    pub args: Vec<String>,
    /// `remote` only.
    pub url: Option<String>,
    pub secrets: Vec<SecretRef>,
}

/// The content of a setup file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetupFile {
    /// The AMS version that wrote the file.
    pub tool_version: String,
    pub servers: Vec<SetupServer>,
}

/// A file that passed every check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedSetup {
    pub file: SetupFile,
    /// The `sha256` member (lowercase hex).
    pub checksum: String,
    /// SHA-256 of the file bytes as read: the source hash of the import.
    pub source_hash: String,
}

fn name_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    #[allow(clippy::unwrap_used)] // literal pattern, exercised by the tests
    R.get_or_init(|| Regex::new(r"^[A-Za-z_][A-Za-z0-9_]{0,127}$").unwrap())
}

/// A variable name as the format allows it.
pub fn is_variable_name(s: &str) -> bool {
    name_re().is_match(s)
}

fn is_field(s: &str) -> bool {
    let rest = s.strip_prefix("env.").or_else(|| s.strip_prefix("header."));
    match rest {
        Some(r) => {
            !r.is_empty()
                && s.chars().count() <= MAX_FIELD_CHARS
                && !r.chars().any(|c| c.is_control() || c.is_whitespace())
        }
        None => false,
    }
}

fn is_sha_hex(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Reads and checks the bytes of a setup file.
pub fn parse(bytes: &[u8]) -> Result<ParsedSetup, SetupError> {
    if bytes.len() > MAX_BYTES {
        return Err(SetupError::TooLarge);
    }
    let root = canon::read_json(bytes)?;
    let J::Obj(_) = &root else {
        return Err(SetupError::Malformed);
    };
    match root.get("format") {
        Some(J::Int(n)) if *n == FORMAT => {}
        _ => return Err(SetupError::UnknownFormat),
    }
    let claimed = root.get("sha256").and_then(J::as_str).unwrap_or("");
    let computed = canon::checksum(&canon::canonical(&root));
    if !is_sha_hex(claimed) || claimed != computed {
        return Err(SetupError::BadChecksum);
    }
    if root.depth() > MAX_NESTING {
        return Err(SetupError::TooLarge);
    }
    let file = read_members(&root)?;
    Ok(ParsedSetup {
        file,
        checksum: computed,
        source_hash: canon::sha256_hex(bytes),
    })
}

fn only_members(v: &J, allowed: &[&str]) -> Result<(), SetupError> {
    let J::Obj(m) = v else {
        return Err(SetupError::Malformed);
    };
    for (k, _) in m {
        if !allowed.contains(&k.as_str()) {
            return Err(SetupError::Malformed);
        }
    }
    for a in allowed {
        if !m.iter().any(|(k, _)| k == a) {
            return Err(SetupError::Malformed);
        }
    }
    Ok(())
}

fn string_of<'a>(v: &'a J, key: &str) -> Result<&'a str, SetupError> {
    v.get(key).and_then(J::as_str).ok_or(SetupError::Malformed)
}

fn read_members(root: &J) -> Result<SetupFile, SetupError> {
    only_members(root, &["format", "tool", "sha256", "servers"])?;
    let tool = root.get("tool").ok_or(SetupError::Malformed)?;
    only_members(tool, &["name", "version"])?;
    if string_of(tool, "name")? != TOOL_NAME {
        return Err(SetupError::Malformed);
    }
    let version = string_of(tool, "version")?;
    if version.is_empty() || version.chars().any(char::is_control) {
        return Err(SetupError::Malformed);
    }
    if version.chars().count() > MAX_VERSION_CHARS {
        return Err(SetupError::TooLarge);
    }
    let J::Arr(list) = root.get("servers").ok_or(SetupError::Malformed)? else {
        return Err(SetupError::Malformed);
    };
    if list.len() > MAX_SERVERS {
        return Err(SetupError::TooLarge);
    }
    if list.is_empty() {
        return Err(SetupError::Malformed);
    }
    let mut servers = Vec::with_capacity(list.len());
    for s in list {
        let server = read_server(s)?;
        if servers.iter().any(|x: &SetupServer| x.name == server.name) {
            return Err(SetupError::Malformed);
        }
        servers.push(server);
    }
    Ok(SetupFile {
        tool_version: version.to_owned(),
        servers,
    })
}

fn read_server(s: &J) -> Result<SetupServer, SetupError> {
    let J::Obj(m) = s else {
        return Err(SetupError::Malformed);
    };
    let transport = match s.get("transport").and_then(J::as_str) {
        Some("local") => Transport::Local,
        Some("remote") => Transport::Remote,
        _ => return Err(SetupError::Malformed),
    };
    let allowed: &[&str] = match transport {
        Transport::Local => &["name", "transport", "enabled", "command", "args", "secrets"],
        Transport::Remote => &["name", "transport", "enabled", "url", "secrets"],
    };
    only_members(s, allowed)?;
    let _ = m;
    let name = string_of(s, "name")?;
    if name.is_empty() || name.chars().any(char::is_control) {
        return Err(SetupError::Malformed);
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(SetupError::TooLarge);
    }
    let enabled = match s.get("enabled") {
        Some(J::Bool(b)) => *b,
        _ => return Err(SetupError::Malformed),
    };
    let (mut command, mut args, mut url) = (None, Vec::new(), None);
    match transport {
        Transport::Local => {
            let c = string_of(s, "command")?;
            if c.is_empty() {
                return Err(SetupError::Malformed);
            }
            if c.len() > MAX_COMMAND_BYTES {
                return Err(SetupError::TooLarge);
            }
            command = Some(c.to_owned());
            let J::Arr(list) = s.get("args").ok_or(SetupError::Malformed)? else {
                return Err(SetupError::Malformed);
            };
            if list.len() > MAX_ARGS {
                return Err(SetupError::TooLarge);
            }
            for a in list {
                let t = a.as_str().ok_or(SetupError::Malformed)?;
                if t.len() > MAX_ARG_BYTES {
                    return Err(SetupError::TooLarge);
                }
                args.push(t.to_owned());
            }
        }
        Transport::Remote => {
            let u = string_of(s, "url")?;
            if u.is_empty() {
                return Err(SetupError::Malformed);
            }
            if u.len() > MAX_URL_BYTES {
                return Err(SetupError::TooLarge);
            }
            url = Some(u.to_owned());
        }
    }
    let J::Arr(list) = s.get("secrets").ok_or(SetupError::Malformed)? else {
        return Err(SetupError::Malformed);
    };
    if list.len() > MAX_SECRETS {
        return Err(SetupError::TooLarge);
    }
    let mut secrets: Vec<SecretRef> = Vec::with_capacity(list.len());
    for x in list {
        only_members(x, &["field", "ref"])?;
        let field = string_of(x, "field")?;
        let r = string_of(x, "ref")?;
        if !is_field(field) || !is_variable_name(r) {
            return Err(SetupError::Malformed);
        }
        if secrets.iter().any(|e| e.field == field) {
            return Err(SetupError::Malformed);
        }
        secrets.push(SecretRef {
            field: field.to_owned(),
            ref_name: r.to_owned(),
        });
    }
    Ok(SetupServer {
        name: name.to_owned(),
        transport,
        enabled,
        command,
        args,
        url,
        secrets,
    })
}

fn server_value(s: &SetupServer) -> Value {
    let mut m = Map::new();
    m.insert("name".into(), json!(s.name));
    m.insert("transport".into(), json!(s.transport.as_str()));
    m.insert("enabled".into(), json!(s.enabled));
    match s.transport {
        Transport::Local => {
            m.insert(
                "command".into(),
                json!(s.command.clone().unwrap_or_default()),
            );
            m.insert("args".into(), json!(s.args));
        }
        Transport::Remote => {
            m.insert("url".into(), json!(s.url.clone().unwrap_or_default()));
        }
    }
    let secrets: Vec<Value> = s
        .secrets
        .iter()
        .map(|x| json!({"field": x.field, "ref": x.ref_name}))
        .collect();
    m.insert("secrets".into(), Value::Array(secrets));
    Value::Object(m)
}

fn to_j(v: &Value) -> J {
    match v {
        Value::Null => J::Null,
        Value::Bool(b) => J::Bool(*b),
        Value::Number(n) => match n.as_i64() {
            Some(i) => J::Int(i128::from(i)),
            None => J::Float(n.as_f64().unwrap_or(0.0)),
        },
        Value::String(s) => J::Str(s.clone()),
        Value::Array(a) => J::Arr(a.iter().map(to_j).collect()),
        Value::Object(m) => J::Obj(m.iter().map(|(k, x)| (k.clone(), to_j(x))).collect()),
    }
}

impl SetupFile {
    /// The bytes of the file: pretty printed, with the checksum over the canonical form. The result
    /// is read back with [`parse`], so a file that breaks a limit or a rule is never produced.
    pub fn to_bytes(&self) -> Result<Vec<u8>, SetupError> {
        let mut sorted: Vec<&SetupServer> = self.servers.iter().collect();
        sorted.sort_by(|a, b| a.name.as_bytes().cmp(b.name.as_bytes()));
        let servers: Vec<Value> = sorted.into_iter().map(server_value).collect();
        let mut root = Map::new();
        root.insert("format".into(), json!(FORMAT as i64));
        root.insert(
            "tool".into(),
            json!({"name": TOOL_NAME, "version": self.tool_version}),
        );
        root.insert("sha256".into(), json!(""));
        root.insert("servers".into(), Value::Array(servers));
        let sum = canon::checksum(&canon::canonical(&to_j(&Value::Object(root.clone()))));
        root.insert("sha256".into(), json!(sum));
        let mut text = serde_json::to_string_pretty(&Value::Object(root))
            .map_err(|_| SetupError::Malformed)?;
        text.push('\n');
        let bytes = text.into_bytes();
        parse(&bytes)?;
        Ok(bytes)
    }
}
