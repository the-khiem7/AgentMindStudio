//! SPK-6 proofs P6-9 and P6-10: endpoint fingerprint cases F1 to F35, the four SHA-256 vectors,
//! and the property tests (proptest, 10 000 cases each).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;

use ams_adapter_api::tokens::EnvSnapshot;
use ams_contract_tests::fingerprint::*;
use proptest::prelude::*;

fn env() -> EnvSnapshot {
    EnvSnapshot::new(
        Some(r"C:\Users\test"),
        Some(r"C:\Users\test\AppData\Roaming"),
        &[],
    )
}

fn r(u: &str) -> Fingerprint {
    fingerprint_remote(u).unwrap()
}
fn l(c: &str, a: &[&str]) -> Fingerprint {
    fingerprint_local(c, a, &env(), &[]).unwrap()
}

#[test]
fn f1_to_f18_remote() {
    let f1 = r("https://Example.INVALID/mcp");
    assert_eq!(f1.canonical, r#"["remote","https://example.invalid/mcp"]"#);
    assert_eq!(f1.quality, Quality::Normalized);
    assert_eq!(r("https://example.invalid:443/mcp"), f1, "F2");
    let f3 = r("http://example.invalid:80/mcp");
    assert_eq!(
        f3.canonical, r#"["remote","http://example.invalid/mcp"]"#,
        "F3"
    );
    assert_ne!(f3.hash, f1.hash);
    assert_eq!(
        r("https://example.invalid").canonical,
        r#"["remote","https://example.invalid/"]"#,
        "F4"
    );
    assert_eq!(
        r("https://example.invalid/").canonical,
        r#"["remote","https://example.invalid/"]"#,
        "F4"
    );
    assert_ne!(r("https://example.invalid/mcp/").hash, f1.hash, "F5");
    assert_eq!(
        r("https://example.invalid/a/./b/%2e%2e/c").canonical,
        r#"["remote","https://example.invalid/a/c"]"#,
        "F6"
    );
    assert_eq!(
        r("https://example.invalid/%7Euser/%2f").canonical,
        r#"["remote","https://example.invalid/~user/%2F"]"#,
        "F7"
    );
    let f8 = r("https://user:pw@example.invalid/mcp");
    assert_eq!(f8.canonical, f1.canonical, "F8");
    assert!(f8.credential_in_url);
    assert!(!f1.credential_in_url);
    assert_eq!(
        r("https://example.invalid/mcp?b=2&a=1&token=XYZ").canonical,
        r#"["remote","https://example.invalid/mcp?a=1&b=2"]"#,
        "F9"
    );
    assert_eq!(
        r("https://example.invalid/mcp?token=XYZ").canonical,
        f1.canonical,
        "F10"
    );
    assert_eq!(
        r("https://example.invalid/mcp#frag").canonical,
        f1.canonical,
        "F11"
    );
    assert_eq!(
        r("https://bücher.invalid/mcp").canonical,
        r#"["remote","https://xn--bcher-kva.invalid/mcp"]"#,
        "F12"
    );
    assert_eq!(
        r("https://[2001:DB8::1]:8443/mcp").canonical,
        r#"["remote","https://[2001:db8::1]:8443/mcp"]"#,
        "F13"
    );
    let f14 = r("https://${MCP_HOST}/mcp");
    assert_eq!(
        (f14.canonical.as_str(), f14.quality),
        (
            r#"["remote-t","https://${MCP_HOST}/mcp"]"#,
            Quality::Templated
        ),
        "F14"
    );
    let f15 = r("not a url");
    assert_eq!(
        (f15.canonical.as_str(), f15.quality),
        (r#"["remote-raw","not a url"]"#, Quality::Raw),
        "F15"
    );
    assert_ne!(
        r("http://localhost:3000/mcp").hash,
        r("http://127.0.0.1:3000/mcp").hash,
        "F16"
    );
    assert_eq!(r("HTTPS://EXAMPLE.invalid/mcp"), f1, "F17");
    assert_eq!(
        fingerprint_remote(""),
        Err(Unfingerprintable::EmptyEndpoint),
        "F18"
    );
    assert_eq!(
        fingerprint_remote("   \t"),
        Err(Unfingerprintable::EmptyEndpoint),
        "F18"
    );
}

#[test]
fn what_the_url_crate_does_before_r7() {
    // P6-9 step 2: record the raw output of `url` for F7, F12, F13 so the dependence on R7 is documented
    for u in [
        "https://example.invalid/%7Euser/%2f",
        "https://bücher.invalid/mcp",
        "https://[2001:DB8::1]:8443/mcp",
        "https://example.invalid/a/./b/%2e%2e/c",
        "https://example.invalid:443/x",
        "https://example.invalid",
    ] {
        let p = url::Url::parse(u).unwrap();
        println!(
            "url crate: {u} -> {} | host {:?} path {:?} port {:?}",
            p.as_str(),
            p.host_str(),
            p.path(),
            p.port()
        );
    }
    let p = url::Url::parse("https://example.invalid/%7Euser/%2f").unwrap();
    assert_eq!(
        p.path(),
        "/%7Euser/%2f",
        "url leaves percent escapes as written, so R7 is needed"
    );
}

#[test]
fn f19_to_f35_local() {
    let f19 = l("npx", &["-y", "@example/docs-mcp"]);
    assert_eq!(
        f19.canonical, r#"["local","npx",["@example/docs-mcp"]]"#,
        "F19"
    );
    assert_eq!(l("npx.cmd", &["-y", "@example/docs-mcp"]), f19, "F20");
    assert_eq!(l("NPX.CMD", &["-y", "@example/docs-mcp"]), f19, "F20");
    assert_eq!(
        l("cmd", &["/c", "npx", "-y", "@example/docs-mcp"]),
        f19,
        "F21"
    );
    assert_eq!(
        l(
            "cmd.exe",
            &["/d", "/s", "/c", "npx", "-y", "@example/docs-mcp"]
        ),
        f19,
        "F21 flags"
    );
    assert_eq!(l("npx", &["-y", "@example/docs-mcp@1.2.3"]), f19, "F22");
    assert_eq!(l("npx", &["-y", "@example/docs-mcp@latest"]), f19, "F22");
    assert_eq!(
        l(
            "npx",
            &["--yes", "@example/docs-mcp", "--root", r"C:\Work\Docs"]
        )
        .canonical,
        r#"["local","npx",["@example/docs-mcp","--root","c:/work/docs"]]"#,
        "F23"
    );
    assert_eq!(
        l(
            "npx",
            &[
                "--yes",
                "@example/docs-mcp",
                "--root",
                r"C:\Users\test\Docs"
            ]
        )
        .canonical,
        r#"["local","npx",["@example/docs-mcp","--root","$HOME/docs"]]"#,
        "F24"
    );
    assert_eq!(
        l("uvx", &["example-docs-mcp==1.2"]).canonical,
        r#"["local","uvx",["example-docs-mcp"]]"#,
        "F25"
    );
    assert_eq!(
        l("node", &[r"C:\Tools\srv\index.js"]).canonical,
        r#"["local","node",["c:/tools/srv/index.js"]]"#,
        "F26"
    );
    assert_eq!(
        l(r"C:\Tools\srv.exe", &[]).canonical,
        r#"["local","c:/tools/srv",[]]"#,
        "F27"
    );
    assert_eq!(
        l("npx", &["-y", "pkg", "--token", "abc"]).canonical,
        r#"["local","npx",["pkg"]]"#,
        "F28"
    );
    assert_eq!(
        l("npx", &["-y", "pkg", "--token=abc"]).canonical,
        r#"["local","npx",["pkg"]]"#,
        "F28"
    );
    assert_eq!(
        l(
            "npx",
            &[
                "-y",
                "mcp-remote",
                "https://Example.INVALID:443/mcp?token=x"
            ]
        )
        .canonical,
        r#"["local","npx",["mcp-remote","https://example.invalid/mcp"]]"#,
        "F29"
    );
    assert_eq!(
        l(
            "docker",
            &["run", "-i", "--rm", "-e", "API_KEY", "example/mcp:1.0"]
        )
        .canonical,
        r#"["local","docker",["run","example/mcp"]]"#,
        "F30"
    );
    assert_ne!(
        l("npx", &["-y", "@example/other-mcp"]).hash,
        f19.hash,
        "F31"
    );
    assert_ne!(
        l("npx", &["-y", "@example/docs-mcp", "--readonly"]).hash,
        f19.hash,
        "F32"
    );
    // F33: environment values are not an input of the function at all (signature check)
    let a = fingerprint_local(
        "npx",
        &["-y", "@example/docs-mcp"],
        &EnvSnapshot::new(Some(r"C:\Users\test"), None, &[("API_KEY", "one")]),
        &[],
    )
    .unwrap();
    let b = fingerprint_local(
        "npx",
        &["-y", "@example/docs-mcp"],
        &EnvSnapshot::new(Some(r"C:\Users\test"), None, &[("API_KEY", "two")]),
        &[],
    )
    .unwrap();
    assert_eq!(a, b, "F33");
    // F34: the name is not an input either; F35: same name, different endpoints
    assert_eq!(f19, l("npx", &["-y", "@example/docs-mcp"]), "F34");
    assert_ne!(
        r("https://example.invalid/mcp").hash,
        r("https://example.invalid/mcp/").hash,
        "F35"
    );
    assert_eq!(
        fingerprint_local("  ", &[], &env(), &[]),
        Err(Unfingerprintable::NoCommand)
    );
    assert_eq!(
        fingerprint_local("cmd", &["/c"], &env(), &[])
            .unwrap()
            .canonical,
        r#"["local","cmd",["/c"]]"#,
        "a bare `cmd /c` is not unwrapped"
    );
}

#[test]
fn sha256_vectors_match_the_hand_computed_ones() {
    // the four vectors of the fingerprint document, section 2.6, computed with the .NET SHA256 class
    let cases = [
        (
            r#"["remote","https://example.invalid/mcp"]"#,
            "795b43c551cce13868afa601c1df586c7a8357bd5dc5f553b99fbcbc552eb798",
        ),
        (
            r#"["local","npx",["@example/docs-mcp"]]"#,
            "d49b91645534d353a3b7287cb0e172339d7d551ea978a9ca1efea4758fc4131d",
        ),
        (
            r#"["remote-t","https://${MCP_HOST}/mcp"]"#,
            "683a05e152e9afa18c76bce06eef2724298602bb4cc4cc948824859781d6a051",
        ),
        (
            r#"["local","docker",["run","example/mcp"]]"#,
            "9b0286a01f370273287b95eca52910e494bdaa1625a1e05b9733cf7fc0622933",
        ),
    ];
    for (canon, want) in cases {
        let got: String = hash_canonical(canon)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        println!("vector {canon} -> {got}");
        assert_eq!(got, want, "{canon}");
    }
    // and through the full pipeline
    assert_eq!(r("https://example.invalid/mcp").hash_hex(), cases[0].1);
    assert_eq!(
        l("npx", &["-y", "@example/docs-mcp"]).hash_hex(),
        cases[1].1
    );
    assert_eq!(r("https://${MCP_HOST}/mcp").hash_hex(), cases[2].1);
    assert_eq!(
        l(
            "docker",
            &["run", "-i", "--rm", "-e", "API_KEY", "example/mcp:1.0"]
        )
        .hash_hex(),
        cases[3].1
    );
}

#[test]
fn canonical_json_escaping() {
    let f = r("not\ta url");
    println!("raw with control char: {}", f.canonical);
    assert!(f.canonical.contains("\\u0009"));
    let g = l("tool", &["a\"b", "c\\d"]);
    assert_eq!(g.canonical, r#"["local","tool",["a\"b","c\\d"]]"#);
    // NUL makes the endpoint Raw
    assert_eq!(
        fingerprint_remote("https://x.invalid/\0").unwrap().quality,
        Quality::Raw
    );
}

#[test]
fn nfc_removes_composed_decomposed_splits() {
    let composed = "https://example.invalid/caf\u{e9}";
    let decomposed = "https://example.invalid/cafe\u{301}";
    assert_ne!(composed, decomposed);
    assert_eq!(r(composed).hash, r(decomposed).hash);
}

#[test]
fn placeholder_detection_does_not_catch_percent_escapes() {
    for u in [
        "https://x.invalid/%e2%82%ac/mcp",
        "https://x.invalid/%7Euser/%2f",
        "https://x.invalid/a%20b%20c",
    ] {
        assert_eq!(r(u).quality, Quality::Normalized, "{u}");
    }
    for u in [
        "https://x.invalid/%HOST%/mcp",
        "https://x.invalid/{env:HOST}",
        "https://x.invalid/{{host}}",
        "https://$HOST/mcp",
    ] {
        assert_eq!(r(u).quality, Quality::Templated, "{u}");
    }
}

// ---- property tests (10 000 cases each) --------------------------------------------------------

fn host() -> impl Strategy<Value = String> {
    "[a-z]{1,8}(\\.[a-z]{1,8}){0,2}"
}
fn seg() -> impl Strategy<Value = String> {
    "[a-zA-Z0-9_-]{1,6}"
}
fn pair() -> impl Strategy<Value = (String, String)> {
    ("[a-z]{1,5}", "[a-z0-9]{0,4}")
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 10_000, failure_persistence: None, ..ProptestConfig::default() })]

    /// canonical(parse(canonical)) == canonical for the Normalized URL form.
    #[test]
    fn idempotent(h in host(), segs in prop::collection::vec(seg(), 0..4), q in prop::collection::vec(pair(), 0..4), https in any::<bool>()) {
        let u = format!("{}://{}/{}{}", if https { "https" } else { "http" }, h, segs.join("/"),
            if q.is_empty() { String::new() } else { format!("?{}", q.iter().map(|(a, b)| format!("{a}={b}")).collect::<Vec<_>>().join("&")) });
        let f = fingerprint_remote(&u).unwrap();
        prop_assume!(f.quality == Quality::Normalized);
        // the URL inside the canonical array
        let inner = f.canonical.trim_start_matches("[\"remote\",\"").trim_end_matches("\"]").to_owned();
        let g = fingerprint_remote(&inner).unwrap();
        prop_assert_eq!(g.canonical, f.canonical);
    }

    /// Query pair order never changes the fingerprint.
    #[test]
    fn query_order_independent(h in host(), q in prop::collection::vec(pair(), 1..5), rot in 0usize..5) {
        let build = |v: &[(String, String)]| format!("https://{h}/p?{}", v.iter().map(|(a, b)| format!("{a}={b}")).collect::<Vec<_>>().join("&"));
        let mut r2 = q.clone();
        let k = rot % r2.len();
        r2.rotate_left(k);
        prop_assert_eq!(fingerprint_remote(&build(&q)).unwrap().hash, fingerprint_remote(&build(&r2)).unwrap().hash);
    }

    /// Adding any CRED_PARAMS entry never changes the hash.
    #[test]
    fn credential_params_never_change_the_hash(h in host(), q in prop::collection::vec(pair(), 0..3), idx in 0usize..11, v in "[a-z0-9]{0,6}", upper in any::<bool>()) {
        let base = format!("https://{h}/p{}", if q.is_empty() { String::new() } else { format!("?{}", q.iter().map(|(a, b)| format!("{a}={b}")).collect::<Vec<_>>().join("&")) });
        let name = if upper { CRED_PARAMS[idx % CRED_PARAMS.len()].to_uppercase() } else { CRED_PARAMS[idx % CRED_PARAMS.len()].to_owned() };
        prop_assume!(!q.iter().any(|(a, _)| CRED_PARAMS.contains(&a.as_str())));
        let with = format!("{base}{}{name}={v}", if q.is_empty() { "?" } else { "&" });
        prop_assert_eq!(fingerprint_remote(&base).unwrap().hash, fingerprint_remote(&with).unwrap().hash);
    }

    /// Adding any CRED_FLAGS entry with a value never changes the local hash.
    #[test]
    fn credential_flags_never_change_the_hash(pkg in "[a-z]{1,8}", idx in 0usize..9, v in "[a-z0-9]{1,6}", eq in any::<bool>()) {
        let flag = CRED_FLAGS[idx % CRED_FLAGS.len()];
        let base = fingerprint_local("npx", &["-y", &pkg], &env(), &[]).unwrap();
        let with = if eq { fingerprint_local("npx", &["-y", &pkg, &format!("{flag}={v}")], &env(), &[]) } else { fingerprint_local("npx", &["-y", &pkg, flag, &v], &env(), &[]) }.unwrap();
        prop_assert_eq!(base.hash, with.hash);
    }

    /// The functions never panic on arbitrary UTF-8.
    #[test]
    fn never_panics(s in any::<String>(), a in prop::collection::vec(any::<String>(), 0..4)) {
        let _ = fingerprint_remote(&s);
        let refs: Vec<&str> = a.iter().map(String::as_str).collect();
        let _ = fingerprint_local(&s, &refs, &env(), &[]);
    }

    /// Normalization is stable under case changes of scheme and host.
    #[test]
    fn scheme_and_host_case_is_ignored(h in host(), p in seg()) {
        let a = fingerprint_remote(&format!("https://{h}/{p}")).unwrap();
        let b = fingerprint_remote(&format!("HTTPS://{}/{p}", h.to_uppercase())).unwrap();
        prop_assert_eq!(a.hash, b.hash);
    }
}
