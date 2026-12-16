//! Endpoint fingerprint (AMS-D39), rules N0, R1 to R10 and L1 to L7 of the introduction, section 3.2.1.
//! Pure: no filesystem, no PATH lookup, no network.
use ams_adapter_api::tokens::{EnvSnapshot, TokenDef, token_bases};
use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;
use url::Url;

pub const FP_VERSION: u8 = 1;

/// Query parameter names dropped before hashing (versioned data, owner to confirm).
pub const CRED_PARAMS: &[&str] = &[
    "token",
    "access_token",
    "api_key",
    "apikey",
    "key",
    "secret",
    "password",
    "auth",
    "authorization",
    "sig",
    "signature",
];
/// Command-line flags dropped with their value argument.
pub const CRED_FLAGS: &[&str] = &[
    "--token",
    "--api-key",
    "--apikey",
    "--secret",
    "--password",
    "--auth",
    "--authorization",
    "--bearer",
    "--access-token",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    Normalized,
    Templated,
    Raw,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fingerprint {
    pub version: u8,
    pub quality: Quality,
    pub canonical: String,
    pub hash: [u8; 32],
    /// A name, not a value: the URL carried `user:password@`.
    pub credential_in_url: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unfingerprintable {
    EmptyEndpoint,
    NoCommand,
}

impl Fingerprint {
    pub fn hash_hex(&self) -> String {
        self.hash.iter().map(|b| format!("{b:02x}")).collect()
    }
}

/// `SHA256("ams.endpoint.v1\n" + canonical)`.
pub fn hash_canonical(canonical: &str) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(b"ams.endpoint.v1\n");
    h.update(canonical.as_bytes());
    h.finalize().into()
}

fn json_str(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Compact JSON array of strings and nested arrays of strings.
fn canonical_array(items: &[Item]) -> String {
    let mut out = String::from("[");
    for (i, it) in items.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        match it {
            Item::S(s) => json_str(s, &mut out),
            Item::A(v) => {
                out.push('[');
                for (j, s) in v.iter().enumerate() {
                    if j > 0 {
                        out.push(',');
                    }
                    json_str(s, &mut out);
                }
                out.push(']');
            }
        }
    }
    out.push(']');
    out
}

enum Item {
    S(String),
    A(Vec<String>),
}

fn finish(quality: Quality, canonical: String, credential_in_url: bool) -> Fingerprint {
    let hash = hash_canonical(&canonical);
    Fingerprint {
        version: FP_VERSION,
        quality,
        canonical,
        hash,
        credential_in_url,
    }
}

/// N0: NFC. A string with U+0000 is reported to the caller as `None` (treated as Raw).
fn n0(s: &str) -> Option<String> {
    if s.contains('\0') {
        None
    } else {
        Some(s.nfc().collect())
    }
}

fn is_placeholder(u: &str) -> bool {
    if u.contains("${") || u.contains("{env:") || u.contains("{{") {
        return true;
    }
    let b: Vec<char> = u.chars().collect();
    for (i, c) in b.iter().enumerate() {
        if *c == '$'
            && b.get(i + 1)
                .is_some_and(|n| n.is_ascii_alphabetic() || *n == '_')
        {
            return true;
        }
        if *c == '%' {
            // `%NAME%` where NAME is an identifier that is not a two-digit hex pair (percent escape)
            let rest: String = b[i + 1..].iter().collect();
            if let Some(end) = rest.find('%') {
                let name = &rest[..end];
                let ident = !name.is_empty()
                    && name
                        .chars()
                        .next()
                        .is_some_and(|f| f.is_ascii_alphabetic() || f == '_')
                    && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
                let hex_pair = name.len() == 2 && name.chars().all(|c| c.is_ascii_hexdigit());
                if ident && !hex_pair {
                    return true;
                }
            }
        }
    }
    false
}

const UNRESERVED: &str = "-._~";

/// R7 percent step: decode escapes of unreserved characters, uppercase the hex of the others.
pub fn normalize_percent(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && b[i + 1].is_ascii_hexdigit()
            && b[i + 2].is_ascii_hexdigit()
        {
            let v = u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap_or(0);
            let c = v as char;
            if v.is_ascii() && (c.is_ascii_alphanumeric() || UNRESERVED.contains(c)) {
                out.push(c);
            } else {
                out.push('%');
                out.push_str(&s[i + 1..i + 3].to_ascii_uppercase());
            }
            i += 3;
        } else {
            // copy one UTF-8 character
            let ch = s[i..].chars().next().unwrap_or('\u{fffd}');
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

fn percent_decode_lossy(s: &str) -> String {
    let b = s.as_bytes();
    let mut v = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && b[i + 1].is_ascii_hexdigit()
            && b[i + 2].is_ascii_hexdigit()
        {
            v.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap_or(0));
            i += 3;
        } else {
            v.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&v).into_owned()
}

/// R3 to R10 for an already N0-processed URL. `None` means "not a normalizable http(s) URL".
fn canonical_url(u: &str) -> Option<(String, bool)> {
    let url = Url::parse(u).ok()?;
    if url.scheme() != "http" && url.scheme() != "https" {
        return None;
    }
    let host = url.host_str()?;
    let cred = !url.username().is_empty() || url.password().is_some();
    let mut s = format!("{}://{}", url.scheme(), host);
    if let Some(p) = url.port() {
        s.push(':');
        s.push_str(&p.to_string());
    }
    let path = if url.path().is_empty() {
        "/"
    } else {
        url.path()
    };
    s.push_str(&normalize_percent(path));
    if let Some(q) = url.query() {
        let mut kept: Vec<&str> = q
            .split('&')
            .filter(|p| !p.is_empty())
            .filter(|p| {
                let name =
                    percent_decode_lossy(p.split_once('=').map_or(p, |(n, _)| n)).to_lowercase();
                !CRED_PARAMS.contains(&name.as_str())
            })
            .collect();
        kept.sort_by(|a, b| {
            let (ka, kb) = (
                a.split_once('=').unwrap_or((a, "")),
                b.split_once('=').unwrap_or((b, "")),
            );
            (ka.0.as_bytes(), ka.1.as_bytes()).cmp(&(kb.0.as_bytes(), kb.1.as_bytes()))
        });
        if !kept.is_empty() {
            s.push('?');
            s.push_str(&kept.join("&"));
        }
    }
    Some((s, cred))
}

/// Rules R1 to R10.
pub fn fingerprint_remote(input: &str) -> Result<Fingerprint, Unfingerprintable> {
    let u = input.trim_matches(|c: char| c.is_ascii_whitespace());
    if u.is_empty() {
        return Err(Unfingerprintable::EmptyEndpoint);
    }
    let Some(u) = n0(u) else {
        return Ok(finish(
            Quality::Raw,
            canonical_array(&[Item::S("remote-raw".into()), Item::S(input.into())]),
            false,
        ));
    };
    if is_placeholder(&u) {
        return Ok(finish(
            Quality::Templated,
            canonical_array(&[Item::S("remote-t".into()), Item::S(u)]),
            false,
        ));
    }
    match canonical_url(&u) {
        Some((c, cred)) => Ok(finish(
            Quality::Normalized,
            canonical_array(&[Item::S("remote".into()), Item::S(c)]),
            cred,
        )),
        None => Ok(finish(
            Quality::Raw,
            canonical_array(&[Item::S("remote-raw".into()), Item::S(u)]),
            false,
        )),
    }
}

// ---- local endpoints --------------------------------------------------------------------------

const EXTS: [&str; 4] = [".exe", ".cmd", ".bat", ".com"];

fn strip_ext(s: &str) -> String {
    for e in EXTS {
        if let Some(r) = s.strip_suffix(e) {
            return r.to_owned();
        }
    }
    s.to_owned()
}

fn strip_quotes(s: &str) -> &str {
    let s = s.trim();
    for q in ['"', '\''] {
        if s.len() >= 2 && s.starts_with(q) && s.ends_with(q) {
            return &s[1..s.len() - 1];
        }
    }
    s
}

fn looks_like_path(c: &str) -> bool {
    let b = c.as_bytes();
    c.contains('\\')
        || c.contains('/')
        || (b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':')
}

/// Path part of L3 (no extension stripping). The token stays upper-case, the rest is lower-case.
fn norm_path(c: &str, bases: &[(String, String)]) -> String {
    let s = c.replace('\\', "/");
    let (lead, rest) = if let Some(r) = s.strip_prefix("//") {
        ("//", r)
    } else {
        ("", s.as_str())
    };
    let mut segs: Vec<&str> = Vec::new();
    for seg in rest.split('/') {
        if seg.is_empty() || seg == "." {
            // drop empty (collapsed separators) and `.` segments; a leading `/` is restored below
            continue;
        }
        segs.push(seg);
    }
    let absolute_unix = lead.is_empty() && rest.starts_with('/');
    let mut joined = segs.join("/");
    if absolute_unix {
        joined.insert(0, '/');
    }
    let mut out = format!("{lead}{joined}");
    // longest token base prefix, case-insensitive, on a segment boundary
    let lower = out.to_lowercase();
    let mut best: Option<(usize, &str)> = None;
    for (token, base) in bases {
        let b = base.replace('\\', "/").to_lowercase();
        let b = b.trim_end_matches('/');
        let hit = lower == b || lower.strip_prefix(b).is_some_and(|r| r.starts_with('/'));
        if hit && best.is_none_or(|(l, _)| b.len() > l) {
            best = Some((b.len(), token));
        }
    }
    if let Some((len, token)) = best {
        let rest = &lower[len..];
        return format!("${token}{rest}");
    }
    out = lower;
    out
}

fn norm_command(c: &str, bases: &[(String, String)]) -> String {
    let c = strip_quotes(c);
    if looks_like_path(c) {
        strip_ext(&norm_path(c, bases))
    } else {
        strip_ext(&c.to_lowercase())
    }
}

fn strip_version_npm(p: &str) -> String {
    match p.rfind('@') {
        Some(i) if i > 0 => p[..i].to_owned(),
        _ => p.to_owned(),
    }
}

fn strip_version_uv(p: &str) -> String {
    let cut = ["==", ">=", "<=", "~=", "!=", "@"]
        .iter()
        .filter_map(|m| p.find(m))
        .filter(|i| *i > 0)
        .min();
    match cut {
        Some(i) => p[..i].to_owned(),
        None => p.to_owned(),
    }
}

fn strip_image_tag(p: &str) -> String {
    let p = p.split('@').next().unwrap_or(p);
    // a `:` after the last `/` starts a tag (a `:` before it is a registry port)
    let slash = p.rfind('/').map_or(0, |i| i + 1);
    match p[slash..].find(':') {
        Some(i) => p[..slash + i].to_owned(),
        None => p.to_owned(),
    }
}

fn apply_launcher(c: &str, args: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    match c {
        "npx" | "pnpm" | "yarn" | "uvx" => {
            let drop: &[&str] = if c == "uvx" {
                &["-q", "--quiet"]
            } else {
                &["-y", "--yes", "-q", "--quiet"]
            };
            let mut i = 0;
            if matches!(c, "pnpm" | "yarn") {
                // `dlx` selects the runner form; other forms are left untouched (principle 1)
                if args.first().map(String::as_str) != Some("dlx") {
                    return args.to_vec();
                }
                out.push("dlx".into());
                i = 1;
            }
            while i < args.len() && drop.contains(&args[i].as_str()) {
                i += 1;
            }
            if i < args.len() {
                let pkg = &args[i];
                if pkg.starts_with('-') {
                    out.push(pkg.clone());
                } else if c == "uvx" {
                    out.push(strip_version_uv(pkg));
                } else {
                    out.push(strip_version_npm(pkg));
                }
                i += 1;
            }
            out.extend(args[i..].iter().cloned());
        }
        "docker" => {
            const DROP: [&str; 5] = ["-i", "-t", "-it", "--rm", "--init"];
            const WITH_VALUE_DROP: [&str; 2] = ["-e", "--env"];
            const WITH_VALUE_KEEP: [&str; 8] = [
                "-v",
                "--volume",
                "-p",
                "--publish",
                "--name",
                "-w",
                "--workdir",
                "--network",
            ];
            let mut i = 0;
            let mut image_done = false;
            while i < args.len() {
                let a = args[i].as_str();
                if !image_done {
                    if DROP.contains(&a) {
                        i += 1;
                        continue;
                    }
                    if WITH_VALUE_DROP.contains(&a) {
                        i += 2;
                        continue;
                    }
                    if WITH_VALUE_KEEP.contains(&a) {
                        out.push(a.to_owned());
                        if let Some(v) = args.get(i + 1) {
                            out.push(v.clone());
                        }
                        i += 2;
                        continue;
                    }
                    if !a.starts_with('-') && a != "run" {
                        out.push(strip_image_tag(a));
                        image_done = true;
                        i += 1;
                        continue;
                    }
                }
                out.push(a.to_owned());
                i += 1;
            }
        }
        _ => out.extend(args.iter().cloned()),
    }
    out
}

fn drop_credential_args(args: Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        let flag = a
            .split_once('=')
            .map_or(a.as_str(), |(f, _)| f)
            .to_lowercase();
        if CRED_FLAGS.contains(&flag.as_str()) {
            if a.contains('=') {
                i += 1;
            } else {
                i += 2;
            }
            continue;
        }
        if let Some((name, _)) = a.split_once('=') {
            let ident = !name.is_empty()
                && name
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
            let up = name.to_uppercase();
            if ident
                && ["TOKEN", "KEY", "SECRET", "PASSWORD"]
                    .iter()
                    .any(|w| up.contains(w))
            {
                i += 1;
                continue;
            }
        }
        out.push(a.clone());
        i += 1;
    }
    out
}

fn looks_abs_windows(a: &str) -> bool {
    let b = a.as_bytes();
    (b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/'))
        || a.starts_with("\\\\")
        || a.starts_with("~/")
        || a.starts_with("$HOME")
        || a.to_uppercase().starts_with("%USERPROFILE%")
        || a.to_uppercase().starts_with("%APPDATA%")
}

fn norm_arg(a: &str, bases: &[(String, String)]) -> String {
    let a: String = a.nfc().collect();
    if (a.starts_with("http://") || a.starts_with("https://"))
        && !is_placeholder(&a)
        && let Some((c, _)) = canonical_url(&a)
    {
        return c;
    }
    if looks_abs_windows(&a) {
        return norm_path(&a, bases);
    }
    a
}

/// Rules L1 to L7. `env` and `defs` only supply the token bases (`$HOME`, `$APPDATA`, ...).
pub fn fingerprint_local(
    command: &str,
    args: &[&str],
    env: &EnvSnapshot,
    defs: &[TokenDef],
) -> Result<Fingerprint, Unfingerprintable> {
    if command.trim().is_empty() {
        return Err(Unfingerprintable::NoCommand);
    }
    if command.contains('\0') || args.iter().any(|a| a.contains('\0')) {
        let raw = canonical_array(&[Item::S("local-raw".into()), Item::S(command.into())]);
        return Ok(finish(Quality::Raw, raw, false));
    }
    let bases = token_bases(env, defs);
    let cmd0: String = strip_quotes(command).nfc().collect();
    let mut c = norm_command(&cmd0, &bases);
    let mut a: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
    // L4: `cmd /d /s /q /c <command> ...`, depth at most 2
    for _ in 0..2 {
        if c != "cmd" {
            break;
        }
        let mut i = 0;
        while i < a.len() && ["/d", "/s", "/q"].contains(&a[i].to_lowercase().as_str()) {
            i += 1;
        }
        if i < a.len() && a[i].eq_ignore_ascii_case("/c") && i + 1 < a.len() {
            let next: String = strip_quotes(&a[i + 1]).nfc().collect();
            c = norm_command(&next, &bases);
            a = a[i + 2..].to_vec();
        } else {
            break;
        }
    }
    if c.is_empty() {
        return Err(Unfingerprintable::NoCommand);
    }
    let a = apply_launcher(&c, &a);
    let a = drop_credential_args(a);
    let a: Vec<String> = a.iter().map(|x| norm_arg(x, &bases)).collect();
    let canon = canonical_array(&[Item::S("local".into()), Item::S(c), Item::A(a)]);
    Ok(finish(Quality::Normalized, canon, false))
}
