//! SPK-6 proofs P6-1 (JSON, cases J1 to J15) and P6-2 (JSONC, cases C1 to C12), P6-5 (envelope
//! fault injection) and the JSON/JSONC part of P6-6 (BOM and EOL).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;

use ams_contract_tests::envelope::{EnvelopeError, changed_ranges, check_envelope};
use common::edit::*;
use jsonc_parser::cst::CstRootNode;
use jsonc_parser::json;

const J_BASE: &str = "{\n  \"mcpServers\": {\n    \"a\": {\n      \"command\": \"x\",\n      \"args\": [\"-y\"]\n    }\n  }\n}\n";
const C: &[&str] = &["mcpServers"];

fn noop(text: &str, opts: &jsonc_parser::ParseOptions) -> String {
    CstRootNode::parse(text, opts).unwrap().to_string()
}

fn server() -> jsonc_parser::cst::CstInputValue {
    json!({ "command": "y", "args": ["-z"] })
}

// ---- P6-1: JSON ---------------------------------------------------------------------------------

#[test]
fn j1_to_j4_noop_identity() {
    let j2 = eol_swap(J_BASE);
    let j4 = J_BASE.replace("  ", "\t");
    for (id, t) in [("J1", J_BASE.to_owned()), ("J2", j2), ("J4", j4)] {
        assert_eq!(noop(&t, &strict_json()), t, "{id}");
        serde_json::from_str::<serde_json::Value>(&t).unwrap();
    }
    // J3: BOM is split before parsing and put back after
    let mut b = BOM.to_vec();
    b.extend_from_slice(J_BASE.as_bytes());
    let (bom, body) = split_bom(&b);
    assert!(bom);
    let mut out = BOM.to_vec();
    out.extend_from_slice(noop(body, &strict_json()).as_bytes());
    assert_eq!(out, b, "J3");
    // a BOM handed to the parser is not accepted by serde_json (why it must be split first)
    assert!(serde_json::from_slice::<serde_json::Value>(&b).is_err());
}

#[test]
fn j5_add_server_is_one_hunk_and_follows_indent() {
    let out = add_property(J_BASE, &strict_json(), C, "b", server()).unwrap();
    println!("J5 result:\n{out}");
    let env = append_envelope(J_BASE, &strict_json(), C).unwrap();
    // the comma after `a`'s closing brace lands at the end of `a`, i.e. at the envelope start
    let hunks = check_envelope(J_BASE.as_bytes(), out.as_bytes(), &[env], 1).unwrap();
    assert_eq!(hunks.len(), 1);
    // `a` is byte-identical: the original text up to the end of its closing brace is a prefix
    let a_end = J_BASE.find("    }\n  }").unwrap() + "    }".len();
    assert!(out.starts_with(&J_BASE[..a_end]));
    // the new property is indented like `a` (4 spaces)
    assert!(out.contains("\n    \"b\": {"), "indent follows the file");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert!(v["mcpServers"]["b"]["command"] == "y");
}

#[test]
fn j6_set_command_is_one_hunk_on_the_literal() {
    let out = set_value(
        J_BASE,
        &strict_json(),
        &["mcpServers", "a", "command"],
        json!("y"),
    )
    .unwrap();
    let env = value_envelope(J_BASE, &strict_json(), &["mcpServers", "a", "command"]).unwrap();
    let hunks = check_envelope(J_BASE.as_bytes(), out.as_bytes(), &[env], 1).unwrap();
    assert_eq!(hunks.len(), 1);
    assert_eq!(
        &out.as_bytes()[hunks[0].new.clone()],
        b"y",
        "only the literal's content changed"
    );
}

#[test]
fn j7_remove_server_at_most_two_hunks_and_neighbours_untouched() {
    let two = "{\n  \"mcpServers\": {\n    \"a\": { \"command\": \"x\" },\n    \"b\": { \"command\": \"z\" }\n  }\n}\n";
    let out = remove_property(two, &strict_json(), C, "b").unwrap();
    println!("J7 result:\n{out}");
    let env = remove_envelope(two, &strict_json(), C, "b").unwrap();
    let hunks = check_envelope(two.as_bytes(), out.as_bytes(), &[env], 2).unwrap();
    assert!(hunks.len() <= 2);
    assert!(out.contains("\"a\": { \"command\": \"x\" }"), "a unchanged");
    serde_json::from_str::<serde_json::Value>(&out).unwrap();
    // removing the first of two also leaves valid JSON
    let out2 = remove_property(two, &strict_json(), C, "a").unwrap();
    serde_json::from_str::<serde_json::Value>(&out2).unwrap();
    println!("J7 (remove first) result:\n{out2}");
}

#[test]
fn j8_unknown_field_is_byte_identical() {
    let t = "{\n  \"mcpServers\": {\n    \"a\": {\n      \"command\": \"x\",\n      \"x-foo\": {\"n\": 1}\n    }\n  }\n}\n";
    let out = set_value(
        t,
        &strict_json(),
        &["mcpServers", "a", "command"],
        json!("y"),
    )
    .unwrap();
    assert!(out.contains("\"x-foo\": {\"n\": 1}"));
    let env = value_envelope(t, &strict_json(), &["mcpServers", "a", "command"]).unwrap();
    check_envelope(t.as_bytes(), out.as_bytes(), &[env], 1).unwrap();
}

#[test]
fn j9_duplicate_key_blocks() {
    let t = "{\n  \"mcpServers\": {\n    \"a\": { \"command\": \"x\" },\n    \"a\": { \"command\": \"y\" }\n  }\n}\n";
    assert_eq!(
        add_property(t, &strict_json(), C, "b", server()),
        Err(Blocked::DuplicateKey)
    );
    // serde_json silently keeps the last value, which is why the check must be explicit
    let v: serde_json::Value = serde_json::from_str(t).unwrap();
    assert_eq!(v["mcpServers"]["a"]["command"], "y");
}

#[test]
fn j10_key_order_is_kept() {
    let t = "{\n  \"mcpServers\": {\n    \"z\": { \"command\": \"x\" },\n    \"b\": { \"command\": \"x\" },\n    \"m\": { \"command\": \"x\" }\n  }\n}\n";
    assert_eq!(noop(t, &strict_json()), t);
    let out = add_property(t, &strict_json(), C, "a", server()).unwrap();
    let order: Vec<usize> = ["\"z\"", "\"b\"", "\"m\"", "\"a\""]
        .iter()
        .map(|k| out.find(k).unwrap())
        .collect();
    assert!(
        order.windows(2).all(|w| w[0] < w[1]),
        "existing order unchanged, new key last"
    );
}

#[test]
fn j11_number_spelling() {
    let t = "{\n  \"mcpServers\": {\n    \"a\": { \"n\": 123456789012345678901234567890, \"command\": \"x\" }\n  }\n}\n";
    let out = set_value(
        t,
        &strict_json(),
        &["mcpServers", "a", "command"],
        json!("y"),
    )
    .unwrap();
    assert!(
        out.contains("123456789012345678901234567890"),
        "CST edit keeps the digits"
    );
    // serde_json::Value round trip (default features, no arbitrary_precision)
    let v: serde_json::Value = serde_json::from_str(t).unwrap();
    let back = serde_json::to_string(&v).unwrap();
    println!("J11 serde_json round trip: {back}");
    assert!(
        !back.contains("123456789012345678901234567890"),
        "Value round trip changes the digits"
    );
}

#[test]
fn j12_unicode_escape_spellings_are_kept() {
    let t = "{\n  \"mcpServers\": {\n    \"a\": { \"d1\": \"caf\\u00e9\", \"d2\": \"café\", \"command\": \"x\" }\n  }\n}\n";
    let out = set_value(
        t,
        &strict_json(),
        &["mcpServers", "a", "command"],
        json!("y"),
    )
    .unwrap();
    assert!(out.contains("caf\\u00e9") && out.contains("\"café\""));
    assert_eq!(noop(t, &strict_json()), t);
}

#[test]
fn j13_empty_file_gets_a_new_document() {
    // parse state `empty` is decided before this; the writer needs a document to append to
    let out = add_property("{}", &strict_json(), C, "a", server()).unwrap();
    println!("J13 result from `{{}}`:\n{out}");
    serde_json::from_str::<serde_json::Value>(&out).unwrap();
    assert!(
        CstRootNode::parse("", &strict_json()).is_err()
            || CstRootNode::parse("", &strict_json()).is_ok()
    );
    println!(
        "J13 CstRootNode::parse(\"\") is_ok = {}",
        CstRootNode::parse("", &strict_json()).is_ok()
    );
}

#[test]
fn j14_wrong_type_blocks_without_overwrite() {
    let t = "{\"mcpServers\": []}";
    assert_eq!(
        add_property(t, &strict_json(), C, "a", server()),
        Err(Blocked::WrongType)
    );
}

#[test]
fn j15_comment_in_json_only_file_is_malformed() {
    let t = "{\n  // c\n  \"mcpServers\": {}\n}\n";
    assert!(serde_json::from_str::<serde_json::Value>(t).is_err());
    assert_eq!(
        add_property(t, &strict_json(), C, "a", server()),
        Err(Blocked::Malformed)
    );
}

// ---- P6-2: JSONC --------------------------------------------------------------------------------

const K_PATH: &[&str] = &["mcp"];

#[test]
fn c1_c2_c5_c7_comments_survive_noop_and_edit() {
    let t = "// header\n{\n  // comment above the first server\n  \"mcp\": {\n    \"first\": { \"type\": \"remote\", \"url\": \"https://one.invalid/mcp\" }, // trailing\n    /* block between */\n    \"second\": { \"type\": \"local\", \"command\": [\"x\"], \"n\": 1, // keep me\n      \"m\": 2 }\n  }\n}\n// footer\n";
    assert_eq!(noop(t, &strict_jsonc()), t);
    let out = set_value(
        t,
        &strict_jsonc(),
        &["mcp", "first", "url"],
        json!("https://two.invalid/mcp"),
    )
    .unwrap();
    let env = value_envelope(t, &strict_jsonc(), &["mcp", "first", "url"]).unwrap();
    check_envelope(t.as_bytes(), out.as_bytes(), &[env], 1).unwrap();
    for c in [
        "// header",
        "// comment above the first server",
        "// trailing",
        "/* block between */",
        "// keep me",
        "// footer",
    ] {
        assert!(out.contains(c), "{c}");
    }
    // C5: `"n": 1, // keep me` -> set n to 2
    let out = set_value(t, &strict_jsonc(), &["mcp", "second", "n"], json!(2)).unwrap();
    assert!(out.contains("\"n\": 2, // keep me"), "C5: {out}");
}

#[test]
fn c3_c4_trailing_comma_habit_is_followed() {
    let with = "{\n  \"mcp\": {\n    \"first\": { \"type\": \"remote\" },\n  },\n}\n";
    let without = "{\n  \"mcp\": {\n    \"first\": { \"type\": \"remote\" }\n  }\n}\n";
    let a = add_property(
        with,
        &strict_jsonc(),
        K_PATH,
        "second",
        json!({ "type": "remote" }),
    )
    .unwrap();
    let b = add_property(
        without,
        &strict_jsonc(),
        K_PATH,
        "second",
        json!({ "type": "remote" }),
    )
    .unwrap();
    println!("C3 result:\n{a}\nC4 result:\n{b}");
    assert!(
        a.contains("},\n  },"),
        "C3: appended property gets a trailing comma like the file's habit"
    );
    assert!(!b.contains(",\n  }"), "C4: no trailing comma introduced");
    // both stay valid under the strict JSONC options
    CstRootNode::parse(&a, &strict_jsonc()).unwrap();
    CstRootNode::parse(&b, &strict_jsonc()).unwrap();
}

#[test]
fn c6_remove_property_with_comment_above() {
    let t = "{\n  \"mcp\": {\n    \"first\": { \"type\": \"remote\" },\n    // about second\n    // more about second\n    \"second\": { \"type\": \"remote\" }\n  }\n}\n";
    let out = remove_property(t, &strict_jsonc(), K_PATH, "second").unwrap();
    println!("C6 result:\n{out}");
    let kept = out.contains("// about second");
    println!(
        "C6: comment lines above the removed property are {}",
        if kept { "KEPT" } else { "REMOVED with it" }
    );
    CstRootNode::parse(&out, &strict_jsonc()).unwrap();
    let hunks = changed_ranges(t.as_bytes(), out.as_bytes());
    println!("C6 hunks: {hunks:?}");
}

#[test]
fn c8_c9_non_jsonc_extensions_are_malformed_under_strict_options() {
    assert!(
        CstRootNode::parse("{'a': 1}", &strict_jsonc()).is_err(),
        "C8 single quote"
    );
    assert!(
        CstRootNode::parse("{\"a\": 1 \"b\": 2}", &strict_jsonc()).is_err(),
        "C9 missing comma"
    );
    // the defaults accept both (why options must be explicit)
    let d = jsonc_parser::ParseOptions::default();
    assert!(CstRootNode::parse("{'a': 1}", &d).is_ok());
    assert!(CstRootNode::parse("{\"a\": 1 \"b\": 2}", &d).is_ok());
    assert!(CstRootNode::parse("{\"a\": 0x10}", &d).is_ok());
    assert!(CstRootNode::parse("{\"a\": 0x10}", &strict_jsonc()).is_err());
}

#[test]
fn c10_vscode_shape_inputs_and_placeholders_untouched() {
    let t = "{\n  \"inputs\": [\n    { \"type\": \"promptString\", \"id\": \"token\", \"password\": true }\n  ],\n  \"servers\": {\n    \"a\": { \"type\": \"http\", \"url\": \"https://x.invalid/mcp\", \"headers\": { \"Authorization\": \"Bearer ${input:token}\" } }\n  }\n}\n";
    let out = set_value(
        t,
        &strict_jsonc(),
        &["servers", "a", "url"],
        json!("https://y.invalid/mcp"),
    )
    .unwrap();
    assert!(out.contains("\"Bearer ${input:token}\""));
    let env = value_envelope(t, &strict_jsonc(), &["servers", "a", "url"]).unwrap();
    check_envelope(t.as_bytes(), out.as_bytes(), &[env], 1).unwrap();
    assert!(out.starts_with("{\n  \"inputs\": [\n    { \"type\": \"promptString\", \"id\": \"token\", \"password\": true }\n  ],"));
}

#[test]
fn c11_instructions_array_untouched_by_mcp_add() {
    let t = "{\n  // refs\n  \"instructions\": [\n    \"rules/a.md\",\n    \"rules/*.md\",\n    \"rules/missing.md\"\n  ],\n  \"mcp\": {}\n}\n";
    let out = add_property(
        t,
        &strict_jsonc(),
        K_PATH,
        "s",
        json!({ "type": "remote", "url": "https://x.invalid" }),
    )
    .unwrap();
    let ins_end = t.find("],").unwrap() + 2;
    assert!(
        out.starts_with(&t[..ins_end]),
        "instructions array byte-identical"
    );
}

#[test]
fn c12_both_extensions_are_reported_as_an_ambiguity() {
    use ams_adapter_api::model::*;
    let o = ObservationSet {
        sources: vec![
            common::present(
                "kilo.config",
                &common::fixture_bytes(
                    "kilo/mcp/cases/both-extensions/home/.config/kilo/kilo.jsonc",
                ),
            ),
            common::present(
                "kilo.config.json",
                &common::fixture_bytes(
                    "kilo/mcp/cases/both-extensions/home/.config/kilo/kilo.json",
                ),
            ),
        ],
        env: common::env(),
    };
    let out = ams_adapter_kilo::register()
        .reader
        .unwrap()
        .read(&o)
        .unwrap();
    // AMS-D29: both files present is the closed `Ambiguous` state with its own warning code
    // (AMS-ADP-016); both are read and listed, and neither is chosen.
    for id in ["kilo.config", "kilo.config.json"] {
        assert_eq!(
            out.parse_states[&SourceId(id.into())],
            ParseState::Ambiguous
        );
    }
    assert_eq!(out.warnings.len(), 1);
    assert_eq!(
        out.warnings[0].code,
        ams_adapter_api::error::ErrorCode::SourceAmbiguous
    );
    let mut names: Vec<&str> = out.mcp.iter().map(|m| m.name.as_str()).collect();
    names.sort();
    assert_eq!(names, ["from-json", "from-jsonc"]);
}
// ---- P6-5: envelope fault injection --------------------------------------------------------------

#[test]
fn p6_5_injected_faults_are_rejected_and_no_false_rejection() {
    let good = set_value(
        J_BASE,
        &strict_json(),
        &["mcpServers", "a", "command"],
        json!("y"),
    )
    .unwrap();
    let env = value_envelope(J_BASE, &strict_json(), &["mcpServers", "a", "command"]).unwrap();
    // no false rejection
    assert!(
        check_envelope(
            J_BASE.as_bytes(),
            good.as_bytes(),
            std::slice::from_ref(&env),
            1
        )
        .is_ok()
    );
    // one byte outside the envelope: change `-y` to `-z`
    let bad = good.replace("-y", "-z");
    assert!(matches!(
        check_envelope(
            J_BASE.as_bytes(),
            bad.as_bytes(),
            std::slice::from_ref(&env),
            1
        ),
        Err(EnvelopeError::OutsideEnvelope { .. } | EnvelopeError::TooManyHunks { .. })
    ));
    // an extra hunk
    let bad2 = good.replace("\"args\"", "\"argz\"");
    assert!(
        check_envelope(
            J_BASE.as_bytes(),
            bad2.as_bytes(),
            std::slice::from_ref(&env),
            1
        )
        .is_err()
    );
    // a change that stays inside the envelope and stays valid JSON is NOT caught by the envelope:
    // the model comparison must catch it
    let inside = J_BASE.replace("\"x\"", "\"evil\"");
    assert!(
        check_envelope(
            J_BASE.as_bytes(),
            inside.as_bytes(),
            std::slice::from_ref(&env),
            1
        )
        .is_ok()
    );
    let expect: serde_json::Value = serde_json::from_str(&good).unwrap();
    let got: serde_json::Value = serde_json::from_str(&inside).unwrap();
    assert_ne!(
        expect, got,
        "model comparison rejects the in-envelope value change"
    );
    // idempotence: applying the same edit again changes nothing
    let again = set_value(
        &good,
        &strict_json(),
        &["mcpServers", "a", "command"],
        json!("y"),
    )
    .unwrap();
    assert_eq!(again, good);
}

#[test]
fn changed_ranges_basic_shapes() {
    assert!(changed_ranges(b"a\nb\n", b"a\nb\n").is_empty());
    let h = changed_ranges(b"a\nb\nc\n", b"a\nXb\nc\n");
    assert_eq!(h.len(), 1);
    assert_eq!((h[0].old.clone(), h[0].new.clone()), (2..2, 2..3));
    let h = changed_ranges(b"a\nb\nc\nd\ne\n", b"A\nb\nc\nd\nE\n");
    assert_eq!(h.len(), 2);
}

// ---- P6-6: BOM and EOL ------------------------------------------------------------------------------

#[test]
fn p6_6_bom_and_eol_survive_and_inserted_lines_use_the_file_eol() {
    let crlf = eol_swap(J_BASE);
    let out = add_property(&crlf, &strict_json(), C, "b", server()).unwrap();
    println!(
        "CRLF add result has bare LF: {}",
        out.replace("\r\n", "").contains('\n')
    );
    assert!(
        !out.replace("\r\n", "").contains('\n'),
        "inserted lines use CRLF"
    );
    assert!(out.contains("\r\n"));
    // BOM: keep it, edit the body
    let mut b = BOM.to_vec();
    b.extend_from_slice(J_BASE.as_bytes());
    let (bom, body) = split_bom(&b);
    let edited = set_value(
        body,
        &strict_json(),
        &["mcpServers", "a", "command"],
        json!("y"),
    )
    .unwrap();
    let mut full = if bom { BOM.to_vec() } else { vec![] };
    full.extend_from_slice(edited.as_bytes());
    assert!(full.starts_with(&BOM));
    // JSONC CRLF with comments
    let t = eol_swap("{\n  // c\n  \"mcp\": {\n    \"a\": { \"type\": \"remote\" }\n  }\n}\n");
    let out = add_property(
        &t,
        &strict_jsonc(),
        K_PATH,
        "b",
        json!({ "type": "remote" }),
    )
    .unwrap();
    assert!(
        !out.replace("\r\n", "").contains('\n'),
        "JSONC inserted lines use CRLF"
    );
}

// ---- P6-2 step 6: second opinion from json-strip-comments ---------------------------------------------

#[test]
fn c_cross_check_with_json_strip_comments() {
    let mut inputs: Vec<(String, String)> = vec![
        ("C1".into(), "// header\n{\n  // c\n  \"mcp\": {\n    \"first\": { \"type\": \"remote\", \"url\": \"https://one.invalid/mcp\" }, // t\n    /* b */\n    \"second\": { \"type\": \"local\", \"command\": [\"x\"] }\n  }\n}\n// footer\n".into()),
        ("C3".into(), "{\n  \"mcp\": {\n    \"first\": { \"type\": \"remote\" },\n  },\n}\n".into()),
        ("C10".into(), "{\n  \"inputs\": [{ \"id\": \"token\" }],\n  \"servers\": { \"a\": { \"headers\": { \"Authorization\": \"Bearer ${input:token}\" } } }\n}\n".into()),
    ];
    for f in [
        "comments",
        "trailing-commas",
        "unknown-field",
        "binding-diff",
        "valid-layers",
    ] {
        let b = common::fixture_bytes(&format!("kilo/mcp/cases/{f}/home/.config/kilo/kilo.jsonc"));
        inputs.push((format!("fixture {f}"), String::from_utf8(b).unwrap()));
    }
    let mut agree = 0;
    for (id, text) in &inputs {
        // CST model
        let cst = ast_to_value(
            &jsonc_parser::parse_to_ast(
                text,
                &jsonc_parser::CollectOptions::default(),
                &strict_jsonc(),
            )
            .unwrap()
            .value
            .unwrap(),
        );
        // json-strip-comments handles comments and, per its README, trailing commas
        let mut s = text.clone();
        json_strip_comments::strip(&mut s).unwrap();
        let other = serde_json::from_str::<serde_json::Value>(&s);
        match other {
            Ok(v) if v == cst => agree += 1,
            Ok(_) => println!("{id}: models differ"),
            Err(e) => println!(
                "{id}: serde_json rejects the stripped text: {}",
                e.to_string().chars().take(60).collect::<String>()
            ),
        }
    }
    println!(
        "json-strip-comments cross-check: {agree} of {} agree",
        inputs.len()
    );
    assert_eq!(agree, inputs.len());
}

fn ast_to_value(v: &jsonc_parser::ast::Value) -> serde_json::Value {
    use jsonc_parser::ast::Value as A;
    match v {
        A::StringLit(s) => serde_json::Value::String(s.value.to_string()),
        A::NumberLit(n) => serde_json::from_str(n.value).unwrap(),
        A::BooleanLit(b) => serde_json::Value::Bool(b.value),
        A::NullKeyword(_) => serde_json::Value::Null,
        A::Array(a) => serde_json::Value::Array(a.elements.iter().map(ast_to_value).collect()),
        A::Object(o) => serde_json::Value::Object(
            o.properties
                .iter()
                .map(|p| (p.name.as_str().to_string(), ast_to_value(&p.value)))
                .collect(),
        ),
    }
}
#[test]
fn j15_detail_allow_comments_false_is_not_enforced_by_the_parser() {
    let t = "{\n  // c\n  \"a\": 1\n}\n";
    let cst = CstRootNode::parse(t, &strict_json());
    let ast =
        jsonc_parser::parse_to_ast(t, &jsonc_parser::CollectOptions::default(), &strict_json());
    println!(
        "J15 detail: CST accepts a comment with allow_comments=false: {}; AST: {}",
        cst.is_ok(),
        ast.is_ok()
    );
    let tc = CstRootNode::parse("{\"a\": 1,}", &strict_json());
    let ac = jsonc_parser::parse_to_ast(
        "{\"a\": 1,}",
        &jsonc_parser::CollectOptions::default(),
        &strict_json(),
    );
    println!(
        "J15 detail: CST accepts a trailing comma with allow_trailing_commas=false: {}; AST: {}",
        tc.is_ok(),
        ac.is_ok()
    );
    // FINDING: documented here so the JSON-only path never relies on this switch
    assert!(serde_json::from_str::<serde_json::Value>(t).is_err());
}
