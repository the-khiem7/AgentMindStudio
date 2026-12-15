//! Automated secret scan over fixture files (GT-04, TST-S7).
//!
//! The scan reports the file, the line and the rule id of every hit and never prints the
//! matched text, so a failing run cannot leak the value it found.

use std::fs;
use std::path::{Path, PathBuf};

use regex::Regex;

/// One scan hit. Carries no matched text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub file: PathBuf,
    pub line: usize,
    pub rule: &'static str,
}

/// A value is a placeholder when it only names a credential (environment-variable style or
/// input style) or uses the reserved invalid domain.
pub fn is_placeholder(value: &str) -> bool {
    let v = value.trim_matches(|c: char| c == '"' || c == '\'' || c == '`');
    let lower = v.to_ascii_lowercase();
    v.is_empty()
        || lower.contains("ams_fake")
        || lower.contains("ams-fake")
        || lower.contains("example.invalid")
        || v.starts_with('$')
        || v.starts_with("{env:")
        || v.starts_with("{{")
        || v.starts_with('<')
        || v.starts_with('%')
        || v.starts_with("[REDACTED")
        || v.starts_with("***")
}

/// A key-value pair is a hit when the value is long enough and is neither a scheme word nor a
/// placeholder. A key that is itself a placeholder name (`${AMS_FAKE_TOKEN:-x}`) and the manifest
/// field `secret_policy` (free text that describes the policy) are not credential carriers.
fn kv_is_secret(key: &str, value: &str) -> bool {
    value.len() >= 6
        && !is_scheme_word(value)
        && !is_placeholder(value)
        && !is_placeholder(key)
        && !key.to_ascii_lowercase().ends_with("_policy")
}

/// Header scheme words: the credential after them is judged by the bearer rule.
fn is_scheme_word(v: &str) -> bool {
    matches!(
        v.to_ascii_lowercase().as_str(),
        "bearer" | "basic" | "token"
    )
}

/// User names that are synthetic and allowed inside a path.
fn is_synthetic_user(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    matches!(
        n.as_str(),
        "test"
            | "user"
            | "users"
            | "public"
            | "default"
            | "all users"
            | "example"
            | "name"
            | "username"
            | "me"
            | "you"
            | "someone"
            | "alice"
            | "bob"
            | "home"
            | "fake"
            | "demo"
    ) || n.starts_with("ams-fake")
        || n.starts_with("ams_fake")
        || n.starts_with("fake")
        || n.starts_with('<')
        || n.starts_with('{')
        || n.starts_with('%')
        || n.starts_with('$')
}

struct Rules {
    private_key: Regex,
    vendor_token: Regex,
    bearer: Regex,
    url_credentials: Regex,
    ado_secret: Regex,
    credential_kv: Regex,
    long_run: Regex,
    win_user_path: Regex,
    unix_user_path: Regex,
}

impl Rules {
    fn new() -> Result<Self, regex::Error> {
        Ok(Rules {
            private_key: Regex::new(r"-----BEGIN (?:[A-Z0-9]+ )*PRIVATE KEY-----")?,
            vendor_token: Regex::new(concat!(
                r"\b(?:sk-[A-Za-z0-9_-]{20,}|gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{30,}",
                r"|xox[abprs]-[A-Za-z0-9-]{10,}|(?:AKIA|ASIA)[0-9A-Z]{16}|AIza[0-9A-Za-z_-]{30,}",
                r"|glpat-[A-Za-z0-9_-]{20,}|npm_[A-Za-z0-9]{30,}",
                r"|eyJ[A-Za-z0-9_-]{10,}\.eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{5,})"
            ))?,
            bearer: Regex::new(r#"(?i)\bbearer\s+([^\s"',;]+)"#)?,
            url_credentials: Regex::new(
                r#"(?i)\b[a-z][a-z0-9+.-]*://[^\s/:@"']+:([^\s/@"']+)@[^\s"']+"#,
            )?,
            ado_secret: Regex::new(
                r#"(?i)\b(?:password|pwd|accountkey|sharedaccesskey)\s*=\s*([^;\s"']+)"#,
            )?,
            credential_kv: Regex::new(concat!(
                r#"(?i)["']?([a-z0-9_.-]*(?:api[_-]?key|apikey|token|secret|passw(?:or)?d|passwd|credential"#,
                r#"|authorization|private[_-]?key|access[_-]?key)[a-z0-9_.-]*)["']?\s*[:=]\s*["']?([^"'\s,}\]]+)"#
            ))?,
            long_run: Regex::new(r"[A-Za-z0-9_-]{32,}")?,
            win_user_path: Regex::new(r#"(?i)\b[a-z]:[\\/]+users[\\/]+([^\\/\s"'<>*]+)"#)?,
            unix_user_path: Regex::new(r#"(?i)(?:^|[\s"'=(])/(?:home|users)/([^/\s"'<>*]+)"#)?,
        })
    }
}

fn long_run_hit(m: &str) -> bool {
    let has_digit = m.bytes().any(|b| b.is_ascii_digit());
    let has_alpha = m.bytes().any(|b| b.is_ascii_alphabetic());
    has_digit && has_alpha && !is_placeholder(m)
}

/// Scans the text of one file. `file` is only copied into the hits.
pub fn scan_text(file: &Path, text: &str) -> Vec<Hit> {
    let Ok(rules) = Rules::new() else {
        return vec![Hit {
            file: file.to_path_buf(),
            line: 0,
            rule: "scanner-internal-error",
        }];
    };
    let mut hits = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let mut add = |rule: &'static str| {
            hits.push(Hit {
                file: file.to_path_buf(),
                line: i + 1,
                rule,
            })
        };
        if rules.private_key.is_match(line) {
            add("private-key");
        }
        if rules.vendor_token.is_match(line) {
            add("vendor-token");
        }
        if rules
            .bearer
            .captures_iter(line)
            .any(|c| c.get(1).is_some_and(|m| !is_placeholder(m.as_str())))
        {
            add("bearer-header");
        }
        if rules
            .url_credentials
            .captures_iter(line)
            .any(|c| c.get(1).is_some_and(|m| !is_placeholder(m.as_str())))
        {
            add("connection-string-url");
        }
        if rules
            .ado_secret
            .captures_iter(line)
            .any(|c| c.get(1).is_some_and(|m| !is_placeholder(m.as_str())))
        {
            add("connection-string-pair");
        }
        if rules.credential_kv.captures_iter(line).any(|c| {
            kv_is_secret(
                c.get(1).map_or("", |m| m.as_str()),
                c.get(2).map_or("", |m| m.as_str()),
            )
        }) {
            add("credential-key-value");
        }
        if rules
            .long_run
            .find_iter(line)
            .any(|m| long_run_hit(m.as_str()))
        {
            add("long-token-run");
        }
        if rules
            .win_user_path
            .captures_iter(line)
            .any(|c| c.get(1).is_some_and(|m| !is_synthetic_user(m.as_str())))
        {
            add("real-user-path");
        }
        if rules
            .unix_user_path
            .captures_iter(line)
            .any(|c| c.get(1).is_some_and(|m| !is_synthetic_user(m.as_str())))
        {
            add("real-user-path");
        }
    }
    hits
}

/// All files below `root`, sorted, as paths relative to `root`.
pub fn list_files(root: &Path) -> std::io::Result<Vec<PathBuf>> {
    fn walk(dir: &Path, rel: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
        let mut entries: Vec<_> = fs::read_dir(dir)?.collect::<Result<_, _>>()?;
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let r = rel.join(e.file_name());
            let ft = e.file_type()?;
            if ft.is_dir() {
                walk(&e.path(), &r, out)?;
            } else if ft.is_file() {
                out.push(r);
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(root, Path::new(""), &mut out)?;
    Ok(out)
}

/// Scans every file below `root`. Returns the hits and the number of files scanned.
pub fn scan_tree(root: &Path) -> std::io::Result<(Vec<Hit>, usize)> {
    let files = list_files(root)?;
    let mut hits = Vec::new();
    for rel in &files {
        let bytes = fs::read(root.join(rel))?;
        let text = String::from_utf8_lossy(&bytes);
        hits.extend(scan_text(rel, &text));
    }
    Ok((hits, files.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules_of(text: &str) -> Vec<&'static str> {
        scan_text(Path::new("x.json"), text)
            .into_iter()
            .map(|h| h.rule)
            .collect()
    }

    #[test]
    fn placeholders_pass() {
        let ok = [
            r#"{"url": "https://example.invalid/mcp", "headers": {"Authorization": "Bearer ${env:AMS_FAKE_TOKEN}"}}"#,
            r#"bearer_token_env_var = "AMS_FAKE_TOKEN""#,
            r#"{"id": "ams-fake-key", "password": true}"#,
            r#""secret_policy": "Endpoints use example.invalid. No real value appears.""#,
            r#""X-Fake-Header": "${AMS_FAKE_TOKEN_A:-fake-default}""#,
            r#"env = { API_TOKEN = "${AMS_FAKE_API_TOKEN}" }"#,
            r#"path = "%USERPROFILE%\.codex\config.toml""#,
            r#"path = "C:\\Users\\test\\.kiro\\settings""#,
            r#""command": "npx", "args": ["-y", "ams-fake-package"]"#,
        ];
        for line in ok {
            assert!(
                rules_of(line).is_empty(),
                "unexpected hit on a placeholder line: {line}"
            );
        }
    }

    #[test]
    fn planted_values_are_caught() {
        // Samples are assembled at run time so that this file holds no literal secret shape.
        let cases = [
            (
                ["-----BEGIN RSA ", "PRIVATE KEY-----"].concat(),
                "private-key",
            ),
            (
                ["token = \"gh", "p_0123456789abcdefghijklmnopqrstuvwxyz\""].concat(),
                "vendor-token",
            ),
            (
                ["Authorization: Bear", "er 9f8e7d6c5b4a39281706"].concat(),
                "bearer-header",
            ),
            (
                ["url = \"postgres://admin:", "hunter22@db.internal/app\""].concat(),
                "connection-string-url",
            ),
            (
                ["Server=db;Pass", "word=hunter22;Database=app"].concat(),
                "connection-string-pair",
            ),
            (
                ["\"api_", "key\": \"abcd1234efgh\""].concat(),
                "credential-key-value",
            ),
            (
                ["x = \"A1b2C3d4E5f6G7h8", "I9j0K1l2M3n4O5p6Q7\""].concat(),
                "long-token-run",
            ),
            (
                ["home = \"C:\\\\Us", "ers\\\\jdoe\\\\.codex\""].concat(),
                "real-user-path",
            ),
            (
                ["home = \"/ho", "me/jdoe/.codex\""].concat(),
                "real-user-path",
            ),
        ];
        for (line, rule) in &cases {
            assert!(
                rules_of(line).contains(rule),
                "rule {rule} did not fire on its sample"
            );
        }
    }

    #[test]
    fn hits_carry_no_text() {
        let hits = scan_text(
            Path::new("a/b.toml"),
            "ok = 1\nsecret = \"hunter2hunter2\"\n",
        );
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].line, 2);
        assert!(!format!("{:?}", hits[0]).contains("hunter2"));
    }
}
