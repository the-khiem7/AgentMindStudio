//! Row types, vocabularies, validation and errors of the observation repositories (AMS-D43).
//!
//! The types belong to the store: the application layer maps its own domain types to them. Every
//! text field is validated here before it reaches SQL, and the schema bounds the same columns
//! again with `CHECK` constraints, so neither a secret value nor file content has a column to
//! live in (INV-11, INV-31). Error values never carry the rejected input.

use rusqlite::ErrorCode;

use crate::StoreCode;

/// A 16-byte identifier (UUID v7 chosen by the caller).
pub type Id = [u8; 16];

macro_rules! text_enum {
    ($(#[$meta:meta])* $name:ident { $($(#[$vmeta:meta])* $var:ident => $text:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum $name { $($(#[$vmeta])* $var),+ }
        impl $name {
            /// The stored spelling.
            pub fn as_str(self) -> &'static str {
                match self { $(Self::$var => $text),+ }
            }
            /// Parses the stored spelling.
            pub fn parse(s: &str) -> Option<Self> {
                match s { $($text => Some(Self::$var),)+ _ => None }
            }
        }
    };
}

text_enum! {
    /// How a recorded scan run ended.
    RunState {
        /// The scan ran to the end.
        Completed => "completed",
        /// The user cancelled the scan; the observations are partial.
        Cancelled => "cancelled",
        /// The scan stopped on an error; the observations are partial.
        Failed => "failed",
    }
}

text_enum! {
    /// What the scan found for one client surface.
    DetectionState {
        /// The client was found.
        Detected => "detected",
        /// No trace of the client.
        NotFound => "not_found",
        /// The client exists but could not be read.
        Unreadable => "unreadable",
        /// The client exists in a version the adapter does not support.
        UnsupportedVersion => "unsupported_version",
    }
}

text_enum! {
    /// The scope of a source.
    Scope {
        /// User or global scope.
        User => "user",
        /// A project layer.
        Project => "project",
        /// A workspace layer.
        Workspace => "workspace",
        /// A profile layer.
        Profile => "profile",
        /// Organization or machine policy.
        Managed => "managed",
        /// Non-portable client state.
        RuntimeState => "runtime_state",
        /// Owned by another package.
        PluginProvided => "plugin_provided",
    }
}

text_enum! {
    /// The format of a source.
    Format {
        /// JSON.
        Json => "json",
        /// JSON with comments.
        Jsonc => "jsonc",
        /// TOML.
        Toml => "toml",
        /// Markdown with front matter.
        MarkdownFrontMatter => "markdown_front_matter",
        /// Plain Markdown.
        Markdown => "markdown",
    }
}

text_enum! {
    /// The confidence the adapter attaches to what it read.
    Confidence {
        /// Verified against the client.
        Verified => "verified",
        /// Compatible with a verified version.
        Compatible => "compatible",
        /// Not verified.
        Unverified => "unverified",
        /// Unknown.
        Unknown => "unknown",
    }
}

text_enum! {
    /// The outcome of reading the bytes of a source.
    ReadState {
        /// Read in full.
        Present => "present",
        /// No such file.
        NotFound => "not_found",
        /// The file could not be read.
        Unreadable => "unreadable",
        /// Over the size bound.
        TooLarge => "too_large",
    }
}

text_enum! {
    /// The outcome of parsing a source.
    ParseState {
        /// Parsed.
        Valid => "valid",
        /// No content.
        Empty => "empty",
        /// Malformed.
        Malformed => "malformed",
        /// Not readable, so not parsed.
        Unreadable => "unreadable",
        /// Not found, so not parsed.
        NotFound => "not_found",
        /// A schema version the adapter does not support.
        UnsupportedSchema => "unsupported_schema",
    }
}

text_enum! {
    /// The kind of an observed item.
    ArtefactKind {
        /// An MCP server entry.
        McpServer => "mcp_server",
        /// A skill.
        Skill => "skill",
        /// An instruction or rule.
        Instruction => "instruction",
    }
}

/// A client surface found (or not) by one scan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientRecord {
    /// Surface identifier, lower-case letters, digits and `_`.
    pub surface_id: String,
    /// Version text of the client when known.
    pub version: Option<String>,
    /// Whether the client was detected.
    pub state: DetectionState,
}

/// One position of a diagnostic inside a source. No message text is stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagnosticRecord {
    /// A stable code such as `AMS-ADP-005`.
    pub code: String,
    /// 1-based line, when known.
    pub line: Option<u32>,
    /// 1-based column; needs a line.
    pub column: Option<u32>,
}

/// One normalized item found in a source. The fingerprint is a SHA-256 digest of its normalized form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemRecord {
    /// What the item is.
    pub kind: ArtefactKind,
    /// The normalized identity (a name, never a URL or an address).
    pub identity: String,
    /// SHA-256 of the normalized item.
    pub fingerprint: [u8; 32],
    /// Client-native names of the item, sorted and unique.
    pub aliases: Vec<String>,
}

/// One source as a scan observed it, with its items and diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceRecord {
    /// The adapter's source identifier; unique within a run.
    pub key: String,
    /// The consuming surface.
    pub surface_id: String,
    /// The tokenized path (`$NAME/rel`, `token:name/rel` or `rel:a/b`).
    pub path_token: String,
    /// Scope of the source.
    pub scope: Scope,
    /// Ownership code, lower-case letters and `_`.
    pub ownership: String,
    /// Format of the source.
    pub format: Format,
    /// Adapter confidence.
    pub confidence: Confidence,
    /// Outcome of reading.
    pub read_state: ReadState,
    /// Outcome of parsing.
    pub parse_state: ParseState,
    /// Length of the bytes read, when read.
    pub byte_length: Option<u64>,
    /// SHA-256 of the bytes read (the bytes themselves are never stored).
    pub fingerprint: Option<[u8; 32]>,
    /// Version of the adapter that produced the items.
    pub adapter_version: Option<String>,
    /// Items found in the source.
    pub items: Vec<ItemRecord>,
    /// Diagnostics of the source.
    pub diagnostics: Vec<DiagnosticRecord>,
}

/// A scan run with everything it observed, as it is written and as it is read back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanRecord {
    /// Run identifier (UUID v7).
    pub id: Id,
    /// How the run ended.
    pub state: RunState,
    /// Stable code when the run did not complete.
    pub reason_code: Option<String>,
    /// UTC milliseconds.
    pub started_at: i64,
    /// UTC milliseconds, not before `started_at`.
    pub finished_at: i64,
    /// Detection result per surface.
    pub clients: Vec<ClientRecord>,
    /// Observed sources.
    pub sources: Vec<SourceRecord>,
}

/// One line of the scan run list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanRunSummary {
    /// Run identifier.
    pub id: Id,
    /// How the run ended.
    pub state: RunState,
    /// Stable code when the run did not complete.
    pub reason_code: Option<String>,
    /// UTC milliseconds.
    pub started_at: i64,
    /// UTC milliseconds.
    pub finished_at: i64,
    /// Number of detected-client rows.
    pub clients: u64,
    /// Number of sources.
    pub sources: u64,
    /// Number of observed items.
    pub items: u64,
}

/// Errors of the observation repositories. None carries the rejected input.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ObservationError {
    /// A field failed validation before any write.
    #[error("AMS-STORE-101 invalid observation field `{field}`")]
    Invalid {
        /// The name of the rejected field.
        field: &'static str,
    },
    /// A write conflicts with stored rows (duplicate run, source, item or alias).
    #[error("AMS-STORE-102 observation conflicts with stored rows")]
    Conflict,
    /// A stored row holds a value outside its vocabulary.
    #[error("AMS-STORE-103 stored observation row is not readable")]
    Corrupt,
    /// The database refused the operation.
    #[error("AMS-STORE-104 store operation failed: {0:?}")]
    Store(StoreCode),
}

impl From<rusqlite::Error> for ObservationError {
    fn from(e: rusqlite::Error) -> Self {
        if e.sqlite_error_code() == Some(ErrorCode::ConstraintViolation) {
            ObservationError::Conflict
        } else {
            ObservationError::Store(StoreCode::from(e))
        }
    }
}

fn invalid(field: &'static str) -> ObservationError {
    ObservationError::Invalid { field }
}

fn charset(s: &str, ok: impl Fn(char) -> bool) -> bool {
    s.chars().all(ok)
}

fn lower_code(
    field: &'static str,
    s: &str,
    max: usize,
    digits: bool,
) -> Result<(), ObservationError> {
    let first = s.chars().next().is_some_and(|c| c.is_ascii_lowercase());
    let rest = charset(s, |c| {
        c.is_ascii_lowercase() || c == '_' || (digits && c.is_ascii_digit())
    });
    if first && rest && s.len() <= max {
        Ok(())
    } else {
        Err(invalid(field))
    }
}

/// A name: bounded, no control characters, no URL scheme separator, no `@`.
fn name(field: &'static str, s: &str, max: usize) -> Result<(), ObservationError> {
    if s.is_empty()
        || s.len() > max
        || s.chars().any(char::is_control)
        || s.contains("://")
        || s.contains('@')
    {
        Err(invalid(field))
    } else {
        Ok(())
    }
}

fn version_text(field: &'static str, s: &str) -> Result<(), ObservationError> {
    let ok = !s.is_empty()
        && s.len() <= 64
        && charset(s, |c| {
            c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '_' | '-')
        });
    if ok { Ok(()) } else { Err(invalid(field)) }
}

/// A tokenized path: never absolute, never a drive letter, backslash, scheme or `..` segment.
pub(crate) fn path_token(field: &'static str, s: &str) -> Result<(), ObservationError> {
    let mut chars = s.chars();
    let drive =
        matches!((chars.next(), chars.next()), (Some(a), Some(':')) if a.is_ascii_alphabetic());
    if s.is_empty()
        || s.len() > 400
        || s.chars().any(char::is_control)
        || s.contains('\\')
        || s.contains("://")
        || s.starts_with('/')
        || drive
        || s.split('/').any(|seg| seg == "..")
    {
        Err(invalid(field))
    } else {
        Ok(())
    }
}

fn diagnostic_code(code: &str) -> Result<(), ObservationError> {
    let ok = (5..=32).contains(&code.len())
        && code.starts_with("AMS-")
        && charset(code, |c| {
            c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-'
        });
    if ok {
        Ok(())
    } else {
        Err(invalid("diagnostic.code"))
    }
}

/// Validates a whole record before any write.
pub(crate) fn validate(r: &ScanRecord) -> Result<(), ObservationError> {
    if r.finished_at < r.started_at {
        return Err(invalid("finished_at"));
    }
    if let Some(c) = &r.reason_code {
        diagnostic_code(c).map_err(|_| invalid("reason_code"))?;
    }
    for c in &r.clients {
        lower_code("client.surface_id", &c.surface_id, 40, true)?;
        if let Some(v) = &c.version {
            version_text("client.version", v)?;
        }
    }
    for s in &r.sources {
        name("source.key", &s.key, 100)?;
        lower_code("source.surface_id", &s.surface_id, 40, true)?;
        path_token("source.path_token", &s.path_token)?;
        lower_code("source.ownership", &s.ownership, 32, false)?;
        if s.fingerprint.is_some() != s.byte_length.is_some() {
            return Err(invalid("source.fingerprint"));
        }
        if s.read_state == ReadState::Present && s.fingerprint.is_none() {
            return Err(invalid("source.fingerprint"));
        }
        if s.byte_length.is_some_and(|n| i64::try_from(n).is_err()) {
            return Err(invalid("source.byte_length"));
        }
        if let Some(v) = &s.adapter_version {
            version_text("source.adapter_version", v)?;
        }
        for i in &s.items {
            name("item.identity", &i.identity, 200)?;
            for a in &i.aliases {
                name("item.alias", a, 200)?;
            }
        }
        for d in &s.diagnostics {
            diagnostic_code(&d.code)?;
            if d.line == Some(0) || d.column == Some(0) || (d.column.is_some() && d.line.is_none())
            {
                return Err(invalid("diagnostic.position"));
            }
        }
    }
    Ok(())
}
