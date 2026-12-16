//! Typed settings stored in the database (AMS-D43).
//!
//! The `setting` table restricts `kind` to `bool`, `int`, `enum` and `path_token`. The value is
//! validated here against its kind before it is written, so a credential-shaped string cannot be
//! stored through this API.
use rusqlite::{Connection, OptionalExtension};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Bool(bool),
    Int(i64),
    /// An enum member and the set of allowed members.
    Enum(String),
    /// A path made of a token prefix and relative segments, never a resolved absolute path.
    PathToken(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingError {
    NotAllowed(&'static str),
    UnknownKey,
    Sql(String),
}

impl From<rusqlite::Error> for SettingError {
    fn from(e: rusqlite::Error) -> Self {
        SettingError::Sql(e.to_string())
    }
}

/// One declared setting: key, kind, default and (for enums) the allowed members.
#[derive(Debug)]
pub struct Declared {
    pub key: &'static str,
    pub kind: &'static str,
    pub default: &'static str,
    pub members: &'static [&'static str],
}

pub const DECLARED: &[Declared] = &[
    Declared {
        key: "ui.theme",
        kind: "enum",
        default: "system",
        members: &["system", "light", "dark"],
    },
    Declared {
        key: "scan.max_depth",
        kind: "int",
        default: "8",
        members: &[],
    },
    Declared {
        key: "scan.follow_junctions",
        kind: "bool",
        default: "false",
        members: &[],
    },
    Declared {
        key: "snapshots.keep_operations",
        kind: "int",
        default: "50",
        members: &[],
    },
    Declared {
        key: "ui.window_x",
        kind: "int",
        default: "0",
        members: &[],
    },
    Declared {
        key: "ui.window_y",
        kind: "int",
        default: "0",
        members: &[],
    },
    Declared {
        key: "ui.window_width",
        kind: "int",
        default: "0",
        members: &[],
    },
    Declared {
        key: "ui.window_height",
        kind: "int",
        default: "0",
        members: &[],
    },
    Declared {
        key: "ui.window_maximized",
        kind: "bool",
        default: "false",
        members: &[],
    },
    Declared {
        key: "paths.custom_root",
        kind: "path_token",
        default: "",
        members: &[],
    },
];

fn decl(key: &str) -> Result<&'static Declared, SettingError> {
    DECLARED
        .iter()
        .find(|d| d.key == key)
        .ok_or(SettingError::UnknownKey)
}

/// A path token is `token:<name>` or `rel:<segment>/<segment>`; letters, digits, `.`, `_`, `-` and
/// spaces only. A drive letter, a scheme, `@` or `\` is refused.
fn valid_path_token(v: &str) -> bool {
    let Some((prefix, rest)) = v.split_once(':') else {
        return false;
    };
    matches!(prefix, "token" | "rel")
        && !rest.is_empty()
        && rest.len() <= 200
        && !rest.split('/').any(|s| s.is_empty() || s == "..")
        && rest
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '-' | ' ' | '/'))
}

fn encode(d: &Declared, v: &Value) -> Result<String, SettingError> {
    match (d.kind, v) {
        ("bool", Value::Bool(b)) => Ok(b.to_string()),
        ("int", Value::Int(i)) => Ok(i.to_string()),
        ("enum", Value::Enum(m)) if d.members.contains(&m.as_str()) => Ok(m.clone()),
        ("enum", Value::Enum(_)) => Err(SettingError::NotAllowed("enum member")),
        ("path_token", Value::PathToken(p)) if valid_path_token(p) => Ok(p.clone()),
        ("path_token", Value::PathToken(_)) => Err(SettingError::NotAllowed("path token")),
        _ => Err(SettingError::NotAllowed("kind mismatch")),
    }
}

fn decode(d: &Declared, raw: &str) -> Value {
    match d.kind {
        "bool" => Value::Bool(raw == "true"),
        "int" => Value::Int(raw.parse().unwrap_or(0)),
        "enum" => Value::Enum(raw.to_string()),
        _ => Value::PathToken(raw.to_string()),
    }
}

pub fn set(c: &Connection, key: &str, v: &Value) -> Result<(), SettingError> {
    let d = decl(key)?;
    let raw = encode(d, v)?;
    c.execute(
        "INSERT INTO setting (key, kind, value) VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET kind = excluded.kind, value = excluded.value",
        (key, d.kind, raw),
    )?;
    Ok(())
}

/// The stored value, or the declared default when the key was never written.
pub fn get(c: &Connection, key: &str) -> Result<Value, SettingError> {
    let d = decl(key)?;
    let stored: Option<(String, String)> = c
        .query_row(
            "SELECT kind, value FROM setting WHERE key = ?1",
            [key],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    match stored {
        Some((kind, raw)) if kind == d.kind => Ok(decode(d, &raw)),
        _ => Ok(decode(d, d.default)),
    }
}
