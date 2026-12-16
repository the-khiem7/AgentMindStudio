//! Differential envelope check (SPK-6, section 2): compute the changed byte ranges between the
//! original and a candidate, and reject a candidate that changes bytes outside the envelope.
use similar::{Algorithm, DiffOp, capture_diff_slices};
use std::ops::Range;

/// One changed region: the bytes `old` of the original were replaced by the bytes `new` of the
/// candidate. A pure insertion has an empty `old` range, a pure deletion an empty `new` range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hunk {
    pub old: Range<usize>,
    pub new: Range<usize>,
}

fn line_starts(b: &[u8]) -> Vec<usize> {
    let mut v = vec![0];
    for (i, c) in b.iter().enumerate() {
        if *c == b'\n' {
            v.push(i + 1);
        }
    }
    if *v.last().unwrap_or(&0) != b.len() {
        v.push(b.len());
    }
    v
}

fn lines(b: &[u8]) -> Vec<&[u8]> {
    b.split_inclusive(|c| *c == b'\n').collect()
}

/// Changed ranges: line diff (Myers), then a common prefix and suffix trim inside each hunk so
/// the range is byte exact. Adjacent line operations are merged into one hunk.
pub fn changed_ranges(old: &[u8], new: &[u8]) -> Vec<Hunk> {
    if old == new {
        return Vec::new();
    }
    let (ol, nl) = (lines(old), lines(new));
    let (os, ns) = (line_starts(old), line_starts(new));
    let ops = capture_diff_slices(Algorithm::Myers, &ol, &nl);
    let mut raw: Vec<(Range<usize>, Range<usize>)> = Vec::new();
    let mut open: Option<(Range<usize>, Range<usize>)> = None;
    for op in ops {
        let (o, n) = match op {
            DiffOp::Equal { .. } => {
                if let Some(h) = open.take() {
                    raw.push(h);
                }
                continue;
            }
            DiffOp::Delete {
                old_index,
                old_len,
                new_index,
            } => (
                os[old_index]..os[old_index + old_len],
                ns[new_index]..ns[new_index],
            ),
            DiffOp::Insert {
                old_index,
                new_index,
                new_len,
            } => (
                os[old_index]..os[old_index],
                ns[new_index]..ns[new_index + new_len],
            ),
            DiffOp::Replace {
                old_index,
                old_len,
                new_index,
                new_len,
            } => (
                os[old_index]..os[old_index + old_len],
                ns[new_index]..ns[new_index + new_len],
            ),
        };
        open = Some(match open.take() {
            Some((po, pn)) => (po.start..o.end, pn.start..n.end),
            None => (o, n),
        });
    }
    if let Some(h) = open {
        raw.push(h);
    }
    raw.into_iter()
        .map(|(o, n)| {
            let (a, b) = (&old[o.clone()], &new[n.clone()]);
            let pre = a.iter().zip(b).take_while(|(x, y)| x == y).count();
            let (a, b) = (&a[pre..], &b[pre..]);
            let suf = a
                .iter()
                .rev()
                .zip(b.iter().rev())
                .take_while(|(x, y)| x == y)
                .count();
            Hunk {
                old: o.start + pre..o.end - suf,
                new: n.start + pre..n.end - suf,
            }
        })
        .collect()
}

/// Why a candidate was rejected. Maps to `AMS-ADP-012` (validation failed).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EnvelopeError {
    OutsideEnvelope { at: usize },
    TooManyHunks { found: usize, allowed: usize },
}

/// The check core runs on every candidate. The candidate must equal the original with each
/// envelope range replaced by arbitrary bytes: the fixed segments between the ranges (and the
/// prefix and suffix) are matched exactly, leftmost first. Unlike a positional line diff this does
/// not depend on how a diff algorithm aligns an insertion. Returns the byte-exact hunks, one per
/// envelope range whose content changed, and rejects more than `max_hunks`.
pub fn check_envelope(
    old: &[u8],
    new: &[u8],
    env: &[Range<usize>],
    max_hunks: usize,
) -> Result<Vec<Hunk>, EnvelopeError> {
    let mut ranges: Vec<Range<usize>> = env
        .iter()
        .filter(|r| r.start <= r.end && r.end <= old.len())
        .cloned()
        .collect();
    ranges.sort_by_key(|r| r.start);
    let mut merged: Vec<Range<usize>> = Vec::new();
    for r in ranges {
        match merged.last_mut() {
            Some(l) if r.start <= l.end => l.end = l.end.max(r.end),
            _ => merged.push(r),
        }
    }
    let first_diff = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let outside = || EnvelopeError::OutsideEnvelope { at: first_diff };
    // fixed segments: before the first range, between ranges, after the last range
    let mut fixed: Vec<&[u8]> = Vec::new();
    let mut at = 0;
    for r in &merged {
        fixed.push(&old[at..r.start]);
        at = r.end;
    }
    fixed.push(&old[at..]);
    let (prefix, suffix) = (fixed[0], fixed[fixed.len() - 1]);
    if merged.is_empty() {
        return if old == new {
            Ok(Vec::new())
        } else {
            Err(outside())
        };
    }
    if !new.starts_with(prefix) || !new.ends_with(suffix) || new.len() < prefix.len() + suffix.len()
    {
        return Err(outside());
    }
    let limit = new.len() - suffix.len();
    let mut pos = prefix.len();
    let mut hunks = Vec::new();
    for (i, r) in merged.iter().enumerate() {
        let next_fixed = fixed[i + 1];
        // the replacement of range `i` ends where the next fixed segment starts (leftmost match)
        let end = if i + 1 == merged.len() {
            limit
        } else {
            match new[pos..limit]
                .windows(next_fixed.len().max(1))
                .position(|w| next_fixed.is_empty() || w == next_fixed)
            {
                Some(p) => pos + p,
                None => return Err(outside()),
            }
        };
        let (a, b) = (&old[r.clone()], &new[pos..end]);
        if a != b {
            let pre = a.iter().zip(b).take_while(|(x, y)| x == y).count();
            let (a2, b2) = (&a[pre..], &b[pre..]);
            let suf = a2
                .iter()
                .rev()
                .zip(b2.iter().rev())
                .take_while(|(x, y)| x == y)
                .count();
            hunks.push(Hunk {
                old: r.start + pre..r.end - suf,
                new: pos + pre..end - suf,
            });
        }
        pos = end
            + if i + 1 == merged.len() {
                0
            } else {
                next_fixed.len()
            };
    }
    if hunks.len() > max_hunks {
        return Err(EnvelopeError::TooManyHunks {
            found: hunks.len(),
            allowed: max_hunks,
        });
    }
    Ok(hunks)
}
