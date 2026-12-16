//! SPK-6 proof P6-11: path-token cases K1 to K25, the `tokenize` law, and properties.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ams_adapter_api::tokens::*;
use proptest::prelude::*;

const DEFS: [TokenDef; 3] = [
    TokenDef {
        token: "CODEX_HOME",
        env_var: "CODEX_HOME",
        default_under: "HOME",
        default_dir: ".codex",
    },
    TokenDef {
        token: "KIRO_HOME",
        env_var: "KIRO_HOME",
        default_under: "HOME",
        default_dir: ".kiro",
    },
    TokenDef {
        token: "COPILOT_HOME",
        env_var: "COPILOT_HOME",
        default_under: "HOME",
        default_dir: ".copilot",
    },
];

fn snap(vars: &[(&str, &str)]) -> EnvSnapshot {
    EnvSnapshot::new(
        Some(r"C:\Users\test"),
        Some(r"C:\Users\test\AppData\Roaming"),
        vars,
    )
}
fn res(t: &str, vars: &[(&str, &str)]) -> Result<ResolvedPath, TokenError> {
    resolve(t, &snap(vars), &DEFS)
}
fn path(t: &str, vars: &[(&str, &str)]) -> String {
    res(t, vars).unwrap().path
}

#[test]
fn k1_to_k10_codex_home() {
    let r = res("$CODEX_HOME/config.toml", &[]).unwrap();
    assert_eq!(
        (r.path.as_str(), r.origin),
        (r"C:\Users\test\.codex\config.toml", Origin::Default),
        "K1"
    );
    let r = res("$CODEX_HOME/config.toml", &[("CODEX_HOME", r"D:\ai\codex")]).unwrap();
    assert_eq!(
        (r.path.as_str(), r.origin),
        (
            r"D:\ai\codex\config.toml",
            Origin::EnvOverride("CODEX_HOME".into())
        ),
        "K2"
    );
    assert_eq!(
        path("$CODEX_HOME/config.toml", &[("CODEX_HOME", "d:/ai/codex/")]),
        r"D:\ai\codex\config.toml",
        "K3"
    );
    assert_eq!(
        path("$CODEX_HOME/config.toml", &[("codex_home", r"D:\ai\codex")]),
        r"D:\ai\codex\config.toml",
        "K4"
    );
    for empty in ["", "   "] {
        let r = res("$CODEX_HOME/config.toml", &[("CODEX_HOME", empty)]).unwrap();
        assert_eq!(
            (r.path.as_str(), r.origin),
            (r"C:\Users\test\.codex\config.toml", Origin::Default),
            "K5"
        );
    }
    assert_eq!(
        res("$CODEX_HOME/config.toml", &[("CODEX_HOME", "codex")]),
        Err(TokenError::NotAbsolute),
        "K6"
    );
    assert_eq!(
        res("$CODEX_HOME/config.toml", &[("CODEX_HOME", "C:foo")]),
        Err(TokenError::NotAbsolute),
        "K7"
    );
    assert_eq!(
        path(
            "$CODEX_HOME/config.toml",
            &[("CODEX_HOME", r"\\server\share\codex")]
        ),
        r"\\server\share\codex\config.toml",
        "K8"
    );
    assert_eq!(
        path(
            "$CODEX_HOME/config.toml",
            &[("CODEX_HOME", r"\\?\C:\codex")]
        ),
        r"C:\codex\config.toml",
        "K9"
    );
    assert_eq!(
        res("$CODEX_HOME/config.toml", &[("CODEX_HOME", r"C:\a\..\b")]),
        Err(TokenError::EscapesRoot),
        "K10"
    );
    assert_eq!(
        path(
            "$CODEX_HOME/config.toml",
            &[("CODEX_HOME", r"\\?\UNC\server\share\x")]
        ),
        r"\\server\share\x\config.toml",
        "UNC long form"
    );
}

#[test]
fn k11_to_k19_other_tokens() {
    let r = res("$KIRO_HOME/settings/mcp.json", &[]).unwrap();
    assert_eq!(
        (r.path.as_str(), r.origin),
        (r"C:\Users\test\.kiro\settings\mcp.json", Origin::Default),
        "K11"
    );
    let r = res(
        "$COPILOT_HOME/mcp-config.json",
        &[("COPILOT_HOME", r"E:\cp")],
    )
    .unwrap();
    assert_eq!(
        (r.path.as_str(), r.origin),
        (
            r"E:\cp\mcp-config.json",
            Origin::EnvOverride("COPILOT_HOME".into())
        ),
        "K12"
    );
    assert_eq!(
        path("$APPDATA/Code/User/mcp.json", &[]),
        r"C:\Users\test\AppData\Roaming\Code\User\mcp.json",
        "K13"
    );
    let no_appdata = EnvSnapshot::new(Some(r"C:\Users\test"), None, &[]);
    assert_eq!(
        resolve("$APPDATA/Code/User/mcp.json", &no_appdata, &DEFS),
        Err(TokenError::Unresolved),
        "K14"
    );
    assert_eq!(
        path("$HOME/.config/kilo/kilo.jsonc", &[]),
        r"C:\Users\test\.config\kilo\kilo.jsonc",
        "K15"
    );
    assert_eq!(res("$UNKNOWN/x", &[]), Err(TokenError::UnknownToken), "K16");
    assert_eq!(
        res(&format!("$HOME/{}/x", ".."), &[]),
        Err(TokenError::EscapesRoot),
        "K17"
    );
    assert_eq!(
        res("$HOME/CON/x", &[]),
        Err(TokenError::ReservedName),
        "K18"
    );
    assert_eq!(res("$HOME/a./x", &[]), Err(TokenError::ReservedName), "K18");
    assert_eq!(
        res("$HOME/nul.txt/x", &[]),
        Err(TokenError::ReservedName),
        "stem before the first dot"
    );
    assert_eq!(path("$HOME", &[]), r"C:\Users\test", "K19");
    // the base itself must be absolute when HOME is relative
    assert_eq!(
        resolve(
            "$HOME/x",
            &EnvSnapshot::new(Some("users"), None, &[]),
            &DEFS
        ),
        Err(TokenError::NotAbsolute)
    );
    assert_eq!(
        resolve("HOME/x", &snap(&[]), &DEFS),
        Err(TokenError::BadTemplate)
    );
}

#[test]
fn k20_home_with_lowercase_and_trailing_separator() {
    let e = EnvSnapshot::new(Some(r"c:\users\test\"), None, &[]);
    let a = resolve("$HOME", &e, &[]).unwrap();
    assert_eq!(a.path, r"C:\users\test", "K20");
    let b = resolve("$HOME", &snap(&[]), &[]).unwrap();
    assert_eq!(dedupe_key(&a.path), dedupe_key(&b.path));
}

#[test]
fn k21_tokenize_longest_prefix_wins() {
    let e = snap(&[]);
    assert_eq!(
        tokenize(r"C:\Users\TEST\.codex\config.toml", &e, &DEFS).as_deref(),
        Some("$CODEX_HOME/config.toml"),
        "K21"
    );
    assert_eq!(
        tokenize(r"C:\Users\test\notes\a.md", &e, &DEFS).as_deref(),
        Some("$HOME/notes/a.md")
    );
    assert_eq!(
        tokenize(
            r"C:\Users\test\AppData\Roaming\Code\User\mcp.json",
            &e,
            &DEFS
        )
        .as_deref(),
        Some("$APPDATA/Code/User/mcp.json")
    );
    assert_eq!(tokenize(r"D:\other\x", &e, &DEFS), None);
    // a longer name that only shares a prefix text is not under the base
    assert_eq!(tokenize(r"C:\Users\testing\x", &e, &DEFS), None);
    // with an override the override base wins
    let o = snap(&[("CODEX_HOME", r"D:\ai\codex")]);
    assert_eq!(
        tokenize(r"D:\ai\codex\config.toml", &o, &DEFS).as_deref(),
        Some("$CODEX_HOME/config.toml")
    );
}

#[test]
fn tokenize_law_holds_up_to_case() {
    // resolve(tokenize(p)) == normalize(p), compared by dedupe key because the base spelling comes
    // from the snapshot, not from `p`
    let e = snap(&[]);
    for p in [
        r"C:\Users\TEST\.codex\config.toml",
        r"c:/users/test/a/b/c.txt",
        r"C:\Users\test\AppData\Roaming\x",
        r"C:\Users\test",
    ] {
        let t = tokenize(p, &e, &DEFS).unwrap();
        let back = resolve(&t, &e, &DEFS).unwrap().path;
        assert_eq!(
            dedupe_key(&back),
            dedupe_key(&normalize_abs(p).unwrap()),
            "{p} -> {t}"
        );
    }
}

#[test]
fn k22_shared_skills_root_is_one_source_with_three_consumers() {
    // three adapters declare the same template; the resolved dedupe key is one source (INV-36)
    let consumers = ["codex-cli", "copilot-cli", "copilot-vscode"];
    let mut by_key: std::collections::BTreeMap<String, Vec<&str>> =
        std::collections::BTreeMap::new();
    for c in consumers {
        let p = resolve("$HOME/.agents/skills", &snap(&[]), &DEFS)
            .unwrap()
            .path;
        by_key.entry(dedupe_key(&p)).or_default().push(c);
    }
    assert_eq!(by_key.len(), 1);
    assert_eq!(by_key.values().next().unwrap().len(), 3);
}

#[test]
fn k23_non_ascii_and_spaces_are_preserved() {
    let e = EnvSnapshot::new(Some(r"C:\Users\Zoë Test"), None, &[]);
    assert_eq!(
        resolve("$HOME/.codex/config.toml", &e, &DEFS).unwrap().path,
        r"C:\Users\Zoë Test\.codex\config.toml"
    );
    assert_eq!(dedupe_key("C:\\Users\\Zoë Test"), "C:\\USERS\\ZOË TEST");
    // a character whose uppercase is more than one character stays as it is
    assert_eq!(dedupe_key("ß"), "ß");
}

#[test]
fn k24_short_name_warns_and_resolves_lexically() {
    let e = EnvSnapshot::new(Some(r"C:\USERNA~1"), None, &[]);
    let r = resolve("$HOME/x", &e, &DEFS).unwrap();
    assert_eq!(r.path, r"C:\USERNA~1\x");
    assert!(
        r.short_name,
        "core must real-path this before the dedupe key is trusted"
    );
    assert!(!res("$HOME/x", &[]).unwrap().short_name);
}

#[test]
fn k25_override_and_default_are_not_merged_lexically() {
    let a = dedupe_key(&path("$CODEX_HOME/config.toml", &[("CODEX_HOME", r"C:\x")]));
    let b = dedupe_key(&path("$HOME/.codex/config.toml", &[]));
    assert_ne!(
        a, b,
        "merged only after the core's real-path step proves they are the same directory"
    );
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 10_000, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn resolve_never_panics(t in any::<String>(), v in any::<String>()) {
        let e = EnvSnapshot::new(Some(&v), Some(&v), &[("CODEX_HOME", &v)]);
        let _ = resolve(&t, &e, &DEFS);
        let _ = normalize_abs(&v);
        let _ = tokenize(&v, &e, &DEFS);
    }

    #[test]
    fn resolved_paths_are_absolute_and_free_of_dotdot(segs in prop::collection::vec("[A-Za-z0-9_.-]{0,6}", 0..5)) {
        let t = format!("$HOME/{}", segs.join("/"));
        if let Ok(r) = resolve(&t, &snap(&[]), &DEFS) {
            prop_assert!(r.path.starts_with("C:\\"));
            prop_assert!(!r.path.split('\\').any(|s| s == ".." || s == "."));
            prop_assert!(!r.path.contains("\\\\"));
        }
    }

    #[test]
    fn tokenize_law(segs in prop::collection::vec("[a-z0-9]{1,5}", 0..4), upper in any::<bool>()) {
        let e = snap(&[]);
        let tail = segs.join("\\");
        let p = format!("C:\\Users\\{}\\{tail}", if upper { "TEST" } else { "test" });
        // a random segment can be a reserved device name (`con`, `nul`, `com1`): both sides reject it
        let n = normalize_abs(&p);
        prop_assert_eq!(n.is_err(), tokenize(&p, &e, &DEFS).is_none());
        prop_assume!(n.is_ok());
        let n = n.unwrap();
        let t = tokenize(&p, &e, &DEFS).unwrap();
        let back = resolve(&t, &e, &DEFS).unwrap().path;
        prop_assert_eq!(dedupe_key(&back), dedupe_key(&n));
    }
}
