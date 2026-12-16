//! Front matter of Markdown files (AMS-D40): an own splitter (algorithm FM-1) and a strict YAML read
//! through `saphyr` `MarkedYaml`. Duplicate keys and any alias token are rejected before parsing, and
//! the block from the opening `---` to the end of the closing delimiter is capped at 64 KiB.
//! Parser errors are dropped: only the closed `Invalid` kind leaves this module, because YAML
//! errors can quote the offending text.
use saphyr::{LoadableYamlNode, MarkedYaml, Scalar, YamlData};
use std::collections::BTreeSet;
use std::ops::Range;

/// Cap on the block from the opening line to the end of the closing line.
pub const MAX_BLOCK: usize = 64 * 1024;

/// How the closing delimiter is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Close {
    Dashes,
    Dots,
}

/// Result of the byte-level split.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Split {
    /// No block at byte 0 of the text (after an optional BOM).
    None,
    Parsed {
        bom: bool,
        /// Content between the delimiter lines, in coordinates of the original bytes.
        yaml_range: Range<usize>,
        /// First byte after the closing line and its end of line.
        body_start: usize,
        close: Close,
    },
    /// Opening line without a closing line.
    Unterminated { bom: bool },
    /// Block longer than `MAX_BLOCK`.
    TooLarge { bom: bool },
}

fn line_end(b: &[u8], from: usize) -> (usize, usize) {
    match b[from..].iter().position(|c| *c == b'\n') {
        Some(p) => {
            let nl = from + p;
            let content_end = if nl > from && b[nl - 1] == b'\r' {
                nl - 1
            } else {
                nl
            };
            (content_end, nl + 1)
        }
        None => (b.len(), b.len()),
    }
}

fn is_delim(line: &[u8], delim: &[u8]) -> bool {
    line.starts_with(delim)
        && line[delim.len()..]
            .iter()
            .all(|c| *c == b' ' || *c == b'\t')
}

/// Splits `bytes` into the front-matter block and the body. Total: never panics.
pub fn split(bytes: &[u8]) -> Split {
    let bom = bytes.starts_with(&[0xEF, 0xBB, 0xBF]);
    let base = if bom { 3 } else { 0 };
    let b = bytes;
    if base >= b.len() {
        return Split::None;
    }
    let (open_end, after_open) = line_end(b, base);
    if !is_delim(&b[base..open_end], b"---") || (after_open == open_end && open_end == b.len()) {
        return Split::None;
    }
    let mut pos = after_open;
    while pos < b.len() {
        let (end, next) = line_end(b, pos);
        let line = &b[pos..end];
        if is_delim(line, b"---") || is_delim(line, b"...") {
            if end - base > MAX_BLOCK {
                return Split::TooLarge { bom };
            }
            let close = if line.starts_with(b"...") {
                Close::Dots
            } else {
                Close::Dashes
            };
            return Split::Parsed {
                bom,
                yaml_range: after_open..pos,
                body_start: next,
                close,
            };
        }
        if end - base > MAX_BLOCK {
            return Split::TooLarge { bom };
        }
        pos = next;
    }
    Split::Unterminated { bom }
}

/// A top-level YAML value reduced to what the adapters read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum YamlValue {
    /// A scalar rendered as text (strings, numbers, booleans, null as an empty string).
    Text(String),
    /// A sequence of scalars rendered as text.
    List(Vec<String>),
    /// A nested mapping or a sequence holding non-scalars; only its presence is kept.
    Nested,
}

impl YamlValue {
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(s) => Some(s),
            _ => None,
        }
    }
}

/// Why a front-matter block could not be used. No text of the file is carried.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Invalid {
    Unterminated,
    TooLarge,
    /// The YAML parser rejected the block, or it holds a duplicate key or an alias token.
    Yaml,
    /// The block parsed and is not a mapping.
    NotMapping,
}

/// Outcome of `parse`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrontMatter {
    /// The text does not start with a front-matter block.
    Absent {
        bom: bool,
    },
    Invalid {
        bom: bool,
        kind: Invalid,
    },
    Valid {
        bom: bool,
        /// Top-level keys in file order.
        entries: Vec<(String, YamlValue)>,
        /// First byte of the body.
        body_start: usize,
    },
}

impl FrontMatter {
    pub fn bom(&self) -> bool {
        match self {
            Self::Absent { bom } | Self::Invalid { bom, .. } | Self::Valid { bom, .. } => *bom,
        }
    }
}

/// Reads the front matter of a Markdown file under the strict rules. Total.
pub fn parse(bytes: &[u8]) -> FrontMatter {
    match split(bytes) {
        Split::None => FrontMatter::Absent {
            bom: bytes.starts_with(&[0xEF, 0xBB, 0xBF]),
        },
        Split::Unterminated { bom } => FrontMatter::Invalid {
            bom,
            kind: Invalid::Unterminated,
        },
        Split::TooLarge { bom } => FrontMatter::Invalid {
            bom,
            kind: Invalid::TooLarge,
        },
        Split::Parsed {
            bom,
            yaml_range,
            body_start,
            ..
        } => {
            let Ok(yaml) = std::str::from_utf8(&bytes[yaml_range]) else {
                return FrontMatter::Invalid {
                    bom,
                    kind: Invalid::Yaml,
                };
            };
            match entries_of(yaml) {
                Ok(entries) => FrontMatter::Valid {
                    bom,
                    entries,
                    body_start,
                },
                Err(kind) => FrontMatter::Invalid { bom, kind },
            }
        }
    }
}

fn entries_of(yaml: &str) -> Result<Vec<(String, YamlValue)>, Invalid> {
    if yaml.trim().is_empty() {
        return Ok(Vec::new());
    }
    if has_alias_token(yaml) || has_duplicate_top_level_key(yaml) {
        return Err(Invalid::Yaml);
    }
    let docs = MarkedYaml::load_from_str(yaml).map_err(|_| Invalid::Yaml)?;
    let Some(YamlData::Mapping(map)) = docs.first().map(|d| &d.data) else {
        return Err(Invalid::NotMapping);
    };
    let mut out = Vec::new();
    for (k, v) in map.iter() {
        let YamlData::Value(ks) = &k.data else {
            return Err(Invalid::Yaml);
        };
        out.push((scalar_text(ks), value_of(&v.data)));
    }
    Ok(out)
}

fn scalar_text(s: &Scalar<'_>) -> String {
    match s {
        Scalar::Null => String::new(),
        Scalar::Boolean(b) => b.to_string(),
        Scalar::Integer(i) => i.to_string(),
        Scalar::FloatingPoint(f) => f.to_string(),
        Scalar::String(s) => s.to_string(),
    }
}

fn value_of<'a>(d: &YamlData<'a, MarkedYaml<'a>>) -> YamlValue {
    match d {
        YamlData::Value(s) => YamlValue::Text(scalar_text(s)),
        YamlData::Sequence(items) => {
            let mut out = Vec::new();
            for it in items {
                match &it.data {
                    YamlData::Value(s) => out.push(scalar_text(s)),
                    _ => return YamlValue::Nested,
                }
            }
            YamlValue::List(out)
        }
        _ => YamlValue::Nested,
    }
}

/// Rejects any `*anchor` outside quotes and comments. A conservative scan.
fn has_alias_token(y: &str) -> bool {
    for line in y.lines() {
        let (mut in_s, mut in_d) = (false, false);
        let b: Vec<char> = line.chars().collect();
        for (i, c) in b.iter().enumerate() {
            match c {
                '\'' if !in_d => in_s = !in_s,
                '"' if !in_s => in_d = !in_d,
                '#' if !in_s && !in_d && (i == 0 || b[i - 1] == ' ') => break,
                '*' if !in_s
                    && !in_d
                    && (i == 0 || matches!(b[i - 1], ' ' | '[' | ',' | '{' | ':'))
                    && b.get(i + 1)
                        .is_some_and(|n| n.is_alphanumeric() || *n == '_') =>
                {
                    return true;
                }
                _ => {}
            }
        }
    }
    false
}

/// Duplicate keys at column 0, detected on the text because the parser keeps the last value.
fn has_duplicate_top_level_key(y: &str) -> bool {
    let mut seen = BTreeSet::new();
    for line in y.lines() {
        let first = line.chars().next();
        if first.is_none_or(|c| c.is_whitespace() || matches!(c, '#' | '-' | '"' | '\'')) {
            continue;
        }
        if let Some((k, _)) = line.split_once(':')
            && !seen.insert(k.trim().to_owned())
        {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(b: &[u8]) -> Vec<String> {
        match parse(b) {
            FrontMatter::Valid { entries, .. } => entries.into_iter().map(|(k, _)| k).collect(),
            other => panic!("not valid: {other:?}"),
        }
    }

    #[test]
    fn bom_is_flagged_and_tolerated() {
        let mut b = vec![0xEF, 0xBB, 0xBF];
        b.extend_from_slice(b"---\nname: a\ndescription: d\n---\nbody\n");
        assert!(parse(&b).bom());
        assert_eq!(keys(&b), ["name", "description"]);
    }

    #[test]
    fn crlf_gives_the_same_values() {
        let lf = b"---\nname: a\n---\nx\n".to_vec();
        let crlf = b"---\r\nname: a\r\n---\r\nx\r\n".to_vec();
        assert_eq!(keys(&lf), keys(&crlf));
    }

    #[test]
    fn split_shapes() {
        assert!(matches!(
            split(b"---\nname: a\n...\nbody\n"),
            Split::Parsed {
                close: Close::Dots,
                ..
            }
        ));
        assert!(matches!(
            split(b"---\nname: a\nbody\n"),
            Split::Unterminated { .. }
        ));
        assert_eq!(split(b"\n---\nname: a\n---\n"), Split::None);
        assert_eq!(split(b"--- x\nname: a\n---\n"), Split::None);
        assert_eq!(split(b"---"), Split::None);
        assert_eq!(split(b""), Split::None);
    }

    #[test]
    fn size_cap_is_exact() {
        let doc = |total: usize| {
            let filler = total - "---\n".len() - "\n---".len();
            let mut s = String::from("---\nk: ");
            s.push_str(&"a".repeat(filler - 3));
            s.push_str("\n---\nbody\n");
            s.into_bytes()
        };
        assert!(matches!(split(&doc(MAX_BLOCK)), Split::Parsed { .. }));
        assert!(matches!(split(&doc(MAX_BLOCK + 1)), Split::TooLarge { .. }));
    }

    #[test]
    fn strict_rejections() {
        for y in [
            "name: a\nname: b\n",
            "a: &x hello\nb: *x\n",
            "description: Use this: then that\n",
            "applyTo: [unclosed\n",
            "applyTo: **\n",
        ] {
            let b = format!("---\n{y}---\n");
            assert!(
                matches!(
                    parse(b.as_bytes()),
                    FrontMatter::Invalid {
                        kind: Invalid::Yaml,
                        ..
                    }
                ),
                "{y}"
            );
        }
        assert!(matches!(
            parse(b"---\n- a\n- b\n---\n"),
            FrontMatter::Invalid {
                kind: Invalid::NotMapping,
                ..
            }
        ));
    }

    #[test]
    fn values_are_reduced() {
        let FrontMatter::Valid { entries, .. } =
            parse(b"---\nname: a\nn: 3\nl: [x, y]\nm:\n  k: v\n---\n")
        else {
            panic!()
        };
        assert_eq!(entries[0].1, YamlValue::Text("a".into()));
        assert_eq!(entries[1].1, YamlValue::Text("3".into()));
        assert_eq!(entries[2].1, YamlValue::List(vec!["x".into(), "y".into()]));
        assert_eq!(entries[3].1, YamlValue::Nested);
    }

    #[test]
    fn empty_block_is_valid_and_empty() {
        assert!(keys(b"---\n---\nbody\n").is_empty());
    }

    #[test]
    fn non_utf8_is_invalid_not_a_panic() {
        assert!(matches!(
            parse(b"---\nname: \xff\n---\n"),
            FrontMatter::Invalid { .. }
        ));
    }
}
