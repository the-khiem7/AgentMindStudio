//! Front-matter splitter, algorithm FM-1 of the SPK-6 parser document (section 4).
use std::ops::Range;

/// Cap on the block from the opening line to the end of the closing line (proposal: 64 KiB).
pub const MAX_BLOCK: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Close {
    Dashes,
    Dots,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrontMatter {
    /// No block at byte 0 of the text (after an optional BOM).
    None,
    Parsed {
        bom: bool,
        /// Content between the delimiter lines, in coordinates of the ORIGINAL bytes (BOM included).
        yaml_range: Range<usize>,
        /// First byte after the closing line and its EOL.
        body_start: usize,
        eol_dominant: Eol,
        close: Close,
    },
    /// Opening line without a closing line.
    Unterminated { bom: bool },
    /// Block longer than `MAX_BLOCK`.
    TooLarge { bom: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Eol {
    Lf,
    Crlf,
}

fn line_end(b: &[u8], from: usize) -> (usize, usize) {
    // returns (end of content, start of next line); content excludes `\r\n` or `\n`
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

pub fn split(bytes: &[u8]) -> FrontMatter {
    let bom = bytes.starts_with(&[0xEF, 0xBB, 0xBF]);
    let base = if bom { 3 } else { 0 };
    let b = bytes;
    if base >= b.len() {
        return FrontMatter::None;
    }
    // Opening line: `---`, optional spaces or tabs, an EOL. A file that is only `---` has no EOL.
    let (open_end, after_open) = line_end(b, base);
    if !is_delim(&b[base..open_end], b"---") || (after_open == open_end && open_end == b.len()) {
        return FrontMatter::None;
    }
    let mut crlf = 0usize;
    let mut lf = 0usize;
    if open_end < after_open {
        if after_open - open_end == 2 {
            crlf += 1
        } else {
            lf += 1
        }
    }
    let mut pos = after_open;
    while pos < b.len() {
        let (end, next) = line_end(b, pos);
        let line = &b[pos..end];
        let closes = is_delim(line, b"---") || is_delim(line, b"...");
        if closes {
            let block_len = end - base;
            if block_len > MAX_BLOCK {
                return FrontMatter::TooLarge { bom };
            }
            let close = if line.starts_with(b"...") {
                Close::Dots
            } else {
                Close::Dashes
            };
            let eol_dominant = if crlf > lf { Eol::Crlf } else { Eol::Lf };
            return FrontMatter::Parsed {
                bom,
                yaml_range: after_open..pos,
                body_start: next,
                eol_dominant,
                close,
            };
        }
        if end - base > MAX_BLOCK {
            return FrontMatter::TooLarge { bom };
        }
        if next - end == 2 {
            crlf += 1
        } else if next > end {
            lf += 1
        }
        pos = next;
    }
    FrontMatter::Unterminated { bom }
}
