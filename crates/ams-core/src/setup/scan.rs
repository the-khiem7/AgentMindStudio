//! The export: scan every selected server for plaintext secrets and user-profile paths, then build the
//! file (AMS-D134). The scan is by position first (a value in a hidden map is either a whole reference
//! or a finding) and then by the rules of the central redactor over `command`, `args` and `url`. A
//! finding names the server, the field and the rule; it never holds the value, its length or a part
//! of it, and neither does any `Debug` output of the types here.

use std::collections::BTreeSet;
use std::fmt;
use std::sync::OnceLock;

use regex::Regex;

use super::canon;
use super::error::SetupError;
use super::format::{SecretRef, SetupFile, SetupServer, Transport};
use crate::redact::Redactor;

/// A value read from a client config. It prints as a marker in `Debug` and has no `Display`.
#[derive(Clone)]
pub struct SourceValue(String);

impl SourceValue {
    pub fn new(s: impl Into<String>) -> Self {
        SourceValue(s.into())
    }
    fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SourceValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(crate::redact::MARKER)
    }
}

/// One value map of a server, under the key the client spelled it with (`env`, `headers`,
/// `http_headers`, `env_http_headers`, `environment` or `secrets`; any other key is not read).
#[derive(Clone, Debug)]
pub struct SourceMap {
    pub map: String,
    pub entries: Vec<(String, SourceValue)>,
}

/// A server of the inventory as read from a client config, before the scan.
#[derive(Clone, Debug)]
pub struct SourceServer {
    pub name: String,
    pub transport: Transport,
    pub enabled: bool,
    pub command: Option<SourceValue>,
    pub args: Vec<SourceValue>,
    pub url: Option<SourceValue>,
    pub maps: Vec<SourceMap>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rule {
    /// `AMS-SET-005`
    Secret,
    /// `AMS-SET-006`
    UserPath,
}

impl Rule {
    pub fn code(self) -> &'static str {
        match self {
            Rule::Secret => "AMS-SET-005",
            Rule::UserPath => "AMS-SET-006",
        }
    }
}

/// Server, field and rule. No value.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    pub server: String,
    pub field: String,
    pub rule: Rule,
}

/// "Absolute path on the source machine, may not exist on the target."
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Warning {
    pub server: String,
    pub field: String,
}

/// An export that passed the scan.
#[derive(Clone, Debug)]
pub struct ExportReady {
    pub bytes: Vec<u8>,
    /// The `sha256` member of the file.
    pub checksum: String,
    /// SHA-256 of the whole file as written.
    pub file_sha256: String,
    pub servers: usize,
    pub secret_names: usize,
    pub warnings: Vec<Warning>,
}

/// An export that was refused. `findings` lists every one at once.
#[derive(Clone, Debug)]
pub struct ExportRefusal {
    pub error: SetupError,
    pub findings: Vec<Finding>,
}

fn redactor() -> &'static Redactor {
    static R: OnceLock<Redactor> = OnceLock::new();
    R.get_or_init(Redactor::new)
}

fn reference_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    #[allow(clippy::unwrap_used)] // literal pattern, exercised by the tests
    R.get_or_init(|| {
        let n = r"[A-Za-z_][A-Za-z0-9_]{0,127}";
        Regex::new(&format!(
            r"^(?:(?:Bearer|Basic|Token) )?(?:\$\{{(?:env:)?({n})\}}|\$({n})|%({n})%)$"
        ))
        .unwrap()
    })
}

/// The variable name of a value that is a whole reference (`${NAME}`, `${env:NAME}`, `$NAME` or
/// `%NAME%`, with at most one leading `Bearer `, `Basic ` or `Token ` word), else `None`.
pub fn reference_name(value: &str) -> Option<String> {
    let c = reference_re().captures(value)?;
    (1..=3)
        .find_map(|i| c.get(i))
        .map(|m| m.as_str().to_owned())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MapKind {
    Env,
    Header,
}

fn map_kind(key: &str) -> Option<MapKind> {
    match key.to_ascii_lowercase().as_str() {
        "env" | "environment" | "env_http_headers" | "secrets" => Some(MapKind::Env),
        "headers" | "http_headers" => Some(MapKind::Header),
        _ => None,
    }
}

fn squeeze(s: &str) -> String {
    let mut t = s.replace('\\', "/").to_lowercase();
    while t.contains("//") {
        t = t.replace("//", "/");
    }
    t
}

/// True when the text names a path under the user profile folder, in any slash spelling and any case,
/// or spells the profile with `%USERPROFILE%`.
pub fn names_user_path(text: &str, profile: &str) -> bool {
    let t = squeeze(text);
    if t.contains("%userprofile%") {
        return true;
    }
    let p = squeeze(profile);
    let p = p.trim_end_matches('/');
    if p.is_empty() {
        return false;
    }
    let mut from = 0;
    while let Some(i) = t[from..].find(p) {
        let end = from + i + p.len();
        match t[end..].chars().next() {
            None | Some('/') => return true,
            _ => from = end,
        }
    }
    false
}

fn is_absolute_path(s: &str) -> bool {
    let b = s.as_bytes();
    let drive = b.len() >= 3
        && b[0].is_ascii_alphabetic()
        && b[1] == b':'
        && (b[2] == b'\\' || b[2] == b'/');
    drive || s.starts_with("\\\\") || (s.starts_with('/') && s[1..].contains('/'))
}

struct Scan<'a> {
    profile: &'a str,
    findings: BTreeSet<Finding>,
    warnings: Vec<Warning>,
}

impl Scan<'_> {
    fn add(&mut self, server: &str, field: &str, rule: Rule) {
        self.findings.insert(Finding {
            server: server.to_owned(),
            field: field.to_owned(),
            rule,
        });
    }

    fn path(&mut self, server: &str, field: &str, text: &str, may_warn: bool) {
        if names_user_path(text, self.profile) {
            self.add(server, field, Rule::UserPath);
        } else if may_warn && is_absolute_path(text) {
            self.warnings.push(Warning {
                server: server.to_owned(),
                field: field.to_owned(),
            });
        }
    }

    fn server(&mut self, s: &SourceServer) -> Vec<SecretRef> {
        let r = redactor();
        if let Some(c) = &s.command {
            if r.redact_text(c.as_str()).as_str() != c.as_str() {
                self.add(&s.name, "command", Rule::Secret);
            }
            self.path(&s.name, "command", c.as_str(), true);
        }
        let plain: Vec<String> = s.args.iter().map(|a| a.as_str().to_owned()).collect();
        let red = r.redact_args(&plain);
        for (i, a) in plain.iter().enumerate() {
            let field = format!("args[{i}]");
            if red.get(i).map(|x| x.as_str()) != Some(a.as_str()) {
                self.add(&s.name, &field, Rule::Secret);
            }
            self.path(&s.name, &field, a, true);
        }
        if let Some(u) = &s.url {
            if r.redact_url(u.as_str()).as_str() != u.as_str() {
                self.add(&s.name, "url", Rule::Secret);
            }
            self.path(&s.name, "url", u.as_str(), false);
        }
        let mut secrets: Vec<SecretRef> = Vec::new();
        for m in &s.maps {
            let Some(kind) = map_kind(&m.map) else {
                continue;
            };
            for (key, v) in &m.entries {
                let field = match kind {
                    MapKind::Env => format!("env.{key}"),
                    MapKind::Header => format!("header.{key}"),
                };
                match reference_name(v.as_str()) {
                    Some(name) => {
                        if !secrets.iter().any(|e| e.field == field) {
                            secrets.push(SecretRef {
                                field,
                                ref_name: name,
                            });
                        }
                    }
                    None => {
                        self.add(&s.name, &field, Rule::Secret);
                        self.path(&s.name, &field, v.as_str(), false);
                    }
                }
            }
        }
        secrets
    }
}

/// Scans the selected servers and builds the file. `user_profile` is the folder of the user profile
/// (the service reads it from the platform). `tool_version` is the AMS version that writes the file.
pub fn export(
    servers: &[SourceServer],
    user_profile: &str,
    tool_version: &str,
) -> Result<ExportReady, ExportRefusal> {
    let refuse = |error| ExportRefusal {
        error,
        findings: Vec::new(),
    };
    if servers.is_empty() {
        return Err(refuse(SetupError::NoServerSelected));
    }
    let mut scan = Scan {
        profile: user_profile,
        findings: BTreeSet::new(),
        warnings: Vec::new(),
    };
    let mut built: Vec<SetupServer> = Vec::new();
    for s in servers {
        let secrets = scan.server(s);
        built.push(SetupServer {
            name: s.name.clone(),
            transport: s.transport,
            enabled: s.enabled,
            command: s.command.as_ref().map(|c| c.as_str().to_owned()),
            args: s.args.iter().map(|a| a.as_str().to_owned()).collect(),
            url: s.url.as_ref().map(|u| u.as_str().to_owned()),
            secrets,
        });
    }
    if !scan.findings.is_empty() {
        let error = if scan.findings.iter().any(|f| f.rule == Rule::Secret) {
            SetupError::SecretFound
        } else {
            SetupError::UserPathFound
        };
        return Err(ExportRefusal {
            error,
            findings: scan.findings.into_iter().collect(),
        });
    }
    for b in &mut built {
        match b.transport {
            Transport::Local => {
                if b.command.is_none() {
                    return Err(refuse(SetupError::Malformed));
                }
                b.url = None;
            }
            Transport::Remote => {
                if b.url.is_none() {
                    return Err(refuse(SetupError::Malformed));
                }
                b.command = None;
                b.args.clear();
            }
        }
    }
    let secret_names = built.iter().map(|b| b.secrets.len()).sum();
    let file = SetupFile {
        tool_version: tool_version.to_owned(),
        servers: built,
    };
    let bytes = file.to_bytes().map_err(refuse)?;
    let parsed = super::format::parse(&bytes).map_err(refuse)?;
    Ok(ExportReady {
        file_sha256: canon::sha256_hex(&bytes),
        checksum: parsed.checksum,
        servers: file.servers.len(),
        secret_names,
        warnings: scan.warnings,
        bytes,
    })
}
