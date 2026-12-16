//! The redaction rule of Raw Config. The text a user edits starts from the redacted view of the
//! file, so a credential value shows as `[redacted]`. Saving that text as it is would write the
//! marker into the client's file and lose the value. The rule has two directions:
//!
//! * a line that still shows the marker and is otherwise unchanged gets its original value back
//!   (the line is matched against the original lines, in order, by the text around each marker);
//! * a line that shows the marker and matches no original line (the user edited around the marker,
//!   or typed the marker) is refused, so the marker never reaches a file.
//!
//! A value that the redacted view replaced across several lines cannot be matched line by line and
//! is therefore refused too: the user types the real value or leaves that part of the file alone.

use crate::error::EngineError;
use crate::redact::MARKER;

struct Line<'a> {
    text: &'a str,
    eol: &'a str,
}

fn lines(s: &str) -> Vec<Line<'_>> {
    let mut out = Vec::new();
    let mut rest = s;
    while !rest.is_empty() {
        let (raw, tail) = match rest.find('\n') {
            Some(i) => (&rest[..=i], &rest[i + 1..]),
            None => (rest, ""),
        };
        let body = raw.strip_suffix('\n').unwrap_or(raw);
        let text = body.strip_suffix('\r').unwrap_or(body);
        let eol = &raw[text.len()..];
        out.push(Line { text, eol });
        rest = tail;
    }
    out
}

/// The text of `original` that stands where each marker of `edited_line` stands, or `None` when
/// the original line does not have the same text around the markers.
fn fill(original: &str, edited_line: &str) -> Option<String> {
    let parts: Vec<&str> = edited_line.split(MARKER).collect();
    let (first, last) = (parts.first()?, parts.last()?);
    let rest = original.strip_prefix(first)?;
    let mut out = String::with_capacity(original.len());
    out.push_str(first);
    let mut pos = 0usize;
    for (i, part) in parts.iter().enumerate().skip(1) {
        // every marker stands for a non-empty value
        let from = rest[pos..]
            .chars()
            .next()
            .map_or(rest.len(), |c| pos + c.len_utf8());
        let at = if i == parts.len() - 1 {
            let end = rest.len().checked_sub(last.len())?;
            (end >= from && rest[end..] == **last).then_some(end)?
        } else {
            from + rest.get(from..)?.find(part)?
        };
        out.push_str(&rest[pos..at]);
        out.push_str(part);
        pos = at + part.len();
    }
    (pos == rest.len()).then_some(out)
}

/// Returns `edited` with the original value put back wherever a line still shows the marker, or
/// `RedactionMarker` when a marker cannot be put back. Text without a marker is returned as it is.
pub fn restore_redacted(original: &[u8], edited: &[u8]) -> Result<Vec<u8>, EngineError> {
    let Ok(edited_text) = std::str::from_utf8(edited) else {
        return Ok(edited.to_vec());
    };
    if !edited_text.contains(MARKER) {
        return Ok(edited.to_vec());
    }
    let Ok(original_text) = std::str::from_utf8(original) else {
        return Err(EngineError::RedactionMarker);
    };
    let originals = lines(original_text);
    let mut cursor = 0usize;
    let mut out = String::with_capacity(edited_text.len());
    for line in lines(edited_text) {
        if line.text.contains(MARKER) {
            let found = originals
                .iter()
                .enumerate()
                .skip(cursor)
                .find_map(|(j, o)| fill(o.text, line.text).map(|t| (j, t)));
            let (j, text) = found.ok_or(EngineError::RedactionMarker)?;
            cursor = j + 1;
            out.push_str(&text);
        } else {
            out.push_str(line.text);
        }
        out.push_str(line.eol);
    }
    Ok(out.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORIGINAL: &str = "[mcp_servers.a]\r\ncommand = \"x\"\r\nbearer_token = \"s3cr3t-value\"\r\nurl = \"https://u:pw@host/p\"\r\n";

    #[test]
    fn text_without_a_marker_is_returned_as_typed() {
        let t = b"anything = 1\n";
        assert_eq!(restore_redacted(ORIGINAL.as_bytes(), t).unwrap(), t);
    }

    #[test]
    fn untouched_redacted_values_get_their_original_back() {
        let edited = "[mcp_servers.a]\r\ncommand = \"y\"\r\nbearer_token = \"[redacted]\"\r\nurl = \"https://u:[redacted]@host/p\"\r\n";
        let out = restore_redacted(ORIGINAL.as_bytes(), edited.as_bytes()).unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "[mcp_servers.a]\r\ncommand = \"y\"\r\nbearer_token = \"s3cr3t-value\"\r\nurl = \"https://u:pw@host/p\"\r\n"
        );
    }

    #[test]
    fn a_marker_on_a_line_that_was_changed_is_refused() {
        // the text around the marker differs from the original line
        let edited = "[mcp_servers.a]\r\ncommand = \"x\"\r\nrenamed_token = \"[redacted]\"\r\n";
        assert!(matches!(
            restore_redacted(ORIGINAL.as_bytes(), edited.as_bytes()),
            Err(EngineError::RedactionMarker)
        ));
    }

    #[test]
    fn a_marker_typed_into_a_new_line_is_refused() {
        let edited = "[mcp_servers.a]\r\nextra = \"[redacted]\"\r\n";
        assert!(matches!(
            restore_redacted(ORIGINAL.as_bytes(), edited.as_bytes()),
            Err(EngineError::RedactionMarker)
        ));
    }

    #[test]
    fn a_marker_with_nothing_to_restore_is_refused() {
        assert!(matches!(
            restore_redacted(b"b = 1\n", b"a = [redacted]\n"),
            Err(EngineError::RedactionMarker)
        ));
    }

    #[test]
    fn the_original_order_is_kept() {
        // the second marker line cannot be matched to a line before the first one's match
        let original = "a = \"1\"\nb = \"2\"\n";
        let edited = "b = \"[redacted]\"\na = \"[redacted]\"\n";
        assert!(restore_redacted(original.as_bytes(), edited.as_bytes()).is_err());
        let ok = "a = \"[redacted]\"\nb = \"[redacted]\"\n";
        assert_eq!(
            restore_redacted(original.as_bytes(), ok.as_bytes()).unwrap(),
            original.as_bytes()
        );
    }

    #[test]
    fn the_last_line_without_a_line_end_is_kept() {
        let out = restore_redacted(b"k = \"v\"", b"k = \"[redacted]\"").unwrap();
        assert_eq!(out, b"k = \"v\"");
    }
}
