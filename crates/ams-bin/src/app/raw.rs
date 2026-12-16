//! The redacted raw view of a source (A11Y-4, INV-18). The text of a client file is redacted in
//! two passes: the central redactor over the whole text (private-key blocks, URL credentials,
//! token shapes), then a structural pass over the lines: the value of a sensitive key is replaced,
//! and every value inside an `env`, `headers` or similar map is replaced whatever its key says,
//! because such a value is a credential by position. A value that spans several lines is replaced
//! as a whole. When the result still changes under the redactor's final check, the view is withheld.

use ams_core::redact::{MARKER, Redactor};

/// Maps whose values are all treated as credentials, by position.
const MAP_KEYS: [&str; 6] = [
    "env",
    "headers",
    "http_headers",
    "env_http_headers",
    "environment",
    "secrets",
];

/// Shown when the redacted text cannot be proven clean.
pub(crate) const WITHHELD: &str =
    "The redacted text could not be verified, so the raw view is withheld.";

fn is_map_key(k: &str) -> bool {
    MAP_KEYS.contains(&k.to_ascii_lowercase().as_str())
}

/// Net count of opening minus closing brackets outside string literals.
fn balance(s: &str) -> i32 {
    let (mut depth, mut quote, mut escaped) = (0i32, None::<char>, false);
    for c in s.chars() {
        match quote {
            Some(q) => {
                if escaped {
                    escaped = false;
                } else if c == '\\' && q == '"' {
                    escaped = true;
                } else if c == q {
                    quote = None;
                }
            }
            None => match c {
                '"' | '\'' => quote = Some(c),
                '{' | '[' => depth += 1,
                '}' | ']' => depth -= 1,
                '#' => break,
                _ => {}
            },
        }
    }
    depth
}

/// `(key, byte offset where the value starts)` of a `key: value` or `key = value` line.
fn split_kv(line: &str) -> Option<(String, usize)> {
    let t = line.trim_start();
    let lead = line.len() - t.len();
    if t.starts_with('#') || t.starts_with("//") || t.starts_with('[') && !t.starts_with("[\"") {
        return None;
    }
    if let Some(q) = t.chars().next().filter(|c| matches!(c, '"' | '\'')) {
        let end = t[1..].find(q)? + 1;
        let key = &t[1..end];
        let rest = &t[end + 1..];
        let after = rest.trim_start();
        let sep = after.chars().next().filter(|c| matches!(c, ':' | '='))?;
        let value_at = lead + end + 1 + (rest.len() - after.len()) + sep.len_utf8();
        return Some((key.to_owned(), value_at));
    }
    let at = t.find(['=', ':'])?;
    let key = t[..at].trim();
    let plain = !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-' | ' '));
    // a `://` after the colon is an address, not a key
    if !plain || t[at..].starts_with("://") {
        return None;
    }
    Some((key.to_owned(), lead + at + 1))
}

/// Replaces the credential values among the quoted strings of an argument list line: the value of
/// a sensitive `--flag value` or `--flag=value` pair. `hide_next` carries a pending flag across lines.
fn redact_arg_line(redactor: &Redactor, text: &str, hide_next: &mut bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('"') {
        out.push_str(&rest[..=open]);
        let after = &rest[open + 1..];
        // the closing quote, skipping escaped characters
        let (mut end, mut escaped) = (None, false);
        for (i, c) in after.char_indices() {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                end = Some(i);
                break;
            }
        }
        let Some(end) = end else {
            out.push_str(after);
            return out;
        };
        let token = &after[..end];
        if *hide_next {
            out.push_str(MARKER);
            *hide_next = false;
        } else if let Some(flag) = token.strip_prefix('-').map(|t| t.trim_start_matches('-')) {
            match flag.split_once('=') {
                Some((name, _)) if redactor.is_sensitive_key(name) => {
                    let dashes = &token[..token.len() - flag.len()];
                    out.push_str(&format!("{dashes}{name}={MARKER}"));
                }
                None if redactor.is_sensitive_key(flag) => {
                    *hide_next = true;
                    out.push_str(token);
                }
                _ => out.push_str(token),
            }
        } else {
            out.push_str(token);
        }
        out.push('"');
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

fn is_args_key(k: &str) -> bool {
    matches!(k.to_ascii_lowercase().as_str(), "args" | "arguments")
}

fn replaced(line: &str, value_at: usize) -> String {
    let head = &line[..value_at];
    let tail = line[value_at..].trim_end();
    let comma = if tail.ends_with(',') { "," } else { "" };
    format!("{head} \"{MARKER}\"{comma}")
}

/// Redacts the text of one source for the raw view.
pub(crate) fn redact_raw(redactor: &Redactor, text: &str) -> String {
    let whole = redactor.redact_text(text);
    let mut out: Vec<String> = Vec::new();
    let mut map_depth = 0i32; // inside a `{ ... }` map of a JSON-like document
    let mut toml_map = false; // inside a `[... .env]` table
    let mut swallow = 0i32; // lines of a multi-line value being replaced
    let mut args_block: Option<(i32, bool)> = None; // inside a multi-line argument list
    for line in whole.as_str().lines() {
        if let Some((depth, mut hide)) = args_block {
            out.push(redact_arg_line(redactor, line, &mut hide));
            let depth = depth + balance(line);
            args_block = (depth > 0).then_some((depth, hide));
            continue;
        }
        if swallow > 0 {
            swallow += balance(line);
            continue;
        }
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') && !trimmed.contains('=') {
            let last = trimmed
                .trim_matches(|c| c == '[' || c == ']')
                .rsplit('.')
                .next()
                .unwrap_or("")
                .trim_matches(|c| c == '"' || c == '\'');
            toml_map = is_map_key(last);
            out.push(line.to_owned());
            continue;
        }
        let kv = split_kv(line);
        let Some((key, value_at)) = kv else {
            if map_depth > 0 {
                map_depth += balance(line);
            }
            out.push(line.to_owned());
            continue;
        };
        let value = &line[value_at..];
        let b = balance(value);
        let in_map = map_depth > 0 || toml_map;
        if is_args_key(&key) && !in_map && value.trim_start().starts_with('[') {
            let mut hide = false;
            out.push(format!(
                "{}{}",
                &line[..value_at],
                redact_arg_line(redactor, value, &mut hide)
            ));
            if b > 0 {
                args_block = Some((b, hide));
            }
        } else if in_map {
            // a value inside a credential map is a credential by position; a nested block goes with it
            swallow = b.max(0);
            out.push(replaced(line, value_at));
        } else if redactor.is_sensitive_key(&key) {
            swallow = b.max(0);
            out.push(replaced(line, value_at));
        } else if is_map_key(&key) && value.trim_start().starts_with('{') {
            if b > 0 {
                // the map continues on the next lines: judge each of its values by position
                map_depth = b;
                out.push(line.to_owned());
            } else {
                out.push(replaced(line, value_at));
            }
        } else {
            out.push(line.to_owned());
        }
    }
    let mut result = out.join("\n");
    if text.ends_with('\n') {
        result.push('\n');
    }
    for _ in 0..2 {
        if redactor.final_check(&result).is_ok() {
            return result;
        }
        result = redactor.redact_text(&result).as_str().to_owned();
    }
    if redactor.final_check(&result).is_ok() {
        result
    } else {
        WITHHELD.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(text: &str) -> String {
        redact_raw(&Redactor::new(), text)
    }

    #[test]
    fn values_of_sensitive_keys_are_replaced_and_names_stay() {
        let out = r(
            "[mcp_servers.a]\nurl = \"https://x.example.invalid/mcp\"\nbearer_token_env_var = \"PLANTED-VALUE-1\"\n",
        );
        assert!(out.contains("bearer_token_env_var"));
        assert!(!out.contains("PLANTED-VALUE-1"));
        assert!(out.contains("https://x.example.invalid/mcp"), "{out}");
    }

    #[test]
    fn every_value_of_an_env_table_is_replaced_whatever_its_key() {
        let out = r(
            "[mcp_servers.a.env]\nHARMLESS_NAME = \"PLANTED-VALUE-2\"\nOTHER = \"PLANTED-VALUE-3\"\n[mcp_servers.b]\ncommand = \"tool\"\n",
        );
        assert!(
            !out.contains("PLANTED-VALUE-2") && !out.contains("PLANTED-VALUE-3"),
            "{out}"
        );
        assert!(
            out.contains("HARMLESS_NAME") && out.contains("command = \"tool\""),
            "{out}"
        );
    }

    #[test]
    fn every_value_of_a_json_env_map_is_replaced() {
        let out = r(
            "{\n  \"mcpServers\": {\n    \"a\": {\n      \"command\": \"tool\",\n      \"env\": {\n        \"PLAIN_NAME\": \"PLANTED-VALUE-4\",\n        \"OTHER\": \"PLANTED-VALUE-5\"\n      },\n      \"args\": [\"--flag\"]\n    }\n  }\n}\n",
        );
        assert!(
            !out.contains("PLANTED-VALUE-4") && !out.contains("PLANTED-VALUE-5"),
            "{out}"
        );
        assert!(out.contains("\"command\": \"tool\""), "{out}");
        assert!(out.contains("\"args\": [\"--flag\"]"), "{out}");
    }

    #[test]
    fn an_inline_map_and_a_multi_line_value_are_replaced_as_a_whole() {
        let out = r(
            "env = { A = \"PLANTED-VALUE-6\", B = \"PLANTED-VALUE-7\" }\n\"token\": [\n  \"PLANTED-VALUE-8\",\n  \"PLANTED-VALUE-9\"\n],\nname = \"kept\"\n",
        );
        for p in [
            "PLANTED-VALUE-6",
            "PLANTED-VALUE-7",
            "PLANTED-VALUE-8",
            "PLANTED-VALUE-9",
        ] {
            assert!(!out.contains(p), "{p} in {out}");
        }
        assert!(out.contains("name = \"kept\""), "{out}");
    }

    #[test]
    fn address_credentials_private_keys_and_token_shapes_are_replaced_in_any_text() {
        let out = r(
            "see https://user:PLANTED-PW@host.example.invalid/x\nsk-abcdefghijklmnop12345 is a key\n-----BEGIN PRIVATE KEY-----\nPLANTED-KEY-BODY\n-----END PRIVATE KEY-----\n",
        );
        assert!(
            !out.contains("PLANTED-PW") && !out.contains("abcdefghijklmnop12345"),
            "{out}"
        );
        assert!(!out.contains("PLANTED-KEY-BODY"), "{out}");
    }

    #[test]
    fn the_value_after_a_sensitive_flag_is_replaced_in_single_and_multi_line_lists() {
        let out = r(
            "args = [\"--api-key\", \"PLANTED-VALUE-10\", \"--plain\", \"--token=PLANTED-VALUE-11\"]\n\"args\": [\n  \"--password\",\n  \"PLANTED-VALUE-12\",\n  \"-y\"\n],\nafter = 1\n",
        );
        for p in ["PLANTED-VALUE-10", "PLANTED-VALUE-11", "PLANTED-VALUE-12"] {
            assert!(!out.contains(p), "{p} in {out}");
        }
        assert!(
            out.contains("\"--plain\"") && out.contains("\"-y\"") && out.contains("after = 1"),
            "{out}"
        );
    }

    #[test]
    fn plain_text_is_unchanged() {
        let text = "# Title\n\nSome instructions: keep answers short.\n- item\n";
        assert_eq!(r(text), text);
    }
}
