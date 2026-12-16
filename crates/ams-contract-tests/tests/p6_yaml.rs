//! SPK-6 proof P6-4: front-matter splitter (FM-1), saphyr MarkedYaml, cases Y1 to Y15, and the
//! pulldown-cmark cross-check over every Markdown fixture.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;

use ams_contract_tests::frontmatter::{Close, Eol, FrontMatter, MAX_BLOCK, split};
use pulldown_cmark::{Event, Options, Parser, Tag};
use saphyr::{LoadableYamlNode, MarkedYaml, Scalar, YamlData};
use std::ops::Range;

/// The YAML block of `bytes` as text, plus its range, or `None`.
fn block(bytes: &[u8]) -> Option<(String, Range<usize>)> {
    match split(bytes) {
        FrontMatter::Parsed { yaml_range, .. } => Some((
            String::from_utf8_lossy(&bytes[yaml_range.clone()]).into_owned(),
            yaml_range,
        )),
        _ => None,
    }
}

/// Top-level string scalars by key, with the scalar's span (character index and byte index).
fn scalars(yaml: &str) -> Vec<(String, String, Range<usize>)> {
    let docs = MarkedYaml::load_from_str(yaml).unwrap();
    let mut out = Vec::new();
    if let Some(YamlData::Mapping(m)) = docs.first().map(|d| &d.data) {
        for (k, v) in m.iter() {
            if let (YamlData::Value(Scalar::String(ks)), YamlData::Value(Scalar::String(vs))) =
                (&k.data, &v.data)
            {
                out.push((
                    ks.to_string(),
                    vs.to_string(),
                    v.span.start.index()..v.span.end.index(),
                ));
            }
        }
    }
    out
}

#[test]
fn y1_bom_before_front_matter() {
    let mut b = vec![0xEF, 0xBB, 0xBF];
    b.extend_from_slice(b"---\nname: a\ndescription: d\n---\nbody\n");
    let FrontMatter::Parsed {
        bom,
        yaml_range,
        body_start,
        ..
    } = split(&b)
    else {
        panic!("not parsed")
    };
    assert!(
        bom,
        "warning bom_before_front_matter is raised from this flag"
    );
    assert_eq!(&b[yaml_range], b"name: a\ndescription: d\n");
    assert_eq!(&b[body_start..], b"body\n");
}

#[test]
fn y2_crlf_gives_the_same_values() {
    let lf = b"---\nname: a\ndescription: d\n---\nbody\n".to_vec();
    let crlf = String::from_utf8(lf.clone())
        .unwrap()
        .replace('\n', "\r\n")
        .into_bytes();
    let (a, _) = block(&lf).unwrap();
    let (b, _) = block(&crlf).unwrap();
    let names = |y: &str| {
        scalars(y)
            .into_iter()
            .map(|(k, v, _)| (k, v))
            .collect::<Vec<_>>()
    };
    assert_eq!(names(&a), names(&b));
    assert!(matches!(
        split(&crlf),
        FrontMatter::Parsed {
            eol_dominant: Eol::Crlf,
            ..
        }
    ));
    assert!(matches!(
        split(&lf),
        FrontMatter::Parsed {
            eol_dominant: Eol::Lf,
            ..
        }
    ));
}

#[test]
fn y3_dots_close() {
    let b = b"---\nname: a\n...\nbody\n";
    assert!(matches!(
        split(b),
        FrontMatter::Parsed {
            close: Close::Dots,
            ..
        }
    ));
}

#[test]
fn y4_unterminated() {
    assert!(matches!(
        split(b"---\nname: a\nbody\n"),
        FrontMatter::Unterminated { .. }
    ));
    // text that starts with something else, a leading blank line, and an opening line with extra text
    assert_eq!(split(b"\n---\nname: a\n---\n"), FrontMatter::None);
    assert_eq!(split(b"--- x\nname: a\n---\n"), FrontMatter::None);
    assert_eq!(split(b"---"), FrontMatter::None);
    assert_eq!(split(b""), FrontMatter::None);
}

#[test]
fn y5_empty_block() {
    let b = b"---\n---\nbody\n";
    let FrontMatter::Parsed { yaml_range, .. } = split(b) else {
        panic!()
    };
    assert!(yaml_range.is_empty());
    assert!(
        scalars("").is_empty(),
        "no name or description: the skill is malformed (TST-14)"
    );
}

#[test]
fn y6_unquoted_glob_is_a_yaml_error() {
    let bad = MarkedYaml::load_from_str("applyTo: **\n");
    let ok = MarkedYaml::load_from_str("applyTo: \"**\"\n");
    println!(
        "Y6 unquoted `**`: {:?}",
        bad.as_ref().map(|d| d.len()).map_err(|e| e.to_string())
    );
    assert!(
        bad.is_err(),
        "plain scalar cannot start with `*` (alias indicator)"
    );
    assert_eq!(scalars("applyTo: \"**\"\n")[0].1, "**");
    assert!(ok.is_ok());
}

#[test]
fn y7_extension_block_is_preserved_on_copy() {
    let b = b"---\nname: a\ndescription: d\nx-ext:\n  mode: fast\n  list: [1, 2]\n---\nbody\n";
    let copy = b.to_vec();
    assert_eq!(copy, b);
    let (y, _) = block(b).unwrap();
    assert!(y.contains("x-ext:\n  mode: fast"));
}

#[test]
fn y8_marker_unit_and_span_splice_for_non_ascii() {
    let y = "description: \"é é é\"\nname: café\nz: 1\n";
    let s = scalars(y);
    let (_, v, span) = s.iter().find(|(k, _, _)| k == "name").unwrap().clone();
    assert_eq!(v, "café");
    // is the marker index a character index or a byte index?
    let byte_start = y.find("café").unwrap();
    let char_start = y[..byte_start].chars().count();
    println!(
        "Y8 marker start {} / end {}; byte start {byte_start}; char start {char_start}",
        span.start, span.end
    );
    let is_chars = span.start == char_start && span.start != byte_start;
    let is_bytes = span.start == byte_start;
    println!(
        "Y8 marker index counts: {}",
        if is_chars {
            "characters"
        } else if is_bytes {
            "bytes"
        } else {
            "neither"
        }
    );
    // splice by converting the index to a byte offset with the unit that was measured
    let to_byte = |idx: usize| -> usize {
        if is_chars {
            y.char_indices().nth(idx).map_or(y.len(), |(b, _)| b)
        } else {
            idx
        }
    };
    let (a, b) = (to_byte(span.start), to_byte(span.end));
    let out = format!("{}{}{}", &y[..a], "cafe2", &y[b..]);
    assert_eq!(out, "description: \"é é é\"\nname: cafe2\nz: 1\n");
    let hunks = ams_contract_tests::envelope::changed_ranges(y.as_bytes(), out.as_bytes());
    assert_eq!(hunks.len(), 1);
    assert!(
        is_chars,
        "expected the marker to count characters; if bytes, record it and simplify the conversion"
    );
}

#[test]
fn y9_comment_inside_block_survives_a_splice() {
    let y = "name: a # keep\n# whole line\ndescription: d\n";
    let (_, _, span) = scalars(y)
        .into_iter()
        .find(|(k, _, _)| k == "description")
        .unwrap();
    let out = format!("{}{}{}", &y[..span.start], "e", &y[span.end..]);
    assert_eq!(out, "name: a # keep\n# whole line\ndescription: e\n");
}

#[test]
fn y10_duplicate_top_level_key() {
    let r = MarkedYaml::load_from_str("name: a\nname: b\n");
    match &r {
        Ok(d) => println!(
            "Y10 saphyr accepts duplicate keys, mapping has {} keys",
            match &d[0].data {
                YamlData::Mapping(m) => m.len(),
                _ => 0,
            }
        ),
        Err(e) => println!("Y10 saphyr rejects duplicate keys: {e}"),
    }
    // detection that does not depend on the parser: count keys with the same name at column 0
    let dup = {
        let mut seen = std::collections::BTreeSet::new();
        "name: a\nname: b\n"
            .lines()
            .filter_map(|l| l.split_once(':'))
            .any(|(k, _)| !seen.insert(k.to_owned()))
    };
    assert!(dup);
}

#[test]
fn y11_yaml_1_2_core_schema_booleans() {
    let s = scalars("name: on\nother: yes\n");
    println!("Y11 scalars: {s:?}");
    let d = MarkedYaml::load_from_str("name: on\nother: yes\nflag: true\n").unwrap();
    let YamlData::Mapping(m) = &d[0].data else {
        panic!()
    };
    for (k, v) in m.iter() {
        println!("Y11 key {:?} -> {:?}", k.data, v.data);
    }
    assert_eq!(
        scalars("name: on\n")[0].1,
        "on",
        "`on` is a string under the YAML 1.2 core schema"
    );
}

#[test]
fn y12_aliases_and_alias_bomb() {
    let small = "a: &x hello\nb: *x\n";
    let r = MarkedYaml::load_from_str(small).unwrap();
    println!(
        "Y12 small alias: {:?}",
        match &r[0].data {
            YamlData::Mapping(m) => m
                .iter()
                .map(|(k, v)| format!("{:?}={:?}", k.data, v.data))
                .collect::<Vec<_>>(),
            _ => vec![],
        }
    );
    // alias bomb: nine levels of ten-fold expansion
    let mut bomb = String::from("l0: &l0 [x, x, x, x, x, x, x, x, x, x]\n");
    for i in 1..=9 {
        let p = i - 1;
        bomb.push_str(&format!(
            "l{i}: &l{i} [{}]\n",
            vec![format!("*l{p}"); 10].join(", ")
        ));
    }
    let t = std::time::Instant::now();
    let r = MarkedYaml::load_from_str(&bomb);
    let el = t.elapsed();
    println!(
        "Y12 bomb: ok={} in {:?} (input {} bytes)",
        r.is_ok(),
        el,
        bomb.len()
    );
    assert!(el.as_millis() < 5000, "bounded time");
    // the adapter rule: any alias token is rejected before parsing. A byte scan of unquoted `*name`:
    assert!(has_alias_token(small));
    assert!(has_alias_token(&bomb));
    assert!(!has_alias_token("name: \"a * b\"\ndescription: 2 * 3\n"));
}

/// Alias rule of FM-1: reject any `*anchor` outside quotes and comments. A conservative scan.
fn has_alias_token(y: &str) -> bool {
    for line in y.lines() {
        let mut in_s = false;
        let mut in_d = false;
        let b: Vec<char> = line.chars().collect();
        for (i, c) in b.iter().enumerate() {
            match c {
                '\'' if !in_d => in_s = !in_s,
                '"' if !in_s => in_d = !in_d,
                '#' if !in_s && !in_d && (i == 0 || b[i - 1] == ' ') => break,
                '*' if !in_s
                    && !in_d
                    && (i == 0 || matches!(b[i - 1], ' ' | '[' | ',' | '{' | ':'))
                    && b.get(i + 1)
                        .is_some_and(|n| n.is_alphanumeric() || *n == '_') =>
                {
                    return true;
                }
                _ => {}
            }
        }
    }
    false
}

#[test]
fn y13_size_cap() {
    fn doc(total_block: usize) -> Vec<u8> {
        // block length counted from the opening `---` to the end of the closing `---`
        let mut s = String::from("---\n");
        let filler = total_block - "---\n".len() - "\n---".len();
        s.push_str("k: ");
        s.push_str(&"a".repeat(filler - 3));
        s.push_str("\n---\nbody\n");
        s.into_bytes()
    }
    assert!(
        matches!(split(&doc(MAX_BLOCK - 1)), FrontMatter::Parsed { .. }),
        "65 535 bytes parses"
    );
    assert!(
        matches!(split(&doc(MAX_BLOCK)), FrontMatter::Parsed { .. }),
        "65 536 bytes is the limit and parses"
    );
    assert!(
        matches!(split(&doc(MAX_BLOCK + 1)), FrontMatter::TooLarge { .. }),
        "65 537 bytes is too large"
    );
    // an unterminated huge block is TooLarge, not Unterminated
    let mut huge = b"---\n".to_vec();
    huge.extend(std::iter::repeat_n(b'a', MAX_BLOCK * 2));
    assert!(matches!(split(&huge), FrontMatter::TooLarge { .. }));
}

#[test]
fn y14_fenced_dashes_in_the_body_are_not_front_matter() {
    let b = b"---\nname: a\n---\nbody\n\n```\n---\nnot a block\n---\n```\n";
    let FrontMatter::Parsed {
        yaml_range,
        body_start,
        ..
    } = split(b)
    else {
        panic!()
    };
    assert_eq!(&b[yaml_range], b"name: a\n");
    assert!(b[body_start..].starts_with(b"body\n"));
}

#[test]
fn y15_steering_file_match_without_pattern() {
    let b = b"---\ninclusion: fileMatch\n---\nbody\n";
    let (y, _) = block(b).unwrap();
    let s = scalars(&y);
    let mode = s
        .iter()
        .find(|(k, _, _)| k == "inclusion")
        .map(|(_, v, _)| v.as_str());
    let pattern = s.iter().find(|(k, _, _)| k == "fileMatchPattern");
    assert_eq!(mode, Some("fileMatch"));
    assert!(
        pattern.is_none(),
        "warning: missing activation field (TST-19)"
    );
}

// ---- cross-check against pulldown-cmark over every Markdown fixture --------------------------------

fn all_markdown() -> Vec<std::path::PathBuf> {
    fn walk(d: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(d).unwrap().filter_map(|e| e.ok()) {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "md") {
                out.push(p);
            }
        }
    }
    let mut v = Vec::new();
    walk(&common::fixtures(), &mut v);
    v.sort();
    v
}

#[test]
fn cross_check_with_pulldown_cmark_on_all_markdown_fixtures() {
    let (mut checked, mut agree, mut bom_files, mut disagreements) = (0, 0, 0, Vec::new());
    for p in all_markdown() {
        let b = std::fs::read(&p).unwrap();
        let text = String::from_utf8_lossy(&b).into_owned();
        let sp = split(&b);
        let bom = matches!(
            sp,
            FrontMatter::Parsed { bom: true, .. }
                | FrontMatter::Unterminated { bom: true }
                | FrontMatter::TooLarge { bom: true }
        );
        if b.starts_with(&[0xEF, 0xBB, 0xBF]) {
            bom_files += 1;
        }
        let _ = bom;
        let opts = Options::ENABLE_YAML_STYLE_METADATA_BLOCKS;
        let md_range = Parser::new_ext(&text, opts)
            .into_offset_iter()
            .find_map(|(e, r)| matches!(e, Event::Start(Tag::MetadataBlock(_))).then_some(r));
        checked += 1;
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        match (&sp, &md_range) {
            (
                FrontMatter::Parsed {
                    bom: false,
                    yaml_range,
                    ..
                },
                Some(r),
            ) => {
                // pulldown reports the whole block, from the opening `---` to the end of the closing
                // delimiter (EOL excluded); the splitter reports the content between the delimiter lines
                if r.start == 0 && r.end == yaml_range.end + 3 {
                    agree += 1
                } else {
                    disagreements.push(format!("{name}: splitter {yaml_range:?}, pulldown {r:?}"))
                }
            }
            (FrontMatter::None | FrontMatter::Unterminated { .. }, None) => agree += 1,
            (FrontMatter::Parsed { bom: true, .. }, r) => {
                println!("BOM file {name}: splitter parsed, pulldown {r:?}")
            }
            (a, b2) => disagreements.push(format!("{name}: splitter {a:?}, pulldown {b2:?}")),
        }
    }
    println!(
        "cross-check: {checked} files, {agree} agree, {bom_files} with BOM, disagreements: {disagreements:#?}"
    );
    assert!(checked > 20);
    assert!(disagreements.is_empty());
}
