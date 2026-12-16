//! The minimal-diff check on a candidate (AMS-D40): the bytes outside the ranges an edit may touch
//! must survive, in order and unchanged. The adapter names the ranges of the ORIGINAL file (the
//! envelope); core compares the original with the candidate by fixed segments, so a candidate that
//! changes, reorders or drops anything outside the envelope is refused (TST-41).

use std::ops::Range;

/// True when `candidate` equals `original` outside `envelope`.
///
/// The fixed segments are the gaps between the (merged, clamped) envelope ranges. The candidate must
/// start with the first gap, end with the last gap, and contain every gap between them in order; what
/// lies between two gaps is the edit. With an empty envelope the candidate must equal the original.
pub fn within(original: &[u8], candidate: &[u8], envelope: &[Range<usize>]) -> bool {
    let len = original.len();
    let mut ranges: Vec<(usize, usize)> = envelope
        .iter()
        .map(|r| (r.start.min(len), r.end.min(len).max(r.start.min(len))))
        .collect();
    ranges.sort_unstable();
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (s, e) in ranges {
        match merged.last_mut() {
            Some(last) if s <= last.1 => last.1 = last.1.max(e),
            _ => merged.push((s, e)),
        }
    }
    if merged.is_empty() {
        return original == candidate;
    }
    // fixed segments: [0, s0), [e0, s1), ..., [e_n, len)
    let mut segments: Vec<&[u8]> = Vec::with_capacity(merged.len() + 1);
    let mut cursor = 0;
    for (s, e) in &merged {
        segments.push(&original[cursor..*s]);
        cursor = *e;
    }
    segments.push(&original[cursor..]);

    let Some((first, rest)) = segments.split_first() else {
        return false;
    };
    let Some((last, middle)) = rest.split_last() else {
        return false;
    };
    if !candidate.starts_with(first) {
        return false;
    }
    let mut pos = first.len();
    if candidate.len() < pos + last.len() || !candidate.ends_with(last) {
        return false;
    }
    let end = candidate.len() - last.len();
    for seg in middle {
        match find(&candidate[pos..end], seg) {
            Some(at) => pos += at + seg.len(),
            None => return false,
        }
    }
    pos <= end
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    hay.windows(needle.len()).position(|w| w == needle)
}

#[cfg(test)]
#[allow(clippy::single_range_in_vec_init)]
mod tests {
    use super::*;

    #[test]
    fn an_edit_inside_the_envelope_passes() {
        let o = b"aaa[old]bbb";
        let c = b"aaa[new value]bbb";
        assert!(within(o, c, &[4..7]));
    }

    #[test]
    fn a_change_outside_the_envelope_is_refused() {
        let o = b"aaa[old]bbb";
        assert!(!within(o, b"aXa[old]bbb", &[4..7]));
        assert!(!within(o, b"aaa[old]bbX", &[4..7]));
        assert!(!within(o, b"aaa[old]bb", &[4..7]));
    }

    #[test]
    fn an_empty_envelope_means_no_change_at_all() {
        assert!(within(b"abc", b"abc", &[]));
        assert!(!within(b"abc", b"abcd", &[]));
    }

    #[test]
    fn an_append_at_the_end_of_the_file_passes_and_a_change_of_the_first_line_does_not() {
        let o = b"one\ntwo\n";
        assert!(within(o, b"one\ntwo\nthree\n", &[8..8]));
        assert!(!within(o, b"ONE\ntwo\nthree\n", &[8..8]));
    }

    #[test]
    fn two_separate_edits_need_two_ranges() {
        let o = b"A[x]B[y]C";
        assert!(within(o, b"A[1]B[2]C", &[2..3, 6..7]));
        // the candidate changes the text between the ranges
        assert!(!within(o, b"A[1]Z[2]C", &[2..3, 6..7]));
    }

    #[test]
    fn a_deletion_of_the_whole_range_passes() {
        let o = b"head, \"a\": 1, tail";
        assert!(within(o, b"head, tail", &[4..14]));
    }

    #[test]
    fn ranges_past_the_end_are_clamped_and_never_panic() {
        assert!(within(b"abc", b"abcdef", &[3..99]));
        assert!(!within(b"abc", b"zzz", &[5..9]));
    }
}
