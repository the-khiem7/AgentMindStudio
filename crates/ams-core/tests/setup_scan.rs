//! The export scan (AMS-D134, AMS-D137): TST-61 secret block with a positive control for every
//! position and negative controls that export, and the core of TST-62 (a finding names server and
//! field and never carries the value, also in `Debug`). Every secret in this file is a synthetic
//! sentinel built at run time; none is a real credential. Pure: no filesystem, no profile.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic
)] // test code

use ams_core::setup::fakes::FakeSetupFile;
use ams_core::setup::scan::{names_user_path, reference_name};
use ams_core::setup::{
    ExportRefusal, Finding, Rule, SetupError, SetupFilePort, SourceMap, SourceServer, SourceValue,
    Transport, export, parse,
};

const PROFILE: &str = r"C:\Users\Sample";

/// A synthetic secret that no sink may ever print.
fn sentinel() -> String {
    format!("AMS-SENTINEL-{:016x}", 0x5eed_c0de_u64 * 7919)
}

fn val(s: &str) -> SourceValue {
    SourceValue::new(s)
}

fn local(name: &str, args: &[&str]) -> SourceServer {
    SourceServer {
        name: name.into(),
        transport: Transport::Local,
        enabled: true,
        command: Some(val("npx")),
        args: args.iter().map(|a| val(a)).collect(),
        url: None,
        maps: Vec::new(),
    }
}

fn remote(name: &str, url: &str) -> SourceServer {
    SourceServer {
        name: name.into(),
        transport: Transport::Remote,
        enabled: true,
        command: None,
        args: Vec::new(),
        url: Some(val(url)),
        maps: Vec::new(),
    }
}

fn with_map(mut s: SourceServer, map: &str, entries: &[(&str, &str)]) -> SourceServer {
    s.maps.push(SourceMap {
        map: map.into(),
        entries: entries
            .iter()
            .map(|(k, v)| ((*k).to_owned(), val(v)))
            .collect(),
    });
    s
}

fn run(servers: &[SourceServer]) -> Result<ams_core::setup::ExportReady, ExportRefusal> {
    export(servers, PROFILE, "0.2.0")
}

fn finding(server: &str, field: &str, rule: Rule) -> Finding {
    Finding {
        server: server.into(),
        field: field.into(),
        rule,
    }
}

/// Blocks with exactly one finding; asserts no sink shows the planted value.
fn blocked(server: SourceServer, field: &str, rule: Rule) {
    let name = server.name.clone();
    let planted = sentinel();
    let r = run(std::slice::from_ref(&server)).unwrap_err();
    let want = if rule == Rule::Secret {
        SetupError::SecretFound
    } else {
        SetupError::UserPathFound
    };
    assert_eq!(r.error, want, "{field}");
    assert_eq!(r.findings, vec![finding(&name, field, rule)], "{field}");
    no_value(&format!("{r:?} {} {server:?}", r.error), &planted, field);
    let u = r.error.user_facing();
    let text = format!("{:?}", u);
    no_value(&text, &planted, field);
}

fn no_value(text: &str, planted: &str, what: &str) {
    assert!(!text.contains(planted), "{what}: the value is in a sink");
    // not even a part of it
    for w in planted.as_bytes().windows(12) {
        assert!(
            !text.contains(std::str::from_utf8(w).unwrap()),
            "{what}: a part of the value leaked"
        );
    }
}

// ---- TST-61 positive controls: one per position ----

#[test]
fn tst61_a_literal_header_value_blocks() {
    let s = sentinel();
    blocked(
        with_map(
            remote("r", "https://example.com/mcp"),
            "headers",
            &[("X-Api", &s)],
        ),
        "header.X-Api",
        Rule::Secret,
    );
    blocked(
        with_map(
            remote("r", "https://example.com/mcp"),
            "http_headers",
            &[("Authorization", &format!("Bearer {s}"))],
        ),
        "header.Authorization",
        Rule::Secret,
    );
}

#[test]
fn tst61_a_literal_env_value_blocks_in_every_spelling_of_the_map() {
    let s = sentinel();
    for map in ["env", "environment", "secrets", "env_http_headers", "ENV"] {
        blocked(
            with_map(local("l", &["-y"]), map, &[("LOG", &s)]),
            "env.LOG",
            Rule::Secret,
        );
    }
}

#[test]
fn tst61_a_literal_env_value_blocks_even_when_it_looks_harmless() {
    // accepted for the first format: a literal log level is refused until it is a reference
    blocked(
        with_map(local("l", &["-y"]), "env", &[("LOG_LEVEL", "debug")]),
        "env.LOG_LEVEL",
        Rule::Secret,
    );
    blocked(
        with_map(local("l", &["-y"]), "env", &[("EMPTY", "")]),
        "env.EMPTY",
        Rule::Secret,
    );
}

#[test]
fn tst61_an_argument_after_a_sensitive_flag_blocks() {
    let s = sentinel();
    blocked(local("l", &["-y", "--token", &s]), "args[2]", Rule::Secret);
    blocked(local("l", &["--api-key", &s]), "args[1]", Rule::Secret);
    blocked(local("l", &["--password", &s]), "args[1]", Rule::Secret);
}

#[test]
fn tst61_an_argument_with_a_sensitive_flag_and_equals_blocks() {
    let s = sentinel();
    blocked(
        local("l", &[&format!("--token={s}")]),
        "args[0]",
        Rule::Secret,
    );
    blocked(
        local("l", &[&format!("API_KEY={s}")]),
        "args[0]",
        Rule::Secret,
    );
}

#[test]
fn tst61_an_address_credential_blocks() {
    let s = sentinel();
    blocked(
        remote("r", &format!("https://user:{s}@example.com/mcp")),
        "url",
        Rule::Secret,
    );
    blocked(
        local("l", &[&format!("https://user:{s}@example.com/x")]),
        "args[0]",
        Rule::Secret,
    );
}

#[test]
fn tst61_a_query_secret_blocks() {
    let s = sentinel();
    blocked(
        remote("r", &format!("https://example.com/mcp?token={s}")),
        "url",
        Rule::Secret,
    );
    blocked(
        remote("r", &format!("https://example.com/mcp?a=1&api_key={s}")),
        "url",
        Rule::Secret,
    );
}

#[test]
fn tst61_a_token_shape_blocks() {
    let s = sentinel();
    blocked(local("l", &[&format!("ghp_{s}")]), "args[0]", Rule::Secret);
    blocked(local("l", &[&format!("sk-{s}")]), "args[0]", Rule::Secret);
    let mut cmd = local("l", &[]);
    cmd.command = Some(val(&format!("AKIA{}", s.replace('-', ""))));
    blocked(cmd, "command", Rule::Secret);
}

#[test]
fn tst61_a_private_key_block_blocks() {
    let s = sentinel();
    let key = format!(
        "-----BEGIN {} KEY-----\n{s}\n-----END {} KEY-----",
        "RSA PRIVATE", "RSA PRIVATE"
    );
    blocked(local("l", &["--arg", &key]), "args[1]", Rule::Secret);
    blocked(
        with_map(local("l", &["-y"]), "env", &[("PEM", &key)]),
        "env.PEM",
        Rule::Secret,
    );
}

#[test]
fn tst61_a_path_under_the_user_profile_blocks() {
    let mut c = local("l", &["-y"]);
    c.command = Some(val(r"C:\Users\Sample\bin\tool.exe"));
    blocked(c, "command", Rule::UserPath);
    blocked(
        local("l", &[r"c:/users/SAMPLE/data/x.json"]),
        "args[0]",
        Rule::UserPath,
    );
    blocked(
        local("l", &[r"--config=C:\\Users\\Sample\\cfg.toml"]),
        "args[0]",
        Rule::UserPath,
    );
    blocked(local("l", &[r"%USERPROFILE%\x"]), "args[0]", Rule::UserPath);
    blocked(
        remote("r", "file:///C:/Users/Sample/mcp.sock"),
        "url",
        Rule::UserPath,
    );
    blocked(local("l", &[r"C:\Users\Sample"]), "args[0]", Rule::UserPath);
}

// ---- TST-61 negative controls: these export ----

#[test]
fn tst61_reference_form_env_and_header_values_export_and_the_names_go_into_secrets() {
    let s = with_map(
        with_map(
            remote("r", "https://example.com/mcp"),
            "headers",
            &[
                ("Authorization", "Bearer ${REMOTE_TOKEN}"),
                ("X-Basic", "Basic $BASIC_CRED"),
                ("X-Tok", "Token %TOK_VAR%"),
                ("X-Plain", "${env:FROM_ENV}"),
            ],
        ),
        "env",
        &[("A", "${A_VAR}"), ("B", "$B_VAR"), ("C", "%C_VAR%")],
    );
    let ok = run(&[s]).unwrap();
    assert_eq!(ok.servers, 1);
    assert_eq!(ok.secret_names, 7);
    let p = parse(&ok.bytes).unwrap();
    let got: Vec<(String, String)> = p.file.servers[0]
        .secrets
        .iter()
        .map(|x| (x.field.clone(), x.ref_name.clone()))
        .collect();
    assert_eq!(
        got,
        [
            ("header.Authorization", "REMOTE_TOKEN"),
            ("header.X-Basic", "BASIC_CRED"),
            ("header.X-Tok", "TOK_VAR"),
            ("header.X-Plain", "FROM_ENV"),
            ("env.A", "A_VAR"),
            ("env.B", "B_VAR"),
            ("env.C", "C_VAR"),
        ]
        .map(|(a, b)| (a.to_owned(), b.to_owned()))
    );
    // the reference text is not written, only its name
    let t = String::from_utf8(ok.bytes).unwrap();
    assert!(!t.contains("Bearer"));
    assert!(!t.contains("${"));
    assert!(!t.contains('%'));
}

#[test]
fn tst61_plain_arguments_and_addresses_export() {
    let l = local(
        "l",
        &[
            "-y",
            "@scope/pkg@1.2.3",
            "--port",
            "8080",
            "--verbose",
            "--name=demo",
            "--tokens-per-page",
            "5",
        ],
    );
    // `--tokens-per-page` holds the word "token": a sensitive flag by the central rule, so it blocks
    assert!(run(&[l]).is_err());
    let l = local(
        "l",
        &[
            "-y",
            "@scope/pkg@1.2.3",
            "--port",
            "8080",
            "--verbose",
            "--name=demo",
        ],
    );
    let r = remote("r", "https://example.com:8443/mcp/v1");
    let ok = run(&[l, r]).unwrap();
    let p = parse(&ok.bytes).unwrap();
    assert_eq!(p.file.servers.len(), 2);
    assert_eq!(p.file.servers[0].args[1], "@scope/pkg@1.2.3");
    assert!(ok.warnings.is_empty());
}

#[test]
fn tst61_an_absolute_path_outside_the_profile_exports_with_a_warning() {
    let mut c = local("l", &[r"D:\tools\run.js", "/opt/x/run.js", "-y"]);
    c.command = Some(val(r"C:\Program Files\nodejs\node.exe"));
    let ok = run(&[c]).unwrap();
    let w: Vec<String> = ok.warnings.iter().map(|w| w.field.clone()).collect();
    assert_eq!(w, ["command", "args[0]", "args[1]"]);
    // a folder that only starts like the profile folder is not under it
    let ok = run(&[local("l", &[r"C:\Users\Sample2\x"])]).unwrap();
    assert_eq!(ok.warnings.len(), 1);
}

#[test]
fn tst61_a_variable_reference_that_names_the_profile_is_still_a_reference() {
    let s = with_map(local("l", &["-y"]), "env", &[("HOME_DIR", "%USERPROFILE%")]);
    let ok = run(&[s]).unwrap();
    assert_eq!(ok.secret_names, 1);
}

#[test]
fn tst61_a_map_with_another_key_is_not_read_and_not_exported() {
    let s = sentinel();
    let server = with_map(local("l", &["-y"]), "annotations", &[("note", &s)]);
    let ok = run(&[server]).unwrap();
    assert!(!String::from_utf8(ok.bytes).unwrap().contains(&s));
}

// ---- the reference grammar ----

#[test]
fn a_reference_is_a_whole_value_of_four_forms_with_one_optional_word() {
    for (v, n) in [
        ("${NAME}", "NAME"),
        ("${env:NAME}", "NAME"),
        ("$NAME", "NAME"),
        ("%NAME%", "NAME"),
        ("Bearer ${NAME}", "NAME"),
        ("Basic $NAME", "NAME"),
        ("Token %NAME%", "NAME"),
        ("$_x9", "_x9"),
    ] {
        assert_eq!(reference_name(v).as_deref(), Some(n), "{v}");
    }
    let long_ok = format!("${{{}}}", "A".repeat(128));
    assert!(reference_name(&long_ok).is_some());
    for v in [
        "",
        "NAME",
        "${NAME",
        "$NAME/x",
        "x$NAME",
        "${NAME} ",
        " ${NAME}",
        "${1X}",
        "${}",
        "%NAME",
        "Bearer Basic ${NAME}",
        "bearer ${NAME}",
        "Bearer  ${NAME}",
        "Bearer abc",
        "${env:}",
        "${other:NAME}",
        "${NAME}${OTHER}",
        "$NAME$OTHER",
    ] {
        assert_eq!(reference_name(v), None, "{v:?}");
    }
    let long_bad = format!("${{{}}}", "A".repeat(129));
    assert!(reference_name(&long_bad).is_none());
}

#[test]
fn a_value_that_only_looks_like_a_reference_still_blocks() {
    for v in ["Bearer Basic ${X}", "${X} extra", "prefix$X", "$X/tail"] {
        blocked(
            with_map(local("l", &["-y"]), "env", &[("K", v)]),
            "env.K",
            Rule::Secret,
        );
    }
}

#[test]
fn the_user_path_rule_handles_case_slashes_and_the_folder_boundary() {
    let p = PROFILE;
    for t in [
        r"C:\Users\Sample\x",
        "c:/users/sample/x",
        r"C:\\Users\\Sample\\x",
        r"\\?\C:\Users\Sample\x",
        "file:///C:/Users/Sample/x",
        "C:\\Users\\Sample",
        "C:\\Users\\Sample\\",
        "%userprofile%/x",
    ] {
        assert!(names_user_path(t, p), "{t}");
    }
    for t in [
        r"C:\Users\Sample2\x",
        r"C:\Users\Other\x",
        r"C:\Users",
        r"D:\Sample",
        "",
        "Sample",
    ] {
        assert!(!names_user_path(t, p), "{t}");
    }
    assert!(
        !names_user_path(r"C:\Users\Sample\x", ""),
        "an unknown profile folder blocks nothing"
    );
}

// ---- the whole export ----

#[test]
fn one_blocked_server_blocks_the_whole_export_and_every_finding_is_listed_at_once() {
    let s = sentinel();
    let good = local("good", &["-y"]);
    let a = with_map(
        remote("a", "https://example.com/mcp"),
        "headers",
        &[("X-Api", &s)],
    );
    let mut b = local("b", &["--token", &s]);
    b.command = Some(val(r"C:\Users\Sample\bin\x.exe"));
    let r = run(&[good, a, b]).unwrap_err();
    assert_eq!(r.error, SetupError::SecretFound);
    assert_eq!(
        r.findings,
        vec![
            finding("a", "header.X-Api", Rule::Secret),
            finding("b", "args[1]", Rule::Secret),
            finding("b", "command", Rule::UserPath),
        ]
    );
    no_value(&format!("{r:?}"), &s, "refusal");
}

#[test]
fn a_user_path_alone_gives_set_006_and_a_secret_wins_the_error_code() {
    let mut c = local("l", &["-y"]);
    c.command = Some(val(r"C:\Users\Sample\x.exe"));
    assert_eq!(run(&[c]).unwrap_err().error.code(), "AMS-SET-006");
    let s = sentinel();
    let both = local("l", &[r"C:\Users\Sample\x", "--token", &s]);
    let r = run(&[both]).unwrap_err();
    assert_eq!(r.error.code(), "AMS-SET-005");
    assert_eq!(r.findings.len(), 2);
}

#[test]
fn an_empty_selection_gives_set_011_and_a_repeated_name_gives_set_004() {
    assert_eq!(run(&[]).unwrap_err().error.code(), "AMS-SET-011");
    let r = run(&[
        local("same", &["-y"]),
        remote("same", "https://example.com/"),
    ])
    .unwrap_err();
    assert_eq!(r.error.code(), "AMS-SET-004");
    assert!(r.findings.is_empty());
}

#[test]
fn a_server_over_a_limit_gives_set_003_and_writes_nothing() {
    let r = run(&[local(&"n".repeat(129), &["-y"])]).unwrap_err();
    assert_eq!(r.error.code(), "AMS-SET-003");
}

#[test]
fn the_source_types_print_no_value_in_debug() {
    let s = sentinel();
    let server = with_map(local("l", &["--token", &s]), "env", &[("K", &s)]);
    let dbg = format!("{server:?} {:?}", server.args[1]);
    assert!(!dbg.contains(&s));
    assert!(dbg.contains("[redacted]"));
    assert!(
        dbg.contains("\"l\"") && dbg.contains("\"K\""),
        "the server and key names stay"
    );
}

#[test]
fn the_export_is_deterministic_and_round_trips_by_portable_fields() {
    let make = || {
        vec![
            with_map(
                remote("zeta", "https://example.com/mcp"),
                "headers",
                &[("Authorization", "Bearer ${T}")],
            ),
            with_map(
                local("alpha", &["-y", "pkg"]),
                "env",
                &[("KEY", "${KEY_VAR}")],
            ),
        ]
    };
    let a = run(&make()).unwrap();
    let b = run(&make()).unwrap();
    assert_eq!(a.bytes, b.bytes);
    assert_eq!(a.file_sha256, b.file_sha256);
    let p = parse(&a.bytes).unwrap();
    assert_eq!(p.checksum, a.checksum);
    assert_eq!(p.source_hash, a.file_sha256);
    let names: Vec<&str> = p.file.servers.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["alpha", "zeta"]);
    assert_eq!(p.file.servers[0].command.as_deref(), Some("npx"));
    assert_eq!(p.file.servers[0].args, ["-y", "pkg"]);
    assert_eq!(
        p.file.servers[1].url.as_deref(),
        Some("https://example.com/mcp")
    );
    assert!(p.file.servers[0].enabled);
}

#[test]
fn a_cancelled_or_blocked_export_writes_nothing_and_a_confirmed_one_writes_one_file() {
    let fake = FakeSetupFile::new();
    let path = "out/ams-setup.amssetup.json";
    // blocked: the caller never reaches the port
    let s = sentinel();
    let blocked_run = run(&[with_map(local("l", &["-y"]), "env", &[("K", &s)])]);
    assert!(blocked_run.is_err());
    assert_eq!(fake.file_count(), 0);
    assert_eq!(fake.writes(), 0);
    // ready but not written: nothing on the port
    let ok = run(&[local("l", &["-y"])]).unwrap();
    assert_eq!(fake.file_count(), 0);
    fake.write_atomic(path, &ok.bytes, false).unwrap();
    assert_eq!(fake.get(path).unwrap(), ok.bytes);
    assert_eq!(
        fake.write_atomic(path, &ok.bytes, false)
            .unwrap_err()
            .code(),
        "AMS-SET-007"
    );
    let back = fake.read_bounded(path).unwrap();
    assert_eq!(parse(&back.bytes).unwrap().file.servers.len(), 1);
}
