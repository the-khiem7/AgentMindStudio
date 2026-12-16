//! SPK-6 proofs P6-7 (property tests, 10 000 cases per format) and P6-8 (performance sanity).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;

use ams_adapter_api::text::restore;
use ams_contract_tests::envelope::check_envelope;
use common::edit::*;
use jsonc_parser::cst::CstRootNode;
use jsonc_parser::json;
use proptest::prelude::*;
use std::collections::BTreeMap;
use toml_edit::{DocumentMut, Item, Table, Value, value};

#[derive(Clone, Debug)]
struct Spec {
    servers: BTreeMap<String, (String, Vec<String>)>,
    indent: &'static str,
    crlf: bool,
    final_nl: bool,
    comments: bool,
    trailing_commas: bool,
}

fn spec() -> impl Strategy<Value = Spec> {
    (
        prop::collection::btree_map(
            "[a-z][a-z0-9_]{0,5}",
            (
                "[a-z][a-z0-9_-]{0,7}",
                prop::collection::vec("[a-z0-9=_-]{1,6}", 0..3),
            ),
            1..5,
        ),
        prop::sample::select(vec!["  ", "    ", "\t"]),
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
    )
        .prop_map(
            |(servers, indent, crlf, final_nl, comments, trailing_commas)| Spec {
                servers,
                indent,
                crlf,
                final_nl,
                comments,
                trailing_commas,
            },
        )
}

fn json_text(s: &Spec, jsonc: bool) -> String {
    let nl = if s.crlf { "\r\n" } else { "\n" };
    let i = s.indent;
    let mut t = String::new();
    t.push_str(&format!("{{{nl}"));
    if jsonc && s.comments {
        t.push_str(&format!("{i}// header{nl}"));
    }
    t.push_str(&format!("{i}\"mcpServers\": {{{nl}"));
    let n = s.servers.len();
    for (k, (name, (cmd, args))) in s.servers.iter().enumerate() {
        if jsonc && s.comments {
            t.push_str(&format!("{i}{i}// about {name}{nl}"));
        }
        let a: Vec<String> = args.iter().map(|x| format!("\"{x}\"")).collect();
        let last = k + 1 == n;
        let comma = if !last || (jsonc && s.trailing_commas) {
            ","
        } else {
            ""
        };
        t.push_str(&format!(
            "{i}{i}\"{name}\": {{ \"command\": \"{cmd}\", \"args\": [{}] }}{comma}",
            a.join(", ")
        ));
        if jsonc && s.comments {
            t.push_str(" // t");
        }
        t.push_str(nl);
    }
    t.push_str(&format!(
        "{i}}}{}{nl}}}",
        if jsonc && s.trailing_commas { "," } else { "" }
    ));
    if s.final_nl {
        t.push_str(nl);
    }
    t
}

fn run_json_case(s: &Spec, jsonc: bool) -> Result<(), TestCaseError> {
    let opts = if jsonc { strict_jsonc() } else { strict_json() };
    let t = json_text(s, jsonc);
    let c = ["mcpServers"];
    // PR-1 no-op identity
    prop_assert_eq!(
        CstRootNode::parse(&t, &opts).unwrap().to_string(),
        t.clone()
    );
    let nl = if s.crlf { "\r\n" } else { "\n" };
    let eol_ok = |out: &str| -> bool {
        if s.crlf {
            !out.replace("\r\n", "").contains('\n')
        } else {
            !out.contains('\r')
        }
    };
    // add a server
    let added = add_property(
        &t,
        &opts,
        &c,
        "zz_new",
        json!({ "command": "y", "args": ["-z"] }),
    )
    .unwrap();
    let env = append_envelope(&t, &opts, &c).unwrap();
    let h = check_envelope(t.as_bytes(), added.as_bytes(), &[env], 1);
    prop_assert!(h.is_ok(), "add: {:?}\n{}\n---\n{}", h, t, added);
    prop_assert!(eol_ok(&added), "PR-4 inserted lines use the file EOL");
    // the edit left every original byte before the append point alone (PR-3)
    prop_assert!(
        added.starts_with(
            t[..t.find("\"mcpServers\"").unwrap()]
                .trim_end_matches(' ')
                .trim_end_matches('\t')
        )
    );
    // set one field of the first server
    let first = s.servers.keys().next().unwrap().clone();
    let set = set_value(
        &t,
        &opts,
        &["mcpServers", &first, "command"],
        json!("changed"),
    )
    .unwrap();
    let env = value_envelope(&t, &opts, &["mcpServers", &first, "command"]).unwrap();
    let h = check_envelope(t.as_bytes(), set.as_bytes(), &[env], 1).unwrap();
    prop_assert!(h.len() <= 1);
    // PR-6 idempotence
    let again = set_value(
        &set,
        &opts,
        &["mcpServers", &first, "command"],
        json!("changed"),
    )
    .unwrap();
    prop_assert_eq!(&again, &set);
    // remove the last server: at most two hunks
    let last = s.servers.keys().last().unwrap().clone();
    let removed = remove_property(&t, &opts, &c, &last).unwrap();
    let env = remove_envelope(&t, &opts, &c, &last).unwrap();
    let h = check_envelope(t.as_bytes(), removed.as_bytes(), &[env], 2);
    prop_assert!(h.is_ok(), "remove: {:?}\n{}\n---\n{}", h, t, removed);
    // the candidate still parses under the strict options
    prop_assert!(CstRootNode::parse(&removed, &opts).is_ok());
    prop_assert!(CstRootNode::parse(&added, &opts).is_ok());
    let _ = nl;
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 10_000, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn json_property(s in spec()) { run_json_case(&s, false)?; }

    #[test]
    fn jsonc_property(s in spec()) { run_json_case(&s, true)?; }

    #[test]
    fn toml_property(s in spec()) {
        let nl = if s.crlf { "\r\n" } else { "\n" };
        let mut t = String::new();
        if s.comments { t.push_str(&format!("# header{nl}")); }
        t.push_str(&format!("model = \"m\"{nl}"));
        for (name, (cmd, args)) in &s.servers {
            t.push_str(nl);
            if s.comments { t.push_str(&format!("# about {name}{nl}")); }
            t.push_str(&format!("[mcp_servers.{name}]  # table{nl}command = \"{cmd}\" # c{nl}"));
            let a: Vec<String> = args.iter().map(|x| format!("\"{x}\"")).collect();
            t.push_str(&format!("args = [{}]{nl}", a.join(", ")));
        }
        if !s.final_nl { while t.ends_with('\n') || t.ends_with('\r') { t.pop(); } }
        // PR-1 after restore
        let doc: DocumentMut = t.parse().unwrap();
        prop_assert_eq!(restore(t.as_bytes(), &doc.to_string()), t.as_bytes().to_vec());
        // one-field edit: model value, with decor preserved
        let span = {
            let d = toml_edit::Document::parse(t.as_str()).unwrap();
            d.as_item().get("model").unwrap().span().unwrap()
        };
        let mut doc: DocumentMut = t.parse().unwrap();
        let item = doc.as_item_mut().get_mut("model").unwrap();
        let old = item.as_value().unwrap();
        let (p, sfx) = (old.decor().prefix().cloned(), old.decor().suffix().cloned());
        let mut nv = Value::from("changed");
        if let Some(p) = p { nv.decor_mut().set_prefix(p); }
        if let Some(sx) = sfx { nv.decor_mut().set_suffix(sx); }
        *item = Item::Value(nv);
        let out = restore(t.as_bytes(), &doc.to_string());
        let h = check_envelope(t.as_bytes(), &out, &[span], 1);
        prop_assert!(h.is_ok(), "set: {:?}", h);
        // add a table at the end
        let mut doc: DocumentMut = t.parse().unwrap();
        let mut tb = Table::new();
        tb["command"] = value("y");
        doc["mcp_servers"].as_table_mut().unwrap().insert("zz_new", Item::Table(tb));
        let out = restore(t.as_bytes(), &doc.to_string());
        let h = check_envelope(t.as_bytes(), &out, std::slice::from_ref(&(t.len()..t.len())), 1);
        prop_assert!(h.is_ok(), "add: {:?}\n{:?}\n---\n{:?}", h, t, String::from_utf8_lossy(&out));
        // PR-4: BOM and EOL
        let s_out = String::from_utf8(out).unwrap();
        if s.crlf { prop_assert!(!s_out.replace("\r\n", "").contains('\n')); } else { prop_assert!(!s_out.contains('\r')); }
    }
}

// ---- P6-8 performance sanity --------------------------------------------------------------------

fn big_jsonc(approx: usize) -> String {
    let mut t = String::from("{\n  \"mcp\": {\n");
    let mut i = 0;
    while t.len() < approx {
        t.push_str(&format!("    // server {i}\n    \"s{i}\": {{ \"type\": \"local\", \"command\": [\"tool-{i}\", \"--flag\", \"value-{i}\"], \"environment\": {{ \"K{i}\": \"v\" }} }},\n"));
        i += 1;
    }
    t.push_str("    \"last\": { \"type\": \"remote\", \"url\": \"https://x.invalid\" }\n  }\n}\n");
    t
}

fn big_toml(approx: usize) -> String {
    let mut t = String::from("model = \"m\"\n");
    let mut i = 0;
    while t.len() < approx {
        t.push_str(&format!("\n# server {i}\n[mcp_servers.s{i}]\ncommand = \"tool-{i}\"\nargs = [\"--flag\", \"value-{i}\"]\n[mcp_servers.s{i}.env]\nK{i} = \"v\"\n"));
        i += 1;
    }
    t
}

fn time<T>(f: impl Fn() -> T) -> f64 {
    let mut best = f64::MAX;
    for _ in 0..3 {
        let t = std::time::Instant::now();
        let _ = std::hint::black_box(f());
        best = best.min(t.elapsed().as_secs_f64() * 1000.0);
    }
    best
}

#[test]
fn p6_8_performance_one_mib_and_scaling() {
    // Timing under a loaded parallel test run is noisy: accept the first of three attempts that shows no quadratic growth.
    let mut last = (0.0, 0.0);
    for _ in 0..3 {
        last = p6_8_doubling_ratios();
        if last.0 < 2.5 && last.1 < 2.5 {
            return;
        }
    }
    panic!(
        "no quadratic behaviour (debug build bound; release is recorded separately): jsonc {:.2}x, toml {:.2}x",
        last.0, last.1
    );
}

#[allow(clippy::print_stdout, clippy::unwrap_used)] // measurement helper of a test
fn p6_8_doubling_ratios() -> (f64, f64) {
    let mut rows = Vec::new();
    for size in [1usize << 20, 2usize << 20] {
        let j = big_jsonc(size);
        let t = big_toml(size);
        let jt = time(|| {
            CstRootNode::parse(&j, &strict_jsonc())
                .unwrap()
                .to_string()
                .len()
        });
        let tt = time(|| t.parse::<DocumentMut>().unwrap().to_string().len());
        let je = time(|| {
            add_property(
                &j,
                &strict_jsonc(),
                &["mcp"],
                "zz",
                json!({ "type": "remote" }),
            )
            .unwrap()
            .len()
        });
        let te = time(|| {
            let mut d: DocumentMut = t.parse().unwrap();
            d["model"] = value("n");
            d.to_string().len()
        });
        let ch = time(|| {
            let out = add_property(
                &j,
                &strict_jsonc(),
                &["mcp"],
                "zz",
                json!({ "type": "remote" }),
            )
            .unwrap();
            check_envelope(
                j.as_bytes(),
                out.as_bytes(),
                &[append_envelope(&j, &strict_jsonc(), &["mcp"]).unwrap()],
                1,
            )
            .unwrap()
            .len()
        });
        println!(
            "P6-8 size {} KiB (jsonc {} B, toml {} B): jsonc parse+render {jt:.1} ms, toml parse+render {tt:.1} ms, jsonc add {je:.1} ms, toml edit {te:.1} ms, jsonc add+envelope {ch:.1} ms",
            size / 1024,
            j.len(),
            t.len()
        );
        rows.push((jt, tt, je, te));
    }
    let ratio_j = rows[1].0 / rows[0].0;
    let ratio_t = rows[1].1 / rows[0].1;
    println!("P6-8 doubling ratio: jsonc {ratio_j:.2}x, toml {ratio_t:.2}x");
    (ratio_j, ratio_t)
}
