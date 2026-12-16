//! Pure path-token resolution (AMS-Q22).
//! No `std::env`, no `std::fs`: the platform layer fills an `EnvSnapshot` once per scan and hands
//! it to adapters. The same snapshot makes tests deterministic. Algorithm: spk-06-fingerprint-and-path-tokens.md, part B.
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
pub struct EnvSnapshot {
    /// Keys are ASCII upper-cased (Windows environment names are case-insensitive).
    vars: BTreeMap<String, String>,
    /// Filled by the platform layer from the known-folder API, not from guesses.
    home: Option<String>,
    appdata: Option<String>,
}

impl EnvSnapshot {
    pub fn new(home: Option<&str>, appdata: Option<&str>, vars: &[(&str, &str)]) -> Self {
        Self {
            vars: vars
                .iter()
                .map(|(k, v)| (k.to_ascii_uppercase(), (*v).to_owned()))
                .collect(),
            home: home.map(str::to_owned),
            appdata: appdata.map(str::to_owned),
        }
    }
    fn var(&self, name: &str) -> Option<&str> {
        self.vars
            .get(&name.to_ascii_uppercase())
            .map(String::as_str)
    }
}

/// Declared by an adapter for its own override variable.
#[derive(Clone, Debug)]
pub struct TokenDef {
    pub token: &'static str,         // "CODEX_HOME"
    pub env_var: &'static str,       // "CODEX_HOME"
    pub default_under: &'static str, // "HOME"
    pub default_dir: &'static str,   // dot-folder name including the leading dot
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    Default,
    EnvOverride(String),
} // variable NAME only, never its value

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedPath {
    pub path: String,
    pub origin: Origin,
    /// True when a segment looks like an 8.3 short name (`~1`): core must real-path it before the
    /// dedupe key is trusted (rule T9).
    pub short_name: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenError {
    BadTemplate,
    UnknownToken,
    Unresolved, // no value and no safe default: surface as "unknown", never guess
    NotAbsolute,
    EscapesRoot,  // `..` anywhere (INV-23)
    ReservedName, // CON, NUL, trailing dot or space
}

pub fn resolve(
    template: &str,
    env: &EnvSnapshot,
    defs: &[TokenDef],
) -> Result<ResolvedPath, TokenError> {
    let rest = template.strip_prefix('$').ok_or(TokenError::BadTemplate)?;
    let (token, tail) = match rest.split_once('/') {
        Some((t, r)) => (t, Some(r)),
        None => (rest, None),
    };
    let (base, origin) = base_for(token, env, defs)?;
    let mut path = normalize_abs(&base)?;
    if let Some(tail) = tail {
        for seg in tail.split('/') {
            check_segment(seg)?;
            if seg.is_empty() || seg == "." {
                continue;
            }
            path.push('\\');
            path.push_str(seg);
        }
    }
    let short_name = path.split('\\').any(is_short_name);
    Ok(ResolvedPath {
        path,
        origin,
        short_name,
    })
}

fn is_short_name(seg: &str) -> bool {
    let b = seg.as_bytes();
    b.windows(2).any(|w| w[0] == b'~' && w[1].is_ascii_digit())
}

/// Dedupe key (rule T8, INV-36): each character replaced by its single-character Unicode uppercase
/// mapping when one exists. An approximation of NTFS case-insensitive comparison.
pub fn dedupe_key(path: &str) -> String {
    path.chars()
        .map(|c| {
            let mut up = c.to_uppercase();
            match (up.next(), up.next()) {
                (Some(u), None) => u,
                _ => c,
            }
        })
        .collect()
}

/// Resolved (token, base path) pairs of a snapshot: `HOME`, `APPDATA` and every declared token.
pub fn token_bases(env: &EnvSnapshot, defs: &[TokenDef]) -> Vec<(String, String)> {
    let mut v = Vec::new();
    for t in ["HOME", "APPDATA"] {
        if let Ok(b) = base_for(t, env, defs).and_then(|(b, _)| normalize_abs(&b)) {
            v.push((t.to_owned(), b));
        }
    }
    for d in defs {
        if let Ok(b) = base_for(d.token, env, defs).and_then(|(b, _)| normalize_abs(&b)) {
            v.push((d.token.to_owned(), b));
        }
    }
    v
}

/// Inverse of `resolve`, for display and diagnostics (rule T9 text): replace the longest
/// case-insensitive prefix that equals a token base with the token. `None` when no base matches.
pub fn tokenize(path: &str, env: &EnvSnapshot, defs: &[TokenDef]) -> Option<String> {
    let norm = normalize_abs(path).ok()?;
    let key = dedupe_key(&norm);
    let mut best: Option<(usize, String)> = None;
    for (token, base) in token_bases(env, defs) {
        let bk = dedupe_key(&base);
        let bk = bk.trim_end_matches('\\');
        let under = key == bk || key.strip_prefix(bk).is_some_and(|r| r.starts_with('\\'));
        if under && best.as_ref().is_none_or(|(l, _)| bk.chars().count() > *l) {
            let rest: String = norm.chars().skip(bk.chars().count()).collect();
            let rest = rest.trim_start_matches('\\').replace('\\', "/");
            let out = if rest.is_empty() {
                format!("${token}")
            } else {
                format!("${token}/{rest}")
            };
            best = Some((bk.chars().count(), out));
        }
    }
    best.map(|(_, s)| s)
}

fn base_for(
    token: &str,
    env: &EnvSnapshot,
    defs: &[TokenDef],
) -> Result<(String, Origin), TokenError> {
    match token {
        "HOME" => env
            .home
            .clone()
            .map(|h| (h, Origin::Default))
            .ok_or(TokenError::Unresolved),
        "APPDATA" => env
            .appdata
            .clone()
            .map(|h| (h, Origin::Default))
            .ok_or(TokenError::Unresolved),
        other => {
            let def = defs
                .iter()
                .find(|d| d.token == other)
                .ok_or(TokenError::UnknownToken)?;
            // set and non-empty after trimming -> override; otherwise the documented default
            if let Some(v) = env
                .var(def.env_var)
                .map(str::trim)
                .filter(|v| !v.is_empty())
            {
                return Ok((v.to_owned(), Origin::EnvOverride(def.env_var.to_owned())));
            }
            let (parent, _) = base_for(def.default_under, env, defs)?;
            Ok((
                format!(
                    "{}\\{}",
                    parent.trim_end_matches(['\\', '/']),
                    def.default_dir
                ),
                Origin::Default,
            ))
        }
    }
}

fn check_segment(seg: &str) -> Result<(), TokenError> {
    if seg == ".." {
        return Err(TokenError::EscapesRoot);
    }
    if seg.is_empty() || seg == "." {
        return Ok(());
    }
    if seg.ends_with('.') || seg.ends_with(' ') {
        return Err(TokenError::ReservedName);
    }
    let stem = seg.split('.').next().unwrap_or(seg).to_ascii_uppercase();
    const RESERVED: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if RESERVED.contains(&stem.as_str()) {
        return Err(TokenError::ReservedName);
    }
    Ok(())
}

/// Lexical normalization only. Real-path, junction and 8.3 handling belong to core (INV-24).
pub fn normalize_abs(raw: &str) -> Result<String, TokenError> {
    let s = raw.trim();
    let s = if let Some(r) = s.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{r}")
    } else if let Some(r) = s.strip_prefix(r"\\?\") {
        r.to_owned()
    } else {
        s.to_owned()
    };
    let s = s.replace('/', "\\");
    let (prefix, rest): (String, &str) = if let Some(unc) = s.strip_prefix(r"\\") {
        let mut it = unc.splitn(3, '\\');
        let (server, share) = (it.next().unwrap_or(""), it.next().unwrap_or(""));
        if server.is_empty() || share.is_empty() {
            return Err(TokenError::NotAbsolute);
        }
        (format!(r"\\{server}\{share}"), it.next().unwrap_or(""))
    } else {
        let b = s.as_bytes();
        if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\' {
            (format!("{}:", (b[0] as char).to_ascii_uppercase()), &s[3..])
        } else {
            return Err(TokenError::NotAbsolute);
        }
    };
    let mut out = prefix;
    let mut any = false;
    for seg in rest.split('\\') {
        check_segment(seg)?;
        if seg.is_empty() || seg == "." {
            continue;
        }
        out.push('\\');
        out.push_str(seg);
        any = true;
    }
    if !any {
        out.push('\\');
    } // root such as `C:\`
    Ok(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    const CODEX: TokenDef = TokenDef {
        token: "CODEX_HOME",
        env_var: "CODEX_HOME",
        default_under: "HOME",
        default_dir: ".codex",
    };

    #[test]
    fn default_when_unset() {
        let env = EnvSnapshot::new(
            Some(r"C:\Users\test"),
            Some(r"C:\Users\test\AppData\Roaming"),
            &[],
        );
        let r = resolve("$CODEX_HOME/config.toml", &env, &[CODEX]).unwrap();
        assert_eq!(r.path, r"C:\Users\test\.codex\config.toml");
        assert_eq!(r.origin, Origin::Default);
    }

    #[test]
    fn override_wins_and_records_name_only() {
        let env = EnvSnapshot::new(
            Some(r"C:\Users\test"),
            None,
            &[("codex_home", "D:/tools/codex/")],
        );
        let r = resolve("$CODEX_HOME/config.toml", &env, &[CODEX]).unwrap();
        assert_eq!(r.path, r"D:\tools\codex\config.toml");
        assert_eq!(r.origin, Origin::EnvOverride("CODEX_HOME".into()));
    }

    #[test]
    fn relative_override_is_an_error_not_a_guess() {
        let env = EnvSnapshot::new(Some(r"C:\Users\test"), None, &[("CODEX_HOME", "codex")]);
        assert_eq!(
            resolve("$CODEX_HOME/config.toml", &env, &[CODEX]),
            Err(TokenError::NotAbsolute)
        );
    }

    #[test]
    fn appdata_missing_is_unresolved() {
        let env = EnvSnapshot::new(Some(r"C:\Users\test"), None, &[]);
        assert_eq!(
            resolve("$APPDATA/Code/User/mcp.json", &env, &[]),
            Err(TokenError::Unresolved)
        );
    }

    #[test]
    fn dotdot_is_rejected() {
        let env = EnvSnapshot::new(Some(r"C:\Users\test"), None, &[]);
        let up = format!("$HOME/{}/x", "..");
        assert_eq!(resolve(&up, &env, &[]), Err(TokenError::EscapesRoot));
    }
}
