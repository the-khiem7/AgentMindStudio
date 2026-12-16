//! The raw differ (AMS-D45) and the semantic differ over the field changes of a plan.
//!
//! Both sides of the raw diff are redacted line by line BEFORE any row text exists, so a secret
//! value cannot reach a diff row. A changed line whose difference is only in redacted text becomes
//! one row marked `Redacted` ("value differs, redacted"), never a pair that shows nothing.

use ams_adapter_api::model::{FieldChange, FieldValue};
use ams_view::DiffKind;
use similar::{ChangeTag, TextDiff};

use crate::redact::{RedactedText, Redactor};

/// Rows kept for the review; more is `truncated` (the UI virtualises, the cap bounds memory).
pub const MAX_ROWS: usize = 5_000;
/// Context lines around a change.
const CONTEXT: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawLine {
    pub kind: DiffKind,
    pub old_line: Option<u32>,
    pub new_line: Option<u32>,
    pub text: RedactedText,
    /// The row is a kept comment whose entry was removed (AMS-D28).
    pub comment_kept: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RawDiff {
    pub lines: Vec<RawLine>,
    pub truncated: bool,
}

impl RawDiff {
    pub fn changed(&self) -> bool {
        self.lines
            .iter()
            .any(|l| !matches!(l.kind, DiffKind::Context | DiffKind::Gap))
    }
}

fn is_comment(text: &str) -> bool {
    let t = text.trim_start();
    t.starts_with('#') || t.starts_with("//") || t.starts_with("/*") || t.starts_with('*')
}

fn num(i: usize) -> Option<u32> {
    u32::try_from(i + 1).ok()
}

/// Diffs `before` against `after` as text lines. `kept_comments` marks the comment rows that sit in
/// a hunk with a removal as "comment kept, its entry was removed".
pub fn raw_diff(redactor: &Redactor, before: &[u8], after: &[u8], kept_comments: bool) -> RawDiff {
    let a = String::from_utf8_lossy(before);
    let b = String::from_utf8_lossy(after);
    let red_a = redactor.redact_source_lines(&a);
    let red_b = redactor.redact_source_lines(&b);
    let diff = TextDiff::from_lines(a.as_ref(), b.as_ref());
    let text_of = |side: &[RedactedText], i: Option<usize>| -> Option<RedactedText> {
        i.and_then(|i| side.get(i)).cloned()
    };

    let mut rows: Vec<RawLine> = Vec::new();
    let mut truncated = false;
    for (gi, group) in diff.grouped_ops(CONTEXT).iter().enumerate() {
        if gi > 0 {
            rows.push(RawLine {
                kind: DiffKind::Gap,
                old_line: None,
                new_line: None,
                text: RedactedText::code("..."),
                comment_kept: false,
            });
        }
        let start = rows.len();
        for op in group {
            for ch in diff.iter_changes(op) {
                let (kind, text) = match ch.tag() {
                    ChangeTag::Equal => (
                        DiffKind::Context,
                        text_of(&red_b, ch.new_index()).or_else(|| text_of(&red_a, ch.old_index())),
                    ),
                    ChangeTag::Delete => (DiffKind::Removed, text_of(&red_a, ch.old_index())),
                    ChangeTag::Insert => (DiffKind::Added, text_of(&red_b, ch.new_index())),
                };
                let Some(text) = text else { continue };
                rows.push(RawLine {
                    kind,
                    old_line: ch.old_index().and_then(num),
                    new_line: ch.new_index().and_then(num),
                    text,
                    comment_kept: false,
                });
            }
        }
        // one row for a changed line whose redacted text did not change
        let mut merged: Vec<RawLine> = Vec::new();
        let hunk: Vec<RawLine> = rows.drain(start..).collect();
        let mut i = 0;
        while i < hunk.len() {
            let cur = &hunk[i];
            let pair = hunk.get(i + 1).filter(|n| {
                cur.kind == DiffKind::Removed && n.kind == DiffKind::Added && cur.text == n.text
            });
            if let Some(n) = pair {
                merged.push(RawLine {
                    kind: DiffKind::Redacted,
                    old_line: cur.old_line,
                    new_line: n.new_line,
                    text: cur.text.clone(),
                    comment_kept: false,
                });
                i += 2;
            } else {
                merged.push(cur.clone());
                i += 1;
            }
        }
        if kept_comments && merged.iter().any(|r| r.kind == DiffKind::Removed) {
            for r in merged
                .iter_mut()
                .filter(|r| matches!(r.kind, DiffKind::Context) && is_comment(r.text.as_str()))
            {
                r.comment_kept = true;
            }
        }
        rows.extend(merged);
        if rows.len() >= MAX_ROWS {
            rows.truncate(MAX_ROWS);
            truncated = true;
            break;
        }
    }
    RawDiff {
        lines: rows,
        truncated,
    }
}

// ------------------------------------------------------------------------------------ semantic

/// One field change as redacted display text (the semantic summary of the review).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SemanticChange {
    pub entry: RedactedText,
    pub field: RedactedText,
    pub before: RedactedText,
    pub after: RedactedText,
}

fn show(redactor: &Redactor, v: Option<&FieldValue>) -> RedactedText {
    match v {
        None => RedactedText::code("(absent)"),
        Some(FieldValue::Bool(b)) => RedactedText::code(if *b { "true" } else { "false" }),
        Some(FieldValue::Text(t)) => redactor.redact_url(t),
        Some(FieldValue::List(l)) => redactor.redact_text(
            &redactor
                .redact_args(l)
                .iter()
                .map(|a| a.as_str().to_owned())
                .collect::<Vec<_>>()
                .join(" "),
        ),
    }
}

/// The semantic differ: what changes, by entry and field, before and after, redacted.
pub fn semantic(redactor: &Redactor, changes: &[FieldChange]) -> Vec<SemanticChange> {
    changes
        .iter()
        .map(|c| SemanticChange {
            entry: redactor.redact_text(&c.pointer.0),
            field: redactor.redact_text(&c.field),
            before: show(redactor, c.before.as_ref()),
            after: show(redactor, c.after.as_ref()),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_one_line_edit_is_a_removed_and_an_added_row_with_context() {
        let r = Redactor::new();
        let d = raw_diff(&r, b"a\nb\nc\n", b"a\nB\nc\n", false);
        let kinds: Vec<_> = d.lines.iter().map(|l| l.kind).collect();
        assert_eq!(
            kinds,
            vec![
                DiffKind::Context,
                DiffKind::Removed,
                DiffKind::Added,
                DiffKind::Context
            ]
        );
        assert_eq!(d.lines[1].old_line, Some(2));
        assert_eq!(d.lines[2].new_line, Some(2));
        assert!(!d.truncated);
    }

    #[test]
    fn identical_text_has_no_rows() {
        let r = Redactor::new();
        assert!(raw_diff(&r, b"x\n", b"x\n", false).lines.is_empty());
    }

    #[test]
    fn a_changed_secret_is_one_redacted_row_and_never_the_value() {
        let r = Redactor::new();
        let before = b"[s.env]\nAPI_TOKEN = \"old-value-123\"\n";
        let after = b"[s.env]\nAPI_TOKEN = \"new-value-456\"\n";
        let d = raw_diff(&r, before, after, false);
        let all: String = d
            .lines
            .iter()
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            !all.contains("old-value") && !all.contains("new-value"),
            "{all}"
        );
        assert!(
            d.lines.iter().any(|l| l.kind == DiffKind::Redacted),
            "{d:?}"
        );
    }

    #[test]
    fn a_value_in_an_env_table_is_redacted_whatever_its_key() {
        let r = Redactor::new();
        let d = raw_diff(
            &r,
            b"[mcp_servers.x]\ncommand = \"c\"\n[mcp_servers.x.env]\nFOO = \"plainvalue\"\n",
            b"[mcp_servers.x]\ncommand = \"d\"\n[mcp_servers.x.env]\nFOO = \"plainvalue\"\n",
            false,
        );
        let all: String = d
            .lines
            .iter()
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!all.contains("plainvalue"), "{all}");
    }

    #[test]
    fn a_comment_next_to_a_removal_is_flagged_when_the_plan_keeps_it() {
        let r = Redactor::new();
        let d = raw_diff(
            &r,
            b"{\n  \"a\": 1,\n  // note about b\n  \"b\": 2\n}\n",
            b"{\n  \"a\": 1\n  // note about b\n}\n",
            true,
        );
        assert!(d.lines.iter().any(|l| l.comment_kept), "{d:?}");
        let none = raw_diff(&r, b"x\n// c\n", b"y\n// c\n", false);
        assert!(
            none.lines.iter().all(|l| !l.comment_kept),
            "no flag unless the plan keeps a comment"
        );
    }

    #[test]
    fn a_very_long_diff_is_cut_and_says_so() {
        let r = Redactor::new();
        let a: String = (0..20_000).map(|i| format!("l{i}\n")).collect();
        let b: String = (0..20_000).map(|i| format!("m{i}\n")).collect();
        let d = raw_diff(&r, a.as_bytes(), b.as_bytes(), false);
        assert!(d.truncated);
        assert_eq!(d.lines.len(), MAX_ROWS);
    }

    #[test]
    fn semantic_rows_redact_a_url_credential_and_a_secret_argument() {
        let r = Redactor::new();
        let rows = semantic(
            &r,
            &[FieldChange {
                pointer: ams_adapter_api::model::NativePointer("mcp.x".into()),
                field: "url".into(),
                before: None,
                after: Some(FieldValue::Text(
                    "https://u:hunter2@h.example/p?api_key=abc123".into(),
                )),
            }],
        );
        let s = format!("{:?}", rows);
        assert!(!s.contains("hunter2") && !s.contains("abc123"), "{s}");
    }
}
