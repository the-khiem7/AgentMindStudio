//! Secret types, the central redactor and the typed sinks (INV-17, INV-18, AMS-D44): the one
//! redaction policy of the product. Secret values are held in `SensitiveText` (no `Serialize`, no
//! `Clone`, `Debug` and `Display` print a marker) and leave only as `RedactedText`, which only this
//! module can construct. Log fields are typed (`SafeField`) and never accept a raw string.
use std::fmt;
use std::io;

use regex::{Captures, Regex};
use secrecy::{ExposeSecret, SecretString};
use serde_json::Value;

pub const MARKER: &str = "[redacted]";

/// A value found in a sensitive position or matching a pattern. No Serialize, no Clone.
pub struct SensitiveText(SecretString);

/// Created only by the explicit user "reveal" action (stand-in).
#[derive(Debug)]
pub struct RevealGrant(());
impl RevealGrant {
    pub fn user_action() -> RevealGrant {
        RevealGrant(())
    }
}

impl SensitiveText {
    pub fn new(s: impl Into<String>) -> Self {
        SensitiveText(SecretString::from(s.into()))
    }
    pub fn reveal(&self, _grant: &RevealGrant) -> &str {
        self.0.expose_secret()
    }
}
impl fmt::Debug for SensitiveText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(MARKER)
    }
}
impl fmt::Display for SensitiveText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(MARKER)
    }
}

/// A string proven safe to emit. The field is private: only this module constructs it.
#[derive(Clone, PartialEq, Eq)]
pub struct RedactedText(String);
impl RedactedText {
    pub fn as_str(&self) -> &str {
        &self.0
    }
    /// A stable code literal is safe by construction.
    pub fn code(code: &'static str) -> RedactedText {
        RedactedText(code.to_string())
    }
}
impl fmt::Debug for RedactedText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "RedactedText({:?})", self.0)
    }
}
impl fmt::Display for RedactedText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Typed log field: no `From<&str>` and no `From<String>`.
#[derive(Debug)]
pub enum SafeField {
    Text(&'static str, RedactedText),
    Num(&'static str, i64),
    Bool(&'static str, bool),
    Code(&'static str, &'static str),
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum ErrorCode {
    IoNotFound,
    IoDenied,
    IoOther,
}
impl ErrorCode {
    pub fn as_code(self) -> &'static str {
        match self {
            ErrorCode::IoNotFound => "io_not_found",
            ErrorCode::IoDenied => "io_denied",
            ErrorCode::IoOther => "io_other",
        }
    }
}
/// Error-to-code mapping: the error text is dropped.
pub fn map_io_error(e: &io::Error) -> ErrorCode {
    match e.kind() {
        io::ErrorKind::NotFound => ErrorCode::IoNotFound,
        io::ErrorKind::PermissionDenied => ErrorCode::IoDenied,
        _ => ErrorCode::IoOther,
    }
}

#[derive(Debug)]
pub struct Redactor {
    sensitive_keys: Vec<&'static str>,
    value_maps: Vec<&'static str>,
    url_userinfo: Regex,
    authz: Regex,
    private_key: Regex,
    token_prefix: Regex,
    kv: Regex,
    query: Regex,
}

fn norm(k: &str) -> String {
    k.chars()
        .filter(|c| {
            !matches!(
                *c,
                '_' | '-' | '\u{200B}'..='\u{200D}' | '\u{2060}' | '\u{FEFF}'
            )
        })
        .flat_map(|c| c.to_lowercase())
        .collect()
}

impl Default for Redactor {
    fn default() -> Self {
        Self::new()
    }
}

impl Redactor {
    #[allow(clippy::unwrap_used)] // the patterns are literals and every one is exercised by the tests
    pub fn new() -> Self {
        Redactor {
            sensitive_keys: vec!["token", "secret", "password", "passwd", "authorization", "apikey", "bearer", "cookie"],
            value_maps: vec!["env", "headers"],
            url_userinfo: Regex::new(r"(?i)([a-z][a-z0-9+.\-]*://)([^/\s:@]+):([^/\s@]+)@").unwrap(),
            authz: Regex::new(r"(?i)\b(Bearer|Basic)\s+[A-Za-z0-9._~+/=\-]+").unwrap(),
            private_key: Regex::new(r"(?s)-----BEGIN [A-Z ]*PRIVATE KEY-----.*?-----END [A-Z ]*PRIVATE KEY-----").unwrap(),
            token_prefix: Regex::new(r"\b(ghp_|gho_|ghs_|github_pat_|sk-|xoxb-|xoxp-|AKIA)[A-Za-z0-9_\-]{8,}").unwrap(),
            kv: Regex::new(r#"(?i)\b([a-z0-9_\-]*(?:token|secret|password|passwd|apikey|api_key|authorization|cookie)[a-z0-9_\-]*)(\s*[:=]\s*)("[^"]*"|'[^']*'|[^\s,;&"']+)"#).unwrap(),
            query: Regex::new(r"(?i)([?&][^=&\s#]*(?:token|key|secret|password|sig)[^=&\s#]*=)[^&#\s]*").unwrap(),
        }
    }

    pub fn is_sensitive_key(&self, key: &str) -> bool {
        let n = norm(key);
        self.sensitive_keys.iter().any(|k| n.contains(k))
    }

    /// Pattern net for free text.
    pub fn redact_text(&self, s: &str) -> RedactedText {
        let mut out = self.private_key.replace_all(s, MARKER).into_owned();
        out = self
            .url_userinfo
            .replace_all(&out, |c: &Captures| {
                format!("{}{}:{}@", &c[1], &c[2], MARKER)
            })
            .into_owned();
        out = self
            .authz
            .replace_all(&out, |c: &Captures| format!("{} {}", &c[1], MARKER))
            .into_owned();
        out = self.token_prefix.replace_all(&out, MARKER).into_owned();
        out = self
            .query
            .replace_all(&out, |c: &Captures| format!("{}{}", &c[1], MARKER))
            .into_owned();
        out = self
            .kv
            .replace_all(&out, |c: &Captures| {
                if &c[3] == MARKER {
                    c[0].to_string()
                } else {
                    format!("{}{}{}", &c[1], &c[2], MARKER)
                }
            })
            .into_owned();
        RedactedText(out)
    }

    /// Scans the text and also the text with line breaks removed (values folded over lines).
    pub fn redact_lines_joined(&self, s: &str) -> RedactedText {
        let direct = self.redact_text(s);
        let joined: String = s
            .split(['\r', '\n'])
            .map(|l| l.trim_start())
            .collect::<Vec<_>>()
            .join("");
        let j = self.redact_text(&joined);
        if j.0 != joined { j } else { direct }
    }

    /// Position-based classification over a JSON document.
    pub fn redact_json(&self, v: &Value) -> Value {
        match v {
            Value::Object(m) => Value::Object(
                m.iter()
                    .map(|(k, val)| {
                        if self.is_sensitive_key(k) {
                            (k.clone(), Value::String(MARKER.into()))
                        } else if self.value_maps.contains(&k.to_lowercase().as_str()) {
                            (k.clone(), self.redact_all_values(val))
                        } else {
                            (k.clone(), self.redact_json(val))
                        }
                    })
                    .collect(),
            ),
            Value::Array(a) => Value::Array(a.iter().map(|x| self.redact_json(x)).collect()),
            Value::String(s) => Value::String(self.redact_text(s).0),
            other => other.clone(),
        }
    }

    fn redact_all_values(&self, v: &Value) -> Value {
        match v {
            Value::Object(m) => Value::Object(
                m.iter()
                    .map(|(k, x)| (k.clone(), self.redact_all_values(x)))
                    .collect(),
            ),
            Value::Array(a) => Value::Array(a.iter().map(|x| self.redact_all_values(x)).collect()),
            Value::Null => Value::Null,
            _ => Value::String(MARKER.into()),
        }
    }

    pub fn redact_json_text(&self, v: &Value) -> RedactedText {
        RedactedText(serde_json::to_string_pretty(&self.redact_json(v)).unwrap_or_default())
    }

    /// Command argument list renderer: `--flag=value` and `--flag value` for sensitive flags.
    pub fn redact_args(&self, args: &[String]) -> Vec<RedactedText> {
        let mut out = Vec::new();
        let mut hide_next = false;
        for a in args {
            if hide_next {
                out.push(RedactedText(MARKER.into()));
                hide_next = false;
                continue;
            }
            if let Some(stripped) = a.strip_prefix('-') {
                let flag = stripped.trim_start_matches('-');
                if let Some((name, _val)) = flag.split_once('=') {
                    if self.is_sensitive_key(name) {
                        out.push(RedactedText(format!(
                            "{}{}={}",
                            &a[..a.len() - flag.len()],
                            name,
                            MARKER
                        )));
                        continue;
                    }
                } else if self.is_sensitive_key(flag) {
                    out.push(RedactedText(a.clone()));
                    hide_next = true;
                    continue;
                }
            }
            out.push(self.redact_text(a));
        }
        out
    }

    pub fn redact_url(&self, u: &str) -> RedactedText {
        self.redact_text(u)
    }

    /// Redacts a whole client source line by line for a raw diff or a raw view. Besides the pattern
    /// net of `redact_text`, every value inside an `env`, `environment`, `headers`, `http_headers`
    /// or `env_http_headers` map is replaced, whatever its key: a TOML table of that name, a JSON
    /// object of that name over several lines, an inline table or object, and a dotted key. One entry
    /// per line, without the line break. A line keeps its number, so a diff can use the result by index.
    pub fn redact_source_lines(&self, text: &str) -> Vec<RedactedText> {
        use std::sync::OnceLock;
        struct Res {
            header: Regex,
            inline: Regex,
            json_key: Regex,
            json_member: Regex,
            dotted: Regex,
        }
        static RES: OnceLock<Res> = OnceLock::new();
        #[allow(clippy::unwrap_used)] // literal patterns, exercised by the tests
        let res = RES.get_or_init(|| Res {
            header: Regex::new(r#"^\s*\[\[?\s*([^\]]*?)\s*\]\]?\s*(#.*)?$"#).unwrap(),
            inline: Regex::new(
                r#"(?i)(["']?(?:env|environment|headers|http_headers|env_http_headers)["']?\s*[=:]\s*)\{[^{}]*\}"#,
            )
            .unwrap(),
            json_key: Regex::new(
                r#"(?i)^\s*"(?:env|environment|headers|http_headers|env_http_headers)"\s*:\s*\{"#,
            )
            .unwrap(),
            json_member: Regex::new(r#"^(\s*"[^"]*"\s*:\s*)(.*?)(,?)\s*$"#).unwrap(),
            dotted: Regex::new(
                r#"(?i)^(\s*(?:env|environment|headers|http_headers|env_http_headers)\.[^=\s]+\s*=\s*)(.*)$"#,
            )
            .unwrap(),
        });
        let map_names = [
            "env",
            "environment",
            "headers",
            "http_headers",
            "env_http_headers",
        ];
        let mut in_table = false;
        let mut json_depth: i32 = 0;
        let mut out = Vec::new();
        for raw in text.split('\n') {
            let line = raw.strip_suffix('\r').unwrap_or(raw);
            let braces = |s: &str| -> i32 {
                let opens = i32::try_from(s.matches('{').count()).unwrap_or(0);
                let closes = i32::try_from(s.matches('}').count()).unwrap_or(0);
                opens - closes
            };
            let shown: String = if json_depth > 0 {
                let trimmed = line.trim();
                let next = json_depth + braces(line);
                let replaced = if trimmed == "}" || trimmed == "}," {
                    line.to_owned()
                } else if let Some(c) = res.json_member.captures(line) {
                    let tail = if c[2].starts_with('{') { "{" } else { MARKER };
                    format!("{}{}{}", &c[1], tail, &c[3])
                } else {
                    MARKER.to_owned()
                };
                json_depth = next.max(0);
                replaced
            } else if let Some(c) = res.header.captures(line) {
                let last = c[1]
                    .rsplit('.')
                    .next()
                    .unwrap_or("")
                    .trim_matches(|ch| ch == '"' || ch == '\'')
                    .to_ascii_lowercase();
                in_table = map_names.contains(&last.as_str());
                line.to_owned()
            } else if in_table && line.contains('=') && !line.trim_start().starts_with('#') {
                let (k, _) = line.split_once('=').unwrap_or((line, ""));
                format!("{k}= {MARKER}")
            } else if res.json_key.is_match(line) {
                let d = braces(line);
                json_depth = d.max(0);
                if d == 0 {
                    res.inline
                        .replace_all(line, |c: &Captures| format!("{}{{ {MARKER} }}", &c[1]))
                        .into_owned()
                } else {
                    line.to_owned()
                }
            } else if let Some(c) = res.dotted.captures(line) {
                format!("{}{MARKER}", &c[1])
            } else {
                res.inline
                    .replace_all(line, |c: &Captures| format!("{}{{ {MARKER} }}", &c[1]))
                    .into_owned()
            };
            out.push(self.redact_text(&shown));
        }
        out
    }

    /// Final net over serialized output (fail-closed check): the text must be unchanged by redaction.
    pub fn final_check(&self, serialized: &str) -> Result<(), &'static str> {
        if self.redact_text(serialized).0 == serialized {
            Ok(())
        } else {
            Err("diagnostics_unredacted")
        }
    }
}

/// Sinks: each accepts only `RedactedText`.
#[derive(Debug)]
pub struct ViewModelRow {
    pub label: String,
}
impl ViewModelRow {
    pub fn new(t: &RedactedText) -> Self {
        ViewModelRow { label: t.0.clone() }
    }
}
#[derive(Debug)]
pub struct ClipboardPayload(pub String);
impl ClipboardPayload {
    pub fn build(t: &RedactedText) -> Self {
        ClipboardPayload(t.0.clone())
    }
}
pub fn accessible_name(label: &RedactedText, role: &'static str) -> String {
    format!("{role}: {}", label.0)
}
pub fn render_fields(fields: &[SafeField]) -> String {
    fields
        .iter()
        .map(|f| match f {
            SafeField::Text(k, v) => format!("{k}={:?}", v.0),
            SafeField::Num(k, v) => format!("{k}={v}"),
            SafeField::Bool(k, v) => format!("{k}={v}"),
            SafeField::Code(k, v) => format!("{k}={v}"),
        })
        .collect::<Vec<_>>()
        .join(" ")
}
