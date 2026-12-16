//! Path redaction for every string that leaves the runner gateway.
//!
//! Known roots are replaced by tokens first (longest root first, every spelling a Windows
//! path can take: backslash, forward slash, JSON-escaped double backslash, `\\?\` prefix,
//! 8.3 short form). A generic pass then replaces any drive-letter or UNC path that is left.

use std::path::Path;

use windows::Win32::Storage::FileSystem::GetShortPathNameW;
use windows::core::PCWSTR;

#[derive(Debug, Clone, Default)]
pub struct Redactor {
    /// (spelling, token), sorted longest spelling first.
    rules: Vec<(String, String)>,
}

fn short_form(p: &Path) -> Option<String> {
    use std::os::windows::ffi::OsStrExt;
    let wide: Vec<u16> = p.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut buf = vec![0u16; 1024];
    let n = unsafe { GetShortPathNameW(PCWSTR(wide.as_ptr()), Some(&mut buf)) } as usize;
    if n == 0 || n > buf.len() {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..n]))
}

fn spellings(p: &Path) -> Vec<String> {
    let mut bases = vec![p.display().to_string()];
    if let Ok(c) = std::fs::canonicalize(p) {
        bases.push(c.display().to_string().trim_start_matches(r"\\?\").to_string());
    }
    if let Some(s) = short_form(p) {
        bases.push(s);
    }
    let mut out = Vec::new();
    for b in bases {
        let b = b.trim_start_matches(r"\\?\").trim_end_matches('\\').to_string();
        if b.is_empty() {
            continue;
        }
        out.push(b.replace('\\', "\\\\")); // JSON-escaped
        out.push(b.replace('\\', "/"));
        out.push(b);
    }
    out.sort();
    out.dedup();
    out
}

impl Redactor {
    pub fn new() -> Self {
        Self::default()
    }
    /// Register a root and the token that replaces it.
    pub fn add(&mut self, root: &Path, token: &str) {
        for s in spellings(root) {
            self.rules.push((s, token.to_string()));
        }
        self.rules.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
        self.rules.dedup();
    }
    /// Redaction rules for the current process's real user locations.
    pub fn add_real_user_roots(&mut self) {
        for (var, tok) in [("TEMP", "%TEMP%"), ("LOCALAPPDATA", "%LOCALAPPDATA%"), ("APPDATA", "%APPDATA%"), ("USERPROFILE", "$HOME")] {
            if let Some(v) = std::env::var_os(var) {
                self.add(Path::new(&v), tok);
            }
        }
    }
    /// Register a secret value (a password or token AMS handed to the runner); every occurrence becomes <secret>.
    pub fn add_secret(&mut self, value: &str) {
        if value.len() >= 3 {
            self.rules.push((value.to_string(), "<secret>".to_string()));
            self.rules.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
        }
    }
    pub fn apply(&self, text: &str) -> (String, usize) {
        let mut s = text.to_string();
        let mut n = 0;
        for (from, to) in &self.rules {
            let (r, c) = replace_ci(&s, from, to);
            s = r;
            n += c;
        }
        let (s, u) = url_userinfo(&s);
        n += u;
        let (s, c) = generic_paths(&s);
        (s, n + c)
    }
    pub fn text(&self, text: &str) -> String {
        self.apply(text).0
    }
}

/// ASCII case-insensitive replace (Windows paths are case-insensitive; ASCII lowercasing keeps byte offsets).
fn replace_ci(hay: &str, needle: &str, to: &str) -> (String, usize) {
    if needle.is_empty() {
        return (hay.to_string(), 0);
    }
    let h = hay.to_ascii_lowercase();
    let nd = needle.to_ascii_lowercase();
    let mut out = String::with_capacity(hay.len());
    let mut i = 0;
    let mut count = 0;
    while let Some(pos) = h[i..].find(&nd) {
        out.push_str(&hay[i..i + pos]);
        out.push_str(to);
        i += pos + nd.len();
        count += 1;
    }
    out.push_str(&hay[i..]);
    (out, count)
}

fn is_path_end(c: char) -> bool {
    c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '|' | ',' | ';' | ')' | ']')
}

/// Replace remaining `X:\...`, `X:/...`, `\\server\share...` and `\Users\<name>` forms.
fn generic_paths(s: &str) -> (String, usize) {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    let mut n = 0;
    while i < chars.len() {
        let c = chars[i];
        let drive = c.is_ascii_alphabetic()
            && i + 2 < chars.len()
            && chars[i + 1] == ':'
            && matches!(chars[i + 2], '\\' | '/')
            && (i == 0 || !chars[i - 1].is_ascii_alphanumeric());
        let unc = c == '\\' && i + 2 < chars.len() && chars[i + 1] == '\\' && chars[i + 2].is_ascii_alphanumeric() && (i == 0 || is_path_end(chars[i - 1]) || chars[i - 1] == '"');
        if drive || unc {
            let mut j = i;
            while j < chars.len() && !is_path_end(chars[j]) {
                j += 1;
            }
            // keep a trailing sentence period out of the path
            while j > i && matches!(chars[j - 1], '.' | ':') {
                j -= 1;
            }
            out.push_str("<path>");
            n += 1;
            i = j;
            continue;
        }
        out.push(c);
        i += 1;
    }
    let (out, c2) = users_segment(&out);
    (out, n + c2)
}

fn users_segment(s: &str) -> (String, usize) {
    let mut out = String::new();
    let mut rest = s;
    let mut n = 0;
    loop {
        let lower = rest.to_ascii_lowercase();
        let hit = ["\\users\\", "/users/"].iter().filter_map(|p| lower.find(p).map(|i| (i, p.len()))).min();
        match hit {
            Some((i, l)) => {
                out.push_str(&rest[..i + l]);
                let after = &rest[i + l..];
                let end = after.find(|c: char| matches!(c, '\\' | '/') || is_path_end(c)).unwrap_or(after.len());
                if end > 0 && &after[..end] != "<user>" {
                    out.push_str("<user>");
                    n += 1;
                } else {
                    out.push_str(&after[..end]);
                }
                rest = &after[end..];
            }
            None => {
                out.push_str(rest);
                break;
            }
        }
    }
    (out, n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_roots_and_spellings() {
        let mut r = Redactor::new();
        r.add(Path::new(r"C:\Users\sentinel_user\AppData\Local\Temp"), "%TEMP%");
        r.add(Path::new(r"C:\Users\sentinel_user"), "$HOME");
        let t = r#"fail C:\Users\Sentinel_User\AppData\Local\Temp\x\y; json "C:\\Users\\sentinel_user\\.agents"; fwd C:/Users/sentinel_user/z"#;
        let o = r.text(t);
        assert!(!o.to_lowercase().contains("sentinel_user"), "{o}");
        assert!(o.contains("%TEMP%\\x\\y") && o.contains("$HOME\\\\.agents") && o.contains("$HOME/z"), "{o}");
    }

    #[test]
    fn generic_fallback() {
        let r = Redactor::new();
        let o = r.text(r"cannot read D:\Work\secret dir\file.txt: denied; also \\srv\share\x and C:\Users\bob\a");
        assert!(!o.contains("Work") && !o.contains("srv") && !o.contains("bob"), "{o}");
        assert!(o.contains("<path>"));
    }

    #[test]
    fn leaves_plain_text() {
        let r = Redactor::new();
        assert_eq!(r.text("Installed ~\\.agents\\skills\\demo (a:b) 1.11.0"), "Installed ~\\.agents\\skills\\demo (a:b) 1.11.0");
    }
}

/// Replace the user info of any `scheme://user:password@host` URL with `<credentials>` (the runner echoes the
/// source it was given, and git prints it in clone errors).
pub fn url_userinfo(s: &str) -> (String, usize) {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    let mut n = 0;
    while let Some(p) = rest.find("://") {
        let (head, tail) = rest.split_at(p + 3);
        out.push_str(head);
        let end = tail.find(|c: char| c.is_whitespace() || matches!(c, '/' | '"' | '\'' | '<' | '>' | '\\')).unwrap_or(tail.len());
        match tail[..end].rfind('@') {
            Some(at) if at > 0 => {
                out.push_str("<credentials>");
                n += 1;
                rest = &tail[at..];
            }
            _ => rest = tail,
        }
    }
    out.push_str(rest);
    (out, n)
}

#[cfg(test)]
mod secret_tests {
    use super::*;

    #[test]
    fn userinfo_and_secret_values_are_removed() {
        let (s, n) = url_userinfo("fatal: Authentication failed for 'http://ams-test:s3cret@127.0.0.1:8080/private.git/' and https://x.invalid/a@b");
        assert_eq!(n, 1);
        assert!(!s.contains("s3cret") && !s.contains("ams-test"), "{s}");
        assert!(s.contains("http://<credentials>@127.0.0.1:8080/private.git/"));
        assert!(s.contains("https://x.invalid/a@b"), "an @ after the first path segment is not user info: {s}");
        let mut r = Redactor::new();
        r.add_secret("tok-123456");
        assert_eq!(r.text("Authorization: tok-123456 failed"), "Authorization: <secret> failed");
    }
}