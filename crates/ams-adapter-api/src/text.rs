//! Text-level helpers of the SPK-6 write algorithm: `detect` and `restore`: put the BOM, the dominant EOL and the
//! final-newline state of the original back onto the text an editing engine rendered.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Meta {
    pub bom: bool,
    pub crlf: usize,
    pub lf: usize,
    pub final_newline: bool,
}

impl Meta {
    pub fn eol_mixed(&self) -> bool {
        self.crlf > 0 && self.lf > 0
    }
    pub fn crlf_dominant(&self) -> bool {
        self.crlf > self.lf
    }
}

pub fn detect(bytes: &[u8]) -> Meta {
    let bom = bytes.starts_with(&[0xEF, 0xBB, 0xBF]);
    let body = if bom { &bytes[3..] } else { bytes };
    let (mut crlf, mut lf) = (0, 0);
    for (i, c) in body.iter().enumerate() {
        if *c == b'\n' {
            if i > 0 && body[i - 1] == b'\r' {
                crlf += 1
            } else {
                lf += 1
            }
        }
    }
    Meta {
        bom,
        crlf,
        lf,
        final_newline: body.last() == Some(&b'\n'),
    }
}

/// `cand` is the engine output for the BOM-free body. Returns the bytes to write: dominant EOL
/// applied to the whole text (a mixed-EOL file is not repaired: the envelope check blocks it),
/// final-newline state as in the original, BOM first.
pub fn restore(orig: &[u8], cand: &str) -> Vec<u8> {
    let m = detect(orig);
    let mut s = if m.crlf_dominant() {
        cand.replace("\r\n", "\n").replace('\n', "\r\n")
    } else {
        cand.to_owned()
    };
    let ends = s.ends_with('\n');
    if m.final_newline && !ends {
        s.push_str(if m.crlf_dominant() { "\r\n" } else { "\n" });
    } else if !m.final_newline && ends {
        while s.ends_with('\n') || s.ends_with('\r') {
            s.pop();
        }
    }
    let mut out = if m.bom {
        vec![0xEF, 0xBB, 0xBF]
    } else {
        Vec::new()
    };
    out.extend_from_slice(s.as_bytes());
    out
}
