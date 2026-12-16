#![allow(dead_code)]
//! Edit helpers for the SPK-6 corpus: JSON and JSONC through the jsonc-parser CST, TOML through
//! toml_edit. Each helper returns the candidate text; the caller runs the envelope check.
use jsonc_parser::common::Ranged;
use jsonc_parser::cst::{CstInputValue, CstRootNode};
use jsonc_parser::{CollectOptions, ParseOptions, ast, parse_to_ast};
use std::ops::Range;

/// Blocked write: maps to `AMS-ADP-010` (lossy write blocked).
#[derive(Debug, PartialEq, Eq)]
pub enum Blocked {
    Malformed,
    DuplicateKey,
    WrongType,
    NotFound,
}

pub fn strict_json() -> ParseOptions {
    ParseOptions {
        allow_comments: false,
        allow_trailing_commas: false,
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

pub fn strict_jsonc() -> ParseOptions {
    ParseOptions {
        allow_comments: true,
        allow_trailing_commas: true,
        ..strict_json()
    }
}

pub const BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];

pub fn split_bom(b: &[u8]) -> (bool, &str) {
    let has = b.starts_with(&BOM);
    (
        has,
        std::str::from_utf8(if has { &b[3..] } else { b }).unwrap_or(""),
    )
}

/// Run `f` on the AST root object of `text`.
pub fn with_root_object<T>(
    text: &str,
    opts: &ParseOptions,
    f: impl FnOnce(&ast::Object) -> T,
) -> Option<T> {
    let r = parse_to_ast(text, &CollectOptions::default(), opts).ok()?;
    match r.value? {
        ast::Value::Object(o) => Some(f(&o)),
        _ => None,
    }
}

fn find_prop<'a, 'b>(o: &'b ast::Object<'a>, name: &str) -> Option<&'b ast::ObjectProp<'a>> {
    o.properties.iter().find(|p| p.name.as_str() == name)
}

/// True when any object anywhere in the document repeats a key.
pub fn has_duplicate_keys(text: &str, opts: &ParseOptions) -> bool {
    fn walk(v: &ast::Value) -> bool {
        match v {
            ast::Value::Object(o) => {
                let mut seen = std::collections::BTreeSet::new();
                o.properties
                    .iter()
                    .any(|p| !seen.insert(p.name.as_str().to_string()) || walk(&p.value))
            }
            ast::Value::Array(a) => a.elements.iter().any(walk),
            _ => false,
        }
    }
    parse_to_ast(text, &CollectOptions::default(), opts)
        .ok()
        .and_then(|r| r.value)
        .is_some_and(|v| walk(&v))
}

/// Range of the container object's content where an appended property may land:
/// from the end of the last property (or just after `{`) to just before `}`.
pub fn append_envelope(text: &str, opts: &ParseOptions, path: &[&str]) -> Option<Range<usize>> {
    with_root_object(text, opts, |root| {
        let mut o = root;
        for k in path {
            match &find_prop(o, k)?.value {
                ast::Value::Object(inner) => o = inner,
                _ => return None,
            }
        }
        let start = o
            .properties
            .last()
            .map_or(o.range.start + 1, |p| p.range.end);
        Some(start..o.range.end - 1)
    })
    .flatten()
}

/// Range of one property's value: the only bytes a one-field edit may change.
pub fn value_envelope(text: &str, opts: &ParseOptions, path: &[&str]) -> Option<Range<usize>> {
    with_root_object(text, opts, |root| {
        let mut o = root;
        let mut out = None;
        for (i, k) in path.iter().enumerate() {
            let p = find_prop(o, k)?;
            if i + 1 == path.len() {
                out = Some(p.value.range().start..p.value.range().end);
            } else if let ast::Value::Object(inner) = &p.value {
                o = inner;
            } else {
                return None;
            }
        }
        out
    })
    .flatten()
}

/// Range allowed for removing property `name` of the container at `path`: from the end of the
/// previous property (or after `{`) to the start of the next (or before `}`).
pub fn remove_envelope(
    text: &str,
    opts: &ParseOptions,
    path: &[&str],
    name: &str,
) -> Option<Range<usize>> {
    with_root_object(text, opts, |root| {
        let mut o = root;
        for k in path {
            match &find_prop(o, k)?.value {
                ast::Value::Object(inner) => o = inner,
                _ => return None,
            }
        }
        let i = o.properties.iter().position(|p| p.name.as_str() == name)?;
        let start = if i == 0 {
            o.range.start + 1
        } else {
            o.properties[i - 1].range.end
        };
        let end = o
            .properties
            .get(i + 1)
            .map_or(o.range.end - 1, |p| p.range.start);
        Some(start..end)
    })
    .flatten()
}

fn container(root: &CstRootNode, path: &[&str]) -> Result<jsonc_parser::cst::CstObject, Blocked> {
    let mut o = root.object_value().ok_or(Blocked::WrongType)?;
    for k in path {
        o = match o.get(k) {
            Some(p) => p.object_value().ok_or(Blocked::WrongType)?,
            None => o.object_value_or_create(k).ok_or(Blocked::WrongType)?,
        };
    }
    Ok(o)
}

fn parse_checked(text: &str, opts: &ParseOptions) -> Result<CstRootNode, Blocked> {
    // jsonc-parser's CST does not reject comments when `allow_comments` is false (proof J15), so a
    // JSON-only file is validated by serde_json first (the differential rule of SPK-6, section 3.1).
    if !opts.allow_comments && serde_json::from_str::<serde_json::Value>(text).is_err() {
        return Err(Blocked::Malformed);
    }
    if has_duplicate_keys(text, opts) {
        return Err(Blocked::DuplicateKey);
    }
    CstRootNode::parse(text, opts).map_err(|_| Blocked::Malformed)
}

/// Append `name: value` to the object at `path`, creating the path when absent.
pub fn add_property(
    text: &str,
    opts: &ParseOptions,
    path: &[&str],
    name: &str,
    value: CstInputValue,
) -> Result<String, Blocked> {
    let root = parse_checked(text, opts)?;
    let o = container(&root, path)?;
    o.append(name, value);
    Ok(root.to_string())
}

/// Replace the value at `path` (last element is the property name).
pub fn set_value(
    text: &str,
    opts: &ParseOptions,
    path: &[&str],
    value: CstInputValue,
) -> Result<String, Blocked> {
    let root = parse_checked(text, opts)?;
    let (last, parents) = path.split_last().ok_or(Blocked::NotFound)?;
    let o = container(&root, parents)?;
    o.get(last).ok_or(Blocked::NotFound)?.set_value(value);
    Ok(root.to_string())
}

pub fn remove_property(
    text: &str,
    opts: &ParseOptions,
    path: &[&str],
    name: &str,
) -> Result<String, Blocked> {
    let root = parse_checked(text, opts)?;
    let o = container(&root, path)?;
    o.get(name).ok_or(Blocked::NotFound)?.remove();
    Ok(root.to_string())
}

pub fn eol_swap(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\n', "\r\n")
}
