//! The setup file format 1 (AMS-D133, AMS-D135, AMS-D137): TST-63 tamper, TST-64 truncated, TST-65
//! wrong format number, TST-66 oversized and the exact limits, the member rules, the canonical form,
//! the error catalogue and the fake port. Pure: no filesystem, no profile, no client.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic
)] // test code

use ams_core::setup::canon;
use ams_core::setup::error::ALL;
use ams_core::setup::fakes::FakeSetupFile;
use ams_core::setup::{
    MAX_ARG_BYTES, MAX_ARGS, MAX_BYTES, MAX_NAME_CHARS, MAX_SECRETS, MAX_SERVERS, MAX_URL_BYTES,
    SecretRef, SetupError, SetupFile, SetupFilePort, SetupServer, Transport, parse,
};
use serde_json::{Value, json};

fn local(name: &str) -> SetupServer {
    SetupServer {
        name: name.into(),
        transport: Transport::Local,
        enabled: true,
        command: Some("npx".into()),
        args: vec![
            "-y".into(),
            "@scope/pkg".into(),
            "--port".into(),
            "8080".into(),
        ],
        url: None,
        secrets: vec![SecretRef {
            field: "env.API_KEY".into(),
            ref_name: "MY_API_KEY".into(),
        }],
    }
}

fn remote(name: &str) -> SetupServer {
    SetupServer {
        name: name.into(),
        transport: Transport::Remote,
        enabled: false,
        command: None,
        args: Vec::new(),
        url: Some("https://example.com/mcp".into()),
        secrets: vec![SecretRef {
            field: "header.Authorization".into(),
            ref_name: "REMOTE_TOKEN".into(),
        }],
    }
}

fn sample() -> SetupFile {
    SetupFile {
        tool_version: "0.2.0".into(),
        servers: vec![remote("zeta"), local("alpha")],
    }
}

fn sample_bytes() -> Vec<u8> {
    sample().to_bytes().unwrap()
}

fn text(b: &[u8]) -> String {
    String::from_utf8(b.to_vec()).unwrap()
}

/// Recomputes the checksum of a JSON document so the checks after the checksum are reached.
fn seal(mut v: Value) -> Vec<u8> {
    v["sha256"] = json!("");
    let t = serde_json::to_string(&v).unwrap();
    let j = canon::read_json(t.as_bytes()).unwrap();
    v["sha256"] = json!(canon::checksum(&canon::canonical(&j)));
    serde_json::to_string(&v).unwrap().into_bytes()
}

fn doc() -> Value {
    serde_json::from_slice(&sample_bytes()).unwrap()
}

fn with(f: impl FnOnce(&mut Value)) -> Vec<u8> {
    let mut d = doc();
    f(&mut d);
    seal(d)
}

fn code(r: Result<ams_core::setup::ParsedSetup, SetupError>) -> &'static str {
    match r {
        Ok(_) => "OK",
        Err(e) => e.code(),
    }
}

// ---- round trip and canonical form ----

#[test]
fn a_written_file_reads_back_to_the_same_servers() {
    let p = parse(&sample_bytes()).unwrap();
    assert_eq!(p.file.tool_version, "0.2.0");
    // servers come back sorted bytewise by name
    assert_eq!(p.file.servers[0], local("alpha"));
    assert_eq!(p.file.servers[1], remote("zeta"));
    assert_eq!(p.checksum.len(), 64);
}

#[test]
fn the_file_holds_exactly_the_members_of_the_format_in_order() {
    let d = doc();
    let keys: Vec<&String> = d.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["format", "tool", "sha256", "servers"]);
    assert_eq!(d["format"], json!(1));
    assert_eq!(
        d["tool"],
        json!({"name": "AgentMindStudio", "version": "0.2.0"})
    );
}

#[test]
fn the_canonical_form_has_sorted_keys_no_whitespace_and_sorted_servers() {
    let f = SetupFile {
        tool_version: "0.2.0".into(),
        servers: vec![
            SetupServer {
                name: "b".into(),
                transport: Transport::Remote,
                enabled: true,
                command: None,
                args: Vec::new(),
                url: Some("https://h/".into()),
                secrets: Vec::new(),
            },
            SetupServer {
                name: "a".into(),
                transport: Transport::Local,
                enabled: false,
                command: Some("c".into()),
                args: vec!["z".into(), "y".into()],
                url: None,
                secrets: Vec::new(),
            },
        ],
    };
    let j = canon::read_json(&f.to_bytes().unwrap()).unwrap();
    assert_eq!(
        canon::canonical(&j),
        concat!(
            r#"{"format":1,"servers":["#,
            r#"{"args":["z","y"],"command":"c","enabled":false,"name":"a","secrets":[],"transport":"local"},"#,
            r#"{"enabled":true,"name":"b","secrets":[],"transport":"remote","url":"https://h/"}"#,
            r#"],"tool":{"name":"AgentMindStudio","version":"0.2.0"}}"#
        )
    );
}

#[test]
fn the_checksum_is_the_domain_prefixed_sha256_of_the_canonical_form() {
    use sha2::{Digest, Sha256};
    let b = sample_bytes();
    let p = parse(&b).unwrap();
    let j = canon::read_json(&b).unwrap();
    let mut h = Sha256::new();
    h.update(b"ams.setup.v1\n");
    h.update(canon::canonical(&j).as_bytes());
    let expect: String = h.finalize().iter().map(|x| format!("{x:02x}")).collect();
    assert_eq!(p.checksum, expect);
    assert_eq!(p.source_hash, canon::sha256_hex(&b));
}

#[test]
fn editor_whitespace_and_member_order_do_not_change_the_checksum() {
    let b = sample_bytes();
    let v: Value = serde_json::from_slice(&b).unwrap();
    let compact = serde_json::to_string(&v).unwrap();
    assert_eq!(
        parse(compact.as_bytes()).unwrap().checksum,
        parse(&b).unwrap().checksum
    );
    let padded = format!("\n\n  {}\n\n", text(&b));
    assert!(parse(padded.as_bytes()).is_ok());
}

#[test]
fn argument_order_is_part_of_the_checksum() {
    let b = with(|d| {
        d["servers"][0]["args"] = json!(["--port", "8080", "-y", "@scope/pkg"]);
    });
    // the sealed file is valid with the new order
    let moved = parse(&b).unwrap();
    assert_ne!(moved.checksum, parse(&sample_bytes()).unwrap().checksum);
}

// ---- TST-63 tamper ----

#[test]
fn tst63_one_changed_byte_of_content_gives_set_002() {
    let b = sample_bytes();
    assert_eq!(code(parse(&b)), "OK", "positive control");
    let t = text(&b);
    let at = t.find("@scope/pkg").unwrap();
    let mut bad = b.clone();
    bad[at + 1] = b'S';
    assert_eq!(code(parse(&bad)), "AMS-SET-002");
    // every string byte of the first server name, one at a time
    let n = t.find("\"alpha\"").unwrap() + 1;
    for i in n..n + 5 {
        let mut c = b.clone();
        c[i] = b'x';
        assert_eq!(code(parse(&c)), "AMS-SET-002", "byte {i}");
    }
}

#[test]
fn tst63_an_edited_sha256_gives_set_002() {
    let b = sample_bytes();
    let sum = parse(&b).unwrap().checksum;
    let flipped = format!(
        "{}{}",
        if sum.starts_with('0') { '1' } else { '0' },
        &sum[1..]
    );
    assert_eq!(
        code(parse(text(&b).replace(&sum, &flipped).as_bytes())),
        "AMS-SET-002"
    );
    assert_eq!(
        code(parse(
            text(&b).replace(&sum, &sum.to_uppercase()).as_bytes()
        )),
        "AMS-SET-002"
    );
    assert_eq!(
        code(parse(text(&b).replace(&sum, "not hex").as_bytes())),
        "AMS-SET-002"
    );
    let mut d = doc();
    d.as_object_mut().unwrap().remove("sha256");
    assert_eq!(
        code(parse(serde_json::to_string(&d).unwrap().as_bytes())),
        "AMS-SET-002"
    );
}

#[test]
fn tst63_a_tampered_file_yields_no_servers() {
    let mut bad = sample_bytes();
    let t = text(&bad);
    let at = t.find("https://example.com").unwrap();
    bad[at + 8] = b'X';
    assert!(parse(&bad).is_err());
}

// ---- TST-64 truncated ----

#[test]
fn tst64_a_file_cut_at_every_eighth_of_its_length_gives_set_004() {
    let b = sample_bytes();
    assert_eq!(code(parse(&b)), "OK", "positive control: the whole file");
    for i in 0..8 {
        let cut = b.len() * i / 8;
        assert_eq!(code(parse(&b[..cut])), "AMS-SET-004", "cut at {i}/8");
    }
}

#[test]
fn tst64_a_file_cut_at_any_length_never_imports() {
    let b = sample_bytes();
    for cut in 0..b.len() - 1 {
        assert!(parse(&b[..cut]).is_err(), "cut {cut}");
    }
}

// ---- TST-65 wrong format number ----

#[test]
fn tst65_a_wrong_format_number_gives_set_001_before_the_checksum() {
    assert_eq!(
        code(parse(&sample_bytes())),
        "OK",
        "positive control: format 1"
    );
    for bad in [
        json!(0),
        json!(2),
        json!("1"),
        json!(1.0),
        json!(null),
        json!(true),
        json!([1]),
    ] {
        // the checksum is stale on purpose: the number is read first
        let mut d = doc();
        d["format"] = bad.clone();
        let t = serde_json::to_string(&d).unwrap();
        assert_eq!(code(parse(t.as_bytes())), "AMS-SET-001", "{bad}");
    }
    let mut d = doc();
    d.as_object_mut().unwrap().remove("format");
    assert_eq!(
        code(parse(serde_json::to_string(&d).unwrap().as_bytes())),
        "AMS-SET-001"
    );
}

// ---- TST-66 oversized and the exact limits ----

#[test]
fn tst66_a_file_of_exactly_the_limit_passes_and_one_byte_more_does_not() {
    let b = sample_bytes();
    let mut at_limit = b.clone();
    at_limit.resize(MAX_BYTES, b' ');
    assert_eq!(at_limit.len(), 262_144);
    assert_eq!(code(parse(&at_limit)), "OK");
    let mut over = b;
    over.resize(MAX_BYTES + 1, b' ');
    assert_eq!(over.len(), 262_145);
    assert_eq!(code(parse(&over)), "AMS-SET-003");
}

#[test]
fn tst66_the_size_is_checked_before_anything_else() {
    assert_eq!(code(parse(&vec![b'x'; MAX_BYTES + 1])), "AMS-SET-003");
}

#[test]
fn tst66_the_port_hands_out_at_most_one_byte_past_the_limit() {
    let fake = FakeSetupFile::new();
    fake.put("big.amssetup.json", &vec![b'x'; 5_000_000]);
    let r = fake.read_bounded("big.amssetup.json").unwrap();
    assert_eq!(r.bytes.len(), MAX_BYTES + 1);
    assert_eq!(fake.last_read_len(), MAX_BYTES + 1);
    assert_eq!(code(parse(&r.bytes)), "AMS-SET-003");
}

fn servers_doc(n: usize) -> Value {
    let mut d = doc();
    let list: Vec<Value> = (0..n)
        .map(|i| {
            json!({"name": format!("s{i:03}"), "transport": "remote", "enabled": true,
                   "url": "https://example.com/mcp", "secrets": []})
        })
        .collect();
    d["servers"] = Value::Array(list);
    d
}

#[test]
fn tst66_sixty_four_servers_pass_and_sixty_five_give_set_003() {
    assert_eq!(MAX_SERVERS, 64);
    assert_eq!(code(parse(&seal(servers_doc(64)))), "OK");
    assert_eq!(code(parse(&seal(servers_doc(65)))), "AMS-SET-003");
}

#[test]
fn tst66_every_field_limit_passes_at_the_limit_and_fails_one_over() {
    type Setter = Box<dyn Fn(&mut Value, usize)>;
    let cases: Vec<(&str, usize, Setter)> = vec![
        (
            "name",
            MAX_NAME_CHARS,
            Box::new(|d, n| d["servers"][0]["name"] = json!("n".repeat(n))),
        ),
        (
            "args",
            MAX_ARGS,
            Box::new(|d, n| d["servers"][0]["args"] = json!(vec!["a"; n])),
        ),
        (
            "arg bytes",
            MAX_ARG_BYTES,
            Box::new(|d, n| d["servers"][0]["args"] = json!(["a".repeat(n)])),
        ),
        (
            "url",
            MAX_URL_BYTES,
            Box::new(|d, n| {
                d["servers"][1]["url"] = json!(format!("https://h/{}", "u".repeat(n - 10)))
            }),
        ),
        (
            "secrets",
            MAX_SECRETS,
            Box::new(|d, n| {
                let l: Vec<Value> = (0..n)
                    .map(|i| json!({"field": format!("env.K{i}"), "ref": format!("V{i}")}))
                    .collect();
                d["servers"][0]["secrets"] = Value::Array(l);
            }),
        ),
    ];
    for (what, limit, set) in cases {
        let mut ok = doc();
        set(&mut ok, limit);
        assert_eq!(code(parse(&seal(ok))), "OK", "{what} at the limit");
        let mut over = doc();
        set(&mut over, limit + 1);
        assert_eq!(code(parse(&seal(over))), "AMS-SET-003", "{what} one over");
    }
}

#[test]
fn tst66_nesting_beyond_six_gives_set_003() {
    let mut deep = json!("x");
    for _ in 0..7 {
        deep = json!([deep]);
    }
    let b = with(|d| d["extra"] = deep.clone());
    assert_eq!(code(parse(&b)), "AMS-SET-003");
    // the unknown member itself is refused once the depth is fine
    let b = with(|d| d["extra"] = json!(1));
    assert_eq!(code(parse(&b)), "AMS-SET-004");
}

// ---- member rules ----

#[test]
fn members_shape_and_duplicates_give_set_004() {
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("unknown top-level member", with(|d| d["extra"] = json!(1))),
        (
            "unknown server member",
            with(|d| d["servers"][0]["note"] = json!("x")),
        ),
        (
            "unknown tool member",
            with(|d| d["tool"]["host"] = json!("h")),
        ),
        (
            "unknown secret member",
            with(|d| d["servers"][0]["secrets"][0]["value"] = json!("v")),
        ),
        (
            "wrong tool name",
            with(|d| d["tool"]["name"] = json!("Other")),
        ),
        ("empty version", with(|d| d["tool"]["version"] = json!(""))),
        (
            "tool not an object",
            with(|d| d["tool"] = json!("AgentMindStudio")),
        ),
        ("servers not an array", with(|d| d["servers"] = json!({}))),
        ("no servers", with(|d| d["servers"] = json!([]))),
        (
            "server not an object",
            with(|d| d["servers"][0] = json!("a")),
        ),
        (
            "duplicate name",
            with(|d| d["servers"][1]["name"] = json!("alpha")),
        ),
        ("empty name", with(|d| d["servers"][0]["name"] = json!(""))),
        (
            "transport unknown",
            with(|d| d["servers"][0]["transport"] = json!("sse")),
        ),
        (
            "enabled not a boolean",
            with(|d| d["servers"][0]["enabled"] = json!("yes")),
        ),
        (
            "local with a url",
            with(|d| d["servers"][0]["url"] = json!("https://h/")),
        ),
        (
            "remote with a command",
            with(|d| d["servers"][1]["command"] = json!("x")),
        ),
        (
            "local without a command",
            with(|d| {
                d["servers"][0].as_object_mut().unwrap().remove("command");
            }),
        ),
        (
            "args not strings",
            with(|d| d["servers"][0]["args"] = json!([1])),
        ),
        (
            "secret field of another kind",
            with(|d| d["servers"][0]["secrets"][0]["field"] = json!("arg.X")),
        ),
        (
            "secret field without a key",
            with(|d| d["servers"][0]["secrets"][0]["field"] = json!("env.")),
        ),
        (
            "secret ref not a name",
            with(|d| d["servers"][0]["secrets"][0]["ref"] = json!("1ABC")),
        ),
        (
            "secret ref with a dollar",
            with(|d| d["servers"][0]["secrets"][0]["ref"] = json!("$ABC")),
        ),
        (
            "secret ref over 128",
            with(|d| d["servers"][0]["secrets"][0]["ref"] = json!("A".repeat(129))),
        ),
        (
            "duplicate secret field",
            with(|d| {
                let s = d["servers"][0]["secrets"][0].clone();
                d["servers"][0]["secrets"] = json!([s.clone(), s]);
            }),
        ),
        ("root is an array", seal_raw(b"[]")),
        ("not JSON", b"hello".to_vec()),
        ("empty file", Vec::new()),
        ("byte order mark", {
            let mut v = vec![0xEF, 0xBB, 0xBF];
            v.extend(sample_bytes());
            v
        }),
        ("text after the value", {
            let mut v = sample_bytes();
            v.extend(b"{}");
            v
        }),
        ("invalid UTF-8", vec![b'{', 0xFF, b'}']),
    ];
    for (what, bytes) in cases {
        assert_eq!(code(parse(&bytes)), "AMS-SET-004", "{what}");
    }
}

/// A root that is not an object has no format member to read: it is a shape error.
fn seal_raw(b: &[u8]) -> Vec<u8> {
    b.to_vec()
}

#[test]
fn a_repeated_member_name_is_refused_at_any_level() {
    let t = text(&sample_bytes());
    let top = t.replacen("\"format\": 1,", "\"format\": 1, \"format\": 1,", 1);
    assert_eq!(code(parse(top.as_bytes())), "AMS-SET-004");
    let inner = t.replacen(
        "\"enabled\": true",
        "\"enabled\": true, \"enabled\": true",
        1,
    );
    assert_eq!(code(parse(inner.as_bytes())), "AMS-SET-004");
}

#[test]
fn duplicate_names_are_compared_as_given() {
    let b = with(|d| d["servers"][1]["name"] = json!("Alpha"));
    assert_eq!(
        code(parse(&b)),
        "OK",
        "a different case is a different name"
    );
    let b = with(|d| d["servers"][1]["name"] = json!("alpha"));
    assert_eq!(code(parse(&b)), "AMS-SET-004");
}

#[test]
fn the_writer_refuses_a_file_that_breaks_a_limit() {
    let mut f = sample();
    f.servers[0].name = "n".repeat(MAX_NAME_CHARS + 1);
    assert_eq!(f.to_bytes().unwrap_err(), SetupError::TooLarge);
    let mut f = sample();
    f.servers[1].name = f.servers[0].name.clone();
    assert_eq!(f.to_bytes().unwrap_err(), SetupError::Malformed);
}

// ---- error catalogue ----

#[test]
fn the_twelve_codes_are_stable_and_each_has_a_four_part_text() {
    assert_eq!(ALL.len(), 12);
    for (i, e) in ALL.iter().enumerate() {
        assert_eq!(e.code(), format!("AMS-SET-{:03}", i + 1));
        assert!(e.to_string().starts_with(e.code()));
        let u = e.user_facing();
        assert_eq!(u.code, e.code());
        assert!(!u.what_failed.as_str().is_empty());
        assert!(!u.what_was_protected.as_str().is_empty());
        assert!(!u.cause.as_ref().unwrap().as_str().is_empty());
        assert!(!u.next_action.as_str().is_empty());
        let all = format!(
            "{} {} {} {}",
            u.what_failed.as_str(),
            u.what_was_protected.as_str(),
            u.cause.as_ref().unwrap().as_str(),
            u.next_action.as_str()
        );
        assert!(
            !all.contains(":\\") && !all.contains("C:/"),
            "no path in the text of {}",
            e.code()
        );
    }
}

// ---- the fake port ----

#[test]
fn the_fake_port_refuses_an_existing_file_unless_overwrite_and_leaves_no_partial_file() {
    let fake = FakeSetupFile::new();
    let p = "out/ams-setup.amssetup.json";
    fake.write_atomic(p, b"one", false).unwrap();
    assert_eq!(
        fake.write_atomic(p, b"two", false).unwrap_err(),
        SetupError::OutputExists
    );
    assert_eq!(fake.get(p).unwrap(), b"one");
    fake.fail_writes(true);
    assert_eq!(
        fake.write_atomic(p, b"three", true).unwrap_err(),
        SetupError::WriteFailed
    );
    assert_eq!(fake.get(p).unwrap(), b"one", "the old file is intact");
    assert_eq!(
        fake.write_atomic("out/new.amssetup.json", b"x", false)
            .unwrap_err(),
        SetupError::WriteFailed
    );
    assert!(
        fake.get("out/new.amssetup.json").is_none(),
        "no partial file"
    );
    fake.fail_writes(false);
    fake.write_atomic(p, b"four", true).unwrap();
    assert_eq!(fake.get(p).unwrap(), b"four");
    assert_eq!(
        fake.write_atomic("a.txt", b"x", false).unwrap_err(),
        SetupError::OutputPathRefused
    );
}

#[test]
fn the_fake_port_refuses_a_reparse_point_and_a_missing_file() {
    let fake = FakeSetupFile::new();
    fake.put("link.amssetup.json", &sample_bytes());
    fake.mark_reparse("link.amssetup.json");
    assert_eq!(
        fake.read_bounded("link.amssetup.json").unwrap_err(),
        SetupError::ReadFailed
    );
    assert_eq!(
        fake.read_bounded("missing.amssetup.json").unwrap_err(),
        SetupError::ReadFailed
    );
}
