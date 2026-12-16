//! Path tokens for everything the write side stores. The engine works with resolved paths, but
//! the journal, the audit history and the snapshot index keep only tokenized paths such as
//! `$HOME/.codex/config.toml`, so no database row carries a user folder name (INV-31). The same
//! token text is written in the journal and in the snapshot index, so a snapshot can be paired
//! with the paths of its operation.

use ams_adapter_api::tokens::{dedupe_key, normalize_abs};

/// Maps resolved paths to token paths and back, over the roots of the session.
#[derive(Clone, Debug)]
pub struct Tokenizer {
    /// `(token, resolved base)`, longest base first so the closest root wins.
    bases: Vec<(String, String)>,
}

impl Tokenizer {
    /// `home` and `appdata` are the profile folders; `vars` are the override variables of the
    /// adapters (`CODEX_HOME` and so on) with their values.
    pub fn new(home: &str, appdata: &str, vars: &[(String, String)]) -> Self {
        let mut bases: Vec<(String, String)> = Vec::new();
        let mut add = |token: String, abs: &str| {
            if let Ok(n) = normalize_abs(abs) {
                bases.push((token, n.trim_end_matches('\\').to_owned()));
            }
        };
        add("$HOME".into(), home);
        add("$APPDATA".into(), appdata);
        for (name, value) in vars {
            add(format!("${name}"), value);
        }
        bases.sort_by_key(|(_, b)| std::cmp::Reverse(b.len()));
        Self { bases }
    }

    /// The token form of a resolved path, or the path itself when no root holds it.
    pub fn token(&self, abs: &str) -> String {
        let Ok(norm) = normalize_abs(abs) else {
            return abs.to_owned();
        };
        let key = dedupe_key(&norm);
        for (token, base) in &self.bases {
            let bk = dedupe_key(base);
            let Some(rest) = key.strip_prefix(bk.as_str()) else {
                continue;
            };
            if rest.is_empty() {
                return token.clone();
            }
            if rest.starts_with('\\') {
                // the case-folded key and the path have the same number of characters
                let tail: String = norm.chars().skip(base.chars().count()).collect();
                return format!("{token}/{}", tail.trim_matches('\\').replace('\\', "/"));
            }
        }
        abs.to_owned()
    }

    /// The resolved path of a token form; a text that is no token is returned as it is.
    pub fn path(&self, token: &str) -> String {
        for (name, base) in &self.bases {
            let Some(rest) = token.strip_prefix(name.as_str()) else {
                continue;
            };
            if rest.is_empty() {
                return base.clone();
            }
            if let Some(tail) = rest.strip_prefix('/') {
                return format!("{base}\\{}", tail.replace('/', "\\"));
            }
        }
        token.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t() -> Tokenizer {
        Tokenizer::new(
            r"C:\Users\test",
            r"C:\Users\test\AppData\Roaming",
            &[("CODEX_HOME".into(), r"C:\Users\test\.codex-alt".into())],
        )
    }

    #[test]
    fn the_closest_root_wins_and_the_token_round_trips() {
        let t = t();
        for (abs, token) in [
            (
                r"C:\Users\test\.kiro\settings\mcp.json",
                "$HOME/.kiro/settings/mcp.json",
            ),
            (
                r"C:\Users\test\AppData\Roaming\Code\User\mcp.json",
                "$APPDATA/Code/User/mcp.json",
            ),
            (
                r"C:\Users\test\.codex-alt\config.toml",
                "$CODEX_HOME/config.toml",
            ),
            (r"C:\Users\test", "$HOME"),
        ] {
            assert_eq!(t.token(abs), token);
            assert_eq!(t.path(token), abs);
        }
    }

    #[test]
    fn matching_ignores_case_and_keeps_the_spelling_of_the_path() {
        let t = t();
        assert_eq!(
            t.token(r"c:\users\TEST\.Codex\Config.toml"),
            "$HOME/.Codex/Config.toml"
        );
    }

    #[test]
    fn a_path_outside_every_root_stays_as_it_is_and_a_sibling_name_is_not_a_prefix() {
        let t = t();
        assert_eq!(t.token(r"D:\other\x.toml"), r"D:\other\x.toml");
        assert_eq!(t.token(r"C:\Users\test2\x.toml"), r"C:\Users\test2\x.toml");
        assert_eq!(t.path(r"D:\other\x.toml"), r"D:\other\x.toml");
    }
}
