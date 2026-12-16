//! S7 redaction adversarial suite. Run: cargo test --release --test s7_redaction -- --nocapture --test-threads=1
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic
)] // test code
use ams_core::redact::*;
use serde_json::json;

/// A unique marker value that no sink may ever print.
fn sentinel() -> String {
    format!("AMS-SENTINEL-{}", uuid::Uuid::new_v4().simple())
}

fn leaks(s: &str, sinks: &[(&str, String)]) -> Vec<String> {
    sinks
        .iter()
        .filter(|(_, t)| t.contains(s))
        .map(|(n, _)| n.to_string())
        .collect()
}

fn fragments_leak(s: &str, text: &str) -> bool {
    // any 12-character window of the secret appearing in the output
    s.as_bytes()
        .windows(12)
        .any(|w| text.contains(std::str::from_utf8(w).unwrap()))
}

#[test]
fn s7_position_classified_cases() {
    let r = Redactor::new();
    let s = sentinel();
    let mut total_sink_checks = 0;
    let mut all_leaks: Vec<String> = vec![];

    // 1 nested JSON
    let doc = json!({"servers":{"a":{"env":{"API_KEY": s},"headers":{"Authorization": format!("Bearer {s}")},"command":"node","args":["x"]}}});
    let red_json = r.redact_json(&doc);
    let rows: Vec<String> = red_json
        .pointer("/servers/a")
        .unwrap()
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| ViewModelRow::new(&r.redact_text(&format!("{k}: {v}"))).label)
        .collect();
    let raw_view = r.redact_json_text(&doc);
    let log_field = render_fields(&[SafeField::Text("doc", raw_view.clone())]);
    let diag = serde_json::to_string(&json!({"report": red_json})).unwrap();
    let sinks = vec![
        ("view model rows", rows.join("\n")),
        ("raw view text", raw_view.to_string()),
        ("log field", log_field),
        ("diagnostics JSON", diag),
    ];
    total_sink_checks += sinks.len();
    let l = leaks(&s, &sinks);
    println!(
        "RESULT S7.1 nested JSON (env.API_KEY, headers.Authorization): sinks checked={}, sentinel found in={l:?}; non-secret fields kept (command=node): {}",
        sinks.len(),
        raw_view.as_str().contains("node")
    );
    all_leaks.extend(l);

    // 2 command arguments
    let args: Vec<String> = vec![
        "run".into(),
        format!("--token={s}"),
        "--token".into(),
        s.clone(),
        "--api-key".into(),
        s.clone(),
        "--name".into(),
        "demo".into(),
    ];
    let red_args = r.redact_args(&args);
    let rendered = red_args
        .iter()
        .map(|a| a.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let log = render_fields(&[
        SafeField::Text("args", RedactedText::code("n/a")),
        SafeField::Num("count", red_args.len() as i64),
    ]);
    let err_from_redacted = format!("failed to run node {rendered}");
    let sinks = vec![
        ("argument list renderer", rendered.clone()),
        ("log field", log),
        ("error text (built from redacted args)", err_from_redacted),
    ];
    total_sink_checks += sinks.len();
    let l = leaks(&s, &sinks);
    println!(
        "RESULT S7.2 arguments `--token=<s>`, `--token <s>`, `--api-key <s>`: renderer output = {rendered:?}; sentinel found in={l:?}"
    );
    all_leaks.extend(l);
    // pattern-only: the same arguments joined into free text before redaction
    let joined = format!("failed to run node {}", args.join(" "));
    let pat = r.redact_text(&joined);
    println!(
        "RESULT S7.2b PATTERN-ONLY MISS CHECK: raw join of the arguments passed through redact_text: sentinel present in output = {} (the `--token=<s>` form is caught by the key=value pattern, the `--token <s>` and `--api-key <s>` forms are not)",
        pat.as_str().contains(&s)
    );

    // 3 URL
    let url = format!("https://user:{s}@host/path?x=1");
    let url_q = format!("https://host/path?x=1&access_token={s}");
    let (a, b) = (r.redact_url(&url), r.redact_url(&url_q));
    let sinks = vec![
        ("URL renderer (user-info)", a.to_string()),
        ("URL renderer (query token)", b.to_string()),
    ];
    total_sink_checks += sinks.len();
    let l = leaks(&s, &sinks);
    println!(
        "RESULT S7.3 URL user-info and query token: {:?} and {:?}; sentinel found in={l:?}",
        a.as_str(),
        b.as_str()
    );
    all_leaks.extend(l);

    // 7 clipboard and accessible name
    let clip = ClipboardPayload::build(&r.redact_json_text(&doc));
    let acc = accessible_name(&r.redact_text(&format!("token: {s}")), "row");
    let sinks = vec![("clipboard payload", clip.0), ("accessible name", acc)];
    total_sink_checks += sinks.len();
    let l = leaks(&s, &sinks);
    println!(
        "RESULT S7.7 clipboard payload builder and accessible-name builder (strings only): sentinel found in={l:?}"
    );
    all_leaks.extend(l);

    // 6 error text via mapping
    let e = std::io::Error::other(format!(
        "read failed for C:\\Users\\{s}\\cfg with token={s}"
    ));
    let code = map_io_error(&e).as_code();
    let sinks = vec![("error-to-code mapping", code.to_string())];
    total_sink_checks += 1;
    let l = leaks(&s, &sinks);
    let via_text = r.redact_text(&e.to_string());
    println!(
        "RESULT S7.6 fake I/O error with the secret in a path and in token=: mapped code = {code}; sentinel found in={l:?}; for contrast, the error text passed through redact_text still contains the sentinel from the path part = {}",
        via_text.as_str().contains(&s)
    );
    all_leaks.extend(l);

    println!(
        "RESULT S7.pass position-classified cases: {total_sink_checks} sink outputs checked, sentinel bytes found in {} of them",
        all_leaks.len()
    );
    assert!(all_leaks.is_empty());
}

#[test]
fn s7_expected_misses_and_edge_cases() {
    let r = Redactor::new();
    let s = sentinel();
    // 4 secret split across two lines
    let half = s.len() / 2;
    let two_lines = format!("token: {}\n    {}", &s[..half], &s[half..]);
    let direct = r.redact_text(&two_lines);
    let joined = r.redact_lines_joined(&two_lines);
    println!(
        "RESULT S7.4a secret split over two lines, direct pattern scan: tail fragment leaks={}, whole sentinel present={}",
        fragments_leak(&s, direct.as_str()),
        direct.as_str().contains(&s)
    );
    println!(
        "RESULT S7.4b same text scanned on the joined lines: fragments leak={}, whole sentinel present={} (joined scan output: {:?})",
        fragments_leak(&s, joined.as_str()),
        joined.as_str().contains(&s),
        joined.as_str()
    );
    let items: Vec<String> = vec![
        "--token".into(),
        s[..half].to_string(),
        s[half..].to_string(),
    ];
    let red = r.redact_args(&items);
    let out = red.iter().map(|x| x.as_str()).collect::<Vec<_>>().join(" ");
    println!(
        "RESULT S7.4c secret split over two array items after `--token`: output {out:?}; tail fragment leaks={} (EXPECTED FALSE NEGATIVE: position rule hides one following item only)",
        fragments_leak(&s, &out)
    );
    // 5 lookalikes and zero-width
    let cyr = json!({"\u{410}uthorization": s});
    let o = r.redact_json_text(&cyr);
    println!(
        "RESULT S7.5a key with a Cyrillic capital A (U+0410) in `Authorization`: sentinel present in redacted JSON = {} (EXPECTED FALSE NEGATIVE: no confusables table)",
        o.as_str().contains(&s)
    );
    let zw = json!({"api\u{200B}_key": s});
    let o = r.redact_json_text(&zw);
    println!(
        "RESULT S7.5b key `api<ZWSP>_key` (zero-width space inside the key): sentinel present = {} (key normalization strips U+200B..U+200D, U+2060, U+FEFF)",
        o.as_str().contains(&s)
    );
    let zwv = json!({"token": format!("{}\u{200B}{}", &s[..8], &s[8..])});
    let o = r.redact_json_text(&zwv);
    println!(
        "RESULT S7.5c sensitive key with a zero-width space inside the VALUE: any 8-byte fragment of the value present = {}",
        s.as_bytes()
            .windows(8)
            .any(|w| o.as_str().contains(std::str::from_utf8(w).unwrap()))
    );
    let free = format!("note: the value is {s}");
    let o = r.redact_text(&free);
    println!(
        "RESULT S7.5d bare secret in free text with no key and no known prefix: sentinel present = {} (EXPECTED FALSE NEGATIVE: pattern engine needs a position or a known shape)",
        o.as_str().contains(&s)
    );
    let o = r.redact_text(&format!("cfg ghp_{} end", "A1b2C3d4E5f6G7h8I9j0"));
    println!(
        "RESULT S7.5e well-known token prefix `ghp_` in free text: redacted = {}",
        !o.as_str().contains("A1b2C3d4")
    );
    let o = r.redact_text(
        "-----BEGIN PRIVATE KEY-----\nMIIBVQIBADANBgkqhkiG9w0BAQEFAASC\n-----END PRIVATE KEY-----",
    );
    println!(
        "RESULT S7.5f private key block: redacted = {}",
        !o.as_str().contains("MIIBVQ")
    );
    let o = r.redact_text("Authorization: Basic dXNlcjpwYXNzd29yZA==");
    println!("RESULT S7.5g `Basic` credentials: output {:?}", o.as_str());
    // behaviours of the types
    let st = SensitiveText::new(s.clone());
    let dbg = format!("{st:?} {st}");
    println!(
        "RESULT S7.8 format!(\"{{:?}} {{}}\", SensitiveText) prints: {dbg:?}; contains sentinel = {}; reveal needs a RevealGrant: {}",
        dbg.contains(&s),
        st.reveal(&RevealGrant::user_action()) == s
    );
    assert!(!dbg.contains(&s));
}

#[test]
fn s7_compile_fail() {
    let t = trybuild::TestCases::new();
    t.compile_fail("tests/ui_s7/*.rs");
}
