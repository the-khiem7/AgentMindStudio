//! The strict JSON reader of the setup file, the canonical bytes and the checksum (AMS-D133).
//!
//! The reader keeps every member in order and refuses a repeated member name at any level, so a
//! second `servers` member cannot hide content from the checksum. The canonical form is the whole
//! object without the `sha256` member, keys sorted bytewise, no whitespace, servers sorted bytewise
//! by name, `args` and every other array in their original order. The checksum is the hex of
//! `SHA256("ams.setup.v1\n" + canonical)`; it detects damage and edits and does not prove authorship.

use std::fmt;

use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use sha2::{Digest, Sha256};

use super::error::SetupError;

pub const DOMAIN: &[u8] = b"ams.setup.v1\n";

/// A parsed JSON value that keeps member order and knows integers from floats.
#[derive(Clone, Debug, PartialEq)]
pub enum J {
    Null,
    Bool(bool),
    Int(i128),
    Float(f64),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

impl J {
    pub fn get(&self, key: &str) -> Option<&J> {
        match self {
            J::Obj(m) => m.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            J::Str(s) => Some(s),
            _ => None,
        }
    }

    /// The deepest nesting of arrays and objects; a scalar is 0, the root object 1.
    pub fn depth(&self) -> usize {
        match self {
            J::Arr(a) => 1 + a.iter().map(J::depth).max().unwrap_or(0),
            J::Obj(m) => 1 + m.iter().map(|(_, v)| v.depth()).max().unwrap_or(0),
            _ => 0,
        }
    }
}

struct JVisitor;

impl<'de> Visitor<'de> for JVisitor {
    type Value = J;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON value")
    }
    fn visit_unit<E>(self) -> Result<J, E> {
        Ok(J::Null)
    }
    fn visit_none<E>(self) -> Result<J, E> {
        Ok(J::Null)
    }
    fn visit_bool<E>(self, v: bool) -> Result<J, E> {
        Ok(J::Bool(v))
    }
    fn visit_i64<E>(self, v: i64) -> Result<J, E> {
        Ok(J::Int(i128::from(v)))
    }
    fn visit_u64<E>(self, v: u64) -> Result<J, E> {
        Ok(J::Int(i128::from(v)))
    }
    fn visit_f64<E>(self, v: f64) -> Result<J, E> {
        Ok(J::Float(v))
    }
    fn visit_str<E>(self, v: &str) -> Result<J, E> {
        Ok(J::Str(v.to_owned()))
    }
    fn visit_string<E>(self, v: String) -> Result<J, E> {
        Ok(J::Str(v))
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<J, A::Error> {
        let mut out = Vec::new();
        while let Some(v) = seq.next_element::<J>()? {
            out.push(v);
        }
        Ok(J::Arr(out))
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<J, A::Error> {
        let mut out: Vec<(String, J)> = Vec::new();
        while let Some(k) = map.next_key::<String>()? {
            if out.iter().any(|(e, _)| *e == k) {
                return Err(serde::de::Error::custom("repeated member"));
            }
            let v = map.next_value::<J>()?;
            out.push((k, v));
        }
        Ok(J::Obj(out))
    }
}

impl<'de> Deserialize<'de> for J {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<J, D::Error> {
        d.deserialize_any(JVisitor)
    }
}

/// Reads the bytes as one JSON document. Invalid UTF-8, a byte order mark, text after the value,
/// a repeated member and a cut file are `Malformed`; a nesting beyond the reader's own recursion
/// limit is `TooLarge` (the limit of the format is checked by the caller).
pub fn read_json(bytes: &[u8]) -> Result<J, SetupError> {
    match serde_json::from_slice::<J>(bytes) {
        Ok(v) => Ok(v),
        Err(e) => {
            if e.to_string().contains("recursion limit") {
                Err(SetupError::TooLarge)
            } else {
                Err(SetupError::Malformed)
            }
        }
    }
}

fn quote(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_default()
}

/// Appends the canonical form of one value.
fn write_canonical(v: &J, out: &mut String, sort_servers: bool) {
    match v {
        J::Null => out.push_str("null"),
        J::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        J::Int(i) => out.push_str(&i.to_string()),
        J::Float(f) => match serde_json::Number::from_f64(*f) {
            Some(n) => out.push_str(&n.to_string()),
            None => out.push_str("null"),
        },
        J::Str(s) => out.push_str(&quote(s)),
        J::Arr(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_canonical(x, out, false);
            }
            out.push(']');
        }
        J::Obj(m) => {
            let mut idx: Vec<usize> = (0..m.len()).collect();
            idx.sort_by(|a, b| m[*a].0.as_bytes().cmp(m[*b].0.as_bytes()));
            out.push('{');
            for (n, i) in idx.into_iter().enumerate() {
                if n > 0 {
                    out.push(',');
                }
                let (k, x) = &m[i];
                out.push_str(&quote(k));
                out.push(':');
                if sort_servers && k == "servers" {
                    write_servers(x, out);
                } else {
                    write_canonical(x, out, false);
                }
            }
            out.push('}');
        }
    }
}

/// Servers sorted bytewise by name when every element is an object with a string name; any other
/// array keeps its order (the shape check refuses it later).
fn write_servers(v: &J, out: &mut String) {
    if let J::Arr(a) = v {
        let names: Option<Vec<&str>> = a
            .iter()
            .map(|s| s.get("name").and_then(J::as_str))
            .collect();
        if let Some(names) = names {
            let mut idx: Vec<usize> = (0..a.len()).collect();
            idx.sort_by(|x, y| names[*x].as_bytes().cmp(names[*y].as_bytes()));
            out.push('[');
            for (n, i) in idx.into_iter().enumerate() {
                if n > 0 {
                    out.push(',');
                }
                write_canonical(&a[i], out, false);
            }
            out.push(']');
            return;
        }
    }
    write_canonical(v, out, false);
}

/// The canonical bytes of a root object: every member except `sha256`.
pub fn canonical(root: &J) -> String {
    let stripped = match root {
        J::Obj(m) => J::Obj(m.iter().filter(|(k, _)| k != "sha256").cloned().collect()),
        other => other.clone(),
    };
    let mut out = String::new();
    write_canonical(&stripped, &mut out, true);
    out
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// `SHA256("ams.setup.v1\n" + canonical)` as 64 lowercase hex characters.
pub fn checksum(canonical: &str) -> String {
    let mut h = Sha256::new();
    h.update(DOMAIN);
    h.update(canonical.as_bytes());
    hex(&h.finalize())
}

/// SHA-256 of raw bytes as hex, the source hash of a file that was read.
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}
