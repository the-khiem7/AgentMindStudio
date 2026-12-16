//! SPK-6 proof P6-3 (TOML, cases T1 to T11) and the TOML part of P6-5 and P6-6.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;

use ams_adapter_api::text::{detect, restore};
use ams_contract_tests::envelope::check_envelope;
use common::edit::eol_swap;
use std::ops::Range;
use toml_edit::{Array, Document, DocumentMut, Item, Table, Value, value};

const BASE: &str = "# top comment\nmodel = \"m\"\n\n# above first\n[mcp_servers.first]  # on header\nurl = \"https://one.invalid/mcp\" # on value\nenabled = true\n\n# between\n[mcp_servers.second]\ncommand = \"tool\"\nargs = [\"--mode\", \"read\"]\n";

fn dm(t: &str) -> DocumentMut {
    t.parse::<DocumentMut>().unwrap()
}

/// Span of the value at `path` (tables by key, last element is the value key).
fn value_span(text: &str, path: &[&str]) -> Range<usize> {
    let doc = Document::parse(text).unwrap();
    let mut item: &Item = doc.as_item();
    for k in path {
        item = item.get(k).unwrap();
    }
    item.span().unwrap()
}

/// Replace a value while keeping its decor (prefix and suffix, which holds trailing comments).
fn set_keep_decor(doc: &mut DocumentMut, path: &[&str], v: Value) {
    let mut item: &mut Item = doc.as_item_mut();
    for k in path {
        item = item.get_mut(k).unwrap();
    }
    let old = item.as_value().unwrap();
    let (pre, suf) = (old.decor().prefix().cloned(), old.decor().suffix().cloned());
    let mut nv = v;
    if let Some(p) = pre {
        nv.decor_mut().set_prefix(p);
    }
    if let Some(s) = suf {
        nv.decor_mut().set_suffix(s);
    }
    *item = Item::Value(nv);
}

#[test]
fn t1_noop_identity_on_every_shape() {
    for (id, t) in [
        ("base", BASE.to_owned()),
        ("crlf", eol_swap(BASE)),
        ("no-final-newline", BASE.trim_end().to_owned()),
        (
            "fixture comments",
            String::from_utf8(common::fixture_bytes(
                "codex/mcp/cases/comments/codex-home/config.toml",
            ))
            .unwrap(),
        ),
        (
            "fixture unknown-field",
            String::from_utf8(common::fixture_bytes(
                "codex/mcp/cases/unknown-field/codex-home/config.toml",
            ))
            .unwrap(),
        ),
        (
            "literal-key table",
            "[projects.'C:\\fake\\project']\ntrust_level = \"trusted\"\n".to_owned(),
        ),
    ] {
        // toml_edit renders CRLF input with LF (finding), so identity is measured after `restore`
        let rendered = dm(&t).to_string();
        assert_eq!(restore(t.as_bytes(), &rendered), t.as_bytes(), "{id}");
        let lossy = t.contains('\r') || !t.ends_with('\n');
        if lossy {
            assert_ne!(
                rendered, t,
                "FINDING: toml_edit drops carriage returns and adds a missing final newline ({id})"
            );
        } else {
            assert_eq!(rendered, t, "{id}");
        }
    }
}

#[test]
fn t2_change_another_value_keeps_comments_one_hunk() {
    let mut doc = dm(BASE);
    set_keep_decor(
        &mut doc,
        &["mcp_servers", "second", "command"],
        Value::from("tool2"),
    );
    let out = doc.to_string();
    let env = value_span(BASE, &["mcp_servers", "second", "command"]);
    let hunks = check_envelope(BASE.as_bytes(), out.as_bytes(), &[env], 1).unwrap();
    assert_eq!(hunks.len(), 1);
    for c in [
        "# top comment",
        "# above first",
        "# on header",
        "# on value",
        "# between",
    ] {
        assert!(out.contains(c), "{c}");
    }
    // the comment on the edited value itself survives only with the decor-preserving replace
    let t = "[s]\nurl = \"a\" # note\n";
    let mut naive = dm(t);
    naive["s"]["url"] = value("b");
    let mut keep = dm(t);
    set_keep_decor(&mut keep, &["s", "url"], Value::from("b"));
    println!(
        "T2 naive replace: {:?}  decor-preserving: {:?}",
        naive.to_string(),
        keep.to_string()
    );
    assert!(
        !naive.to_string().contains("# note"),
        "FINDING: naive item replacement drops the trailing comment"
    );
    assert!(keep.to_string().contains("# note"));
}

#[test]
fn t3_add_table_is_one_hunk_at_the_end() {
    let mut doc = dm(BASE);
    let servers = doc["mcp_servers"].as_table_mut().unwrap();
    let mut t = Table::new();
    t["command"] = value("placeholder");
    let mut a = Array::new();
    a.push("-y");
    t["args"] = value(a);
    servers.insert("b", Item::Table(t));
    let out = doc.to_string();
    println!("T3 result tail:\n{}", &out[BASE.len() - 20..]);
    let env = BASE.len()..BASE.len();
    let hunks = check_envelope(BASE.as_bytes(), out.as_bytes(), &[env], 1).unwrap();
    assert_eq!(hunks.len(), 1);
    assert!(out.starts_with(BASE), "original bytes are a prefix");
    println!("T3 inserted: {:?}", &out[BASE.len()..]);
}

#[test]
fn t4_inline_table_style_is_kept() {
    let t = "[mcp_servers]\na = { command = \"x\", args = [\"-y\"] } # inline\nb = { url = \"https://x.invalid\" }\n";
    assert_eq!(dm(t).to_string(), t);
    let mut doc = dm(t);
    set_keep_decor(&mut doc, &["mcp_servers", "a", "command"], Value::from("y"));
    let out = doc.to_string();
    println!("T4 result: {out}");
    let env = value_span(t, &["mcp_servers", "a", "command"]);
    let h = check_envelope(t.as_bytes(), out.as_bytes(), &[env], 1).unwrap();
    assert_eq!(h.len(), 1);
    assert!(out.contains("a = { command = \"y\", args = [\"-y\"] } # inline"));
}

#[test]
fn t5_dotted_keys_order() {
    let t = "model = \"m\"\nzeta.b = 1\nalpha.a = 2\nmid.c = 3\n";
    assert_eq!(dm(t).to_string(), t, "no-op keeps dotted keys");
    let mut doc = dm(t);
    set_keep_decor(&mut doc, &["model"], Value::from("n"));
    let out = doc.to_string();
    println!("T5 after editing an unrelated key: {out:?}");
    let env = value_span(t, &["model"]);
    let r = check_envelope(t.as_bytes(), out.as_bytes(), std::slice::from_ref(&env), 1);
    println!("T5 envelope check: {r:?}");
    assert!(r.is_ok(), "dotted-key order survives an unrelated edit");
    // editing one of the dotted keys themselves
    let mut doc = dm(t);
    set_keep_decor(&mut doc, &["alpha", "a"], Value::from(9));
    let out2 = doc.to_string();
    println!("T5 after editing alpha.a: {out2:?}");
    let env = value_span(t, &["alpha", "a"]);
    println!(
        "T5 envelope check (dotted key edit): {:?}",
        check_envelope(t.as_bytes(), out2.as_bytes(), &[env], 1)
    );
    // inserting a new key into a dotted table
    let mut doc = dm(t);
    doc["alpha"]["z"] = value(1);
    println!("T5 after adding alpha.z: {:?}", doc.to_string());
}

#[test]
fn t6_no_final_newline() {
    let t = BASE.trim_end();
    assert!(!t.ends_with('\n'));
    let mut doc = dm(t);
    set_keep_decor(&mut doc, &["model"], Value::from("n"));
    let out = doc.to_string();
    println!(
        "T6 toml_edit output ends with newline after an edit before the end: {}",
        out.ends_with('\n')
    );
    assert!(
        out.ends_with('\n'),
        "FINDING: toml_edit adds a final newline"
    );
    let fixed = restore(t.as_bytes(), &out);
    assert!(!fixed.ends_with(b"\n"), "restore() puts the absence back");
    let env = value_span(t, &["model"]);
    check_envelope(t.as_bytes(), &fixed, &[env], 1).unwrap();
    // without restore the envelope check would see an extra byte at the end and block
    assert!(
        check_envelope(
            t.as_bytes(),
            out.as_bytes(),
            &[value_span(t, &["model"])],
            1
        )
        .is_err()
    );
}

#[test]
fn t7_crlf_added_table_eol() {
    let t = eol_swap(BASE);
    let mut doc = dm(&t);
    let mut tb = Table::new();
    tb["command"] = value("x");
    tb["args"] = value({
        let mut a = Array::new();
        a.push("-y");
        a
    });
    doc["mcp_servers"]
        .as_table_mut()
        .unwrap()
        .insert("b", Item::Table(tb));
    let out = doc.to_string();
    println!("T7 raw output has CR characters: {}", out.contains('\r'));
    let fixed = restore(t.as_bytes(), &out);
    let fixed_s = String::from_utf8(fixed.clone()).unwrap();
    assert!(
        !fixed_s.replace("\r\n", "").contains('\n'),
        "after restore every line ends with CRLF, inserted lines included"
    );
    assert!(fixed_s.starts_with(&t));
    check_envelope(
        t.as_bytes(),
        &fixed,
        std::slice::from_ref(&(t.len()..t.len())),
        1,
    )
    .unwrap();
    println!("T7 inserted bytes: {:?}", &fixed_s[t.len()..]);
}

#[test]
fn t7b_mixed_eol_file_is_blocked_by_the_envelope() {
    let t = "model = \"m\"\r\nother = 1\nthird = 2\r\n";
    assert!(detect(t.as_bytes()).eol_mixed());
    let mut doc = dm(t);
    set_keep_decor(&mut doc, &["model"], Value::from("n"));
    let fixed = restore(t.as_bytes(), &doc.to_string());
    let r = check_envelope(t.as_bytes(), &fixed, &[value_span(t, &["model"])], 1);
    println!("T7b mixed EOL envelope result: {r:?}");
    assert!(
        r.is_err(),
        "a mixed-EOL file cannot be written without touching other lines"
    );
}
#[test]
fn t8_array_of_tables_order() {
    let t =
        "[[hooks]]\nname = \"one\"\n\n[[hooks]]\nname = \"two\"\n\n[[hooks]]\nname = \"three\"\n";
    assert_eq!(dm(t).to_string(), t);
    let mut doc = dm(t);
    let aot = doc["hooks"].as_array_of_tables_mut().unwrap();
    set_keep_decor_in_table(aot.get_mut(1).unwrap(), "name", "TWO");
    let out = doc.to_string();
    assert_eq!(out, t.replace("\"two\"", "\"TWO\""));
}

fn set_keep_decor_in_table(t: &mut Table, key: &str, v: &str) {
    let old = t.get(key).unwrap().as_value().unwrap();
    let (p, s) = (old.decor().prefix().cloned(), old.decor().suffix().cloned());
    let mut nv = Value::from(v);
    if let Some(p) = p {
        nv.decor_mut().set_prefix(p);
    }
    if let Some(s) = s {
        nv.decor_mut().set_suffix(s);
    }
    t[key] = Item::Value(nv);
}

#[test]
fn t9_malformed_reports_position_only() {
    // covered end to end by P5-10 through the adapter; here the span of a real fixture
    let t = String::from_utf8(common::fixture_bytes(
        "codex/mcp/cases/malformed/codex-home/config.toml",
    ))
    .unwrap();
    let e = t.parse::<DocumentMut>().unwrap_err();
    let span = e.span().unwrap();
    let (line, col) = ams_adapter_api::error::line_col(&t, span.start);
    println!("T9 fixture error span {span:?} -> line {line}, column {col}");
    assert!(
        e.to_string().contains("mcp_servers"),
        "control: Display prints source text"
    );
}

#[test]
fn t10_toml_1_1_only_syntax_is_accepted_by_the_parser() {
    // TOML 1.1 allows newlines and trailing commas in inline tables; 1.0 does not.
    let t11 = "a = { b = 1,\n  c = 2, }\n";
    let r = t11.parse::<DocumentMut>();
    println!(
        "T10 toml_edit 0.25.21 parses TOML 1.1 inline-table newline: {}",
        r.is_ok()
    );
    // what AMS writes: a table built through the API renders as 1.0 syntax
    let mut doc = dm("");
    let mut tb = Table::new();
    tb["command"] = value("x");
    doc["s"] = Item::Table(tb);
    let out = doc.to_string();
    assert!(
        !out.contains('{'),
        "no inline table is emitted for a standard table insert: {out:?}"
    );
}

#[test]
fn t11_env_values_never_reach_the_read_output() {
    use ams_adapter_api::model::*;
    let t = "[mcp_servers.a]\ncommand = \"x\"\n[mcp_servers.a.env]\nAPI_KEY = \"AMS_SENTINEL_SECRET_7f3a\"\n";
    let out = ams_adapter_codex::register()
        .reader
        .unwrap()
        .read(&common::obs("codex.config", t.as_bytes()))
        .unwrap();
    assert_eq!(
        out.mcp[0]
            .credential_refs
            .iter()
            .map(|c| c.name.as_str())
            .collect::<Vec<_>>(),
        vec!["API_KEY"]
    );
    assert!(!format!("{out:?}").contains("AMS_SENTINEL_SECRET_7f3a"));
    let _: &ReadOutput = &out;
}
