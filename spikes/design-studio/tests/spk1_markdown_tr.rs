// SPK-1 headless items: the Markdown transform (AMS-Q25) on skill files and a generated 200 KB file,
// and @tr() in a build (AMS-Q27). StyledText is rendered by the software renderer in a harness window.
mod common;
use ams_design_studio::headless as h;
use common::*;
use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use slint::ComponentHandle;
use std::time::Instant;

slint::slint! {
    #[edition = "1.19"]
    import { ScrollView } from "std-widgets.slint";
    export component MdView inherits Window {
        in property <styled-text> body;
        in property <string> label;
        width: 720px;
        height: 480px;
        ScrollView {
            accessible-role: AccessibleRole.text;
            accessible-label: root.label;
            StyledText { text: root.body; width: 700px; }
        }
    }
    export component TrView inherits Window {
        in property <int> n: 3;
        out property <string> one: @tr("Review before writing");
        out property <string> many: @tr("{n} file will change" | "{n} files will change" % root.n);
        out property <string> ctx: @tr("Menu" => "Apply");
        Text { text: root.one; }
    }
}

/// Markdown subset StyledText accepts (bold, italic, strike, code, links, lists). Everything else is
/// rewritten: headings to a bold paragraph, code blocks to plain lines with hard breaks, tables to plain rows,
/// block quotes, images and raw HTML to text.
fn transform(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut opts = Options::empty();
    opts.insert(Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH);
    let esc = |s: &str| -> String {
        let mut o = String::with_capacity(s.len());
        for c in s.chars() {
            if "\\`*_{}[]<>()#+-.!|~".contains(c) { o.push('\\'); }
            o.push(c);
        }
        o
    };
    let mut in_code = false;
    let mut in_head = false;
    let mut list_depth = 0usize;
    let mut ordered: Vec<Option<u64>> = Vec::new();
    let mut in_cell = 0usize;
    let mut links: Vec<String> = Vec::new();
    let mut row_cells = 0usize;
    for ev in Parser::new_ext(src.trim_start_matches('\u{feff}'), opts) {
        match ev {
            Event::Start(Tag::Heading { level, .. }) => { in_head = true; out.push_str(if level == HeadingLevel::H1 { "\n**" } else { "\n**" }); }
            Event::End(TagEnd::Heading(_)) => { in_head = false; out.push_str("**\n\n"); }
            Event::Start(Tag::CodeBlock(_)) => { in_code = true; out.push('\n'); }
            Event::End(TagEnd::CodeBlock) => { in_code = false; out.push_str("\n\n"); }
            Event::Start(Tag::Paragraph) => {}
            Event::End(TagEnd::Paragraph) => out.push_str("\n\n"),
            Event::Start(Tag::List(first)) => { list_depth += 1; ordered.push(first); }
            Event::End(TagEnd::List(_)) => { list_depth -= 1; ordered.pop(); out.push('\n'); }
            Event::Start(Tag::Item) => {
                out.push_str(&"  ".repeat(list_depth.saturating_sub(1)));
                match ordered.last_mut() { Some(Some(n)) => { out.push_str(&format!("{n}. ")); *n += 1; } _ => out.push_str("- ") }
            }
            Event::End(TagEnd::Item) => out.push('\n'),
            Event::Start(Tag::Emphasis) | Event::End(TagEnd::Emphasis) => out.push('*'),
            Event::Start(Tag::Strong) | Event::End(TagEnd::Strong) => out.push_str("**"),
            Event::Start(Tag::Strikethrough) | Event::End(TagEnd::Strikethrough) => out.push_str("~~"),
            Event::Start(Tag::Link { dest_url, .. }) => { links.push(dest_url.to_string()); out.push('['); }
            Event::End(TagEnd::Link) => { let u = links.pop().unwrap_or_default(); out.push_str(&format!("]({})", u.replace(')', "%29").replace(' ', "%20"))); }
            Event::Start(Tag::Image { .. }) | Event::End(TagEnd::Image) => {}
            Event::Start(Tag::BlockQuote(_)) | Event::End(TagEnd::BlockQuote(_)) => {}
            Event::Start(Tag::Table(_)) => out.push('\n'),
            Event::End(TagEnd::Table) => out.push('\n'),
            Event::Start(Tag::TableHead) | Event::Start(Tag::TableRow) => row_cells = 0,
            Event::End(TagEnd::TableHead) | Event::End(TagEnd::TableRow) => out.push_str("\n\n"),
            Event::Start(Tag::TableCell) => { in_cell += 1; if row_cells > 0 { out.push_str(" \\| "); } row_cells += 1; }
            Event::End(TagEnd::TableCell) => in_cell -= 1,
            Event::Text(t) => {
                if in_code {
                    for (i, l) in t.lines().enumerate() { if i > 0 { out.push_str("  \n"); } out.push_str("\u{a0}\u{a0}"); out.push_str(&esc(l)); }
                } else { out.push_str(&esc(&t)); }
            }
            Event::Code(t) => { out.push('`'); out.push_str(&t.replace('`', "'")); out.push('`'); }
            Event::Html(t) | Event::InlineHtml(t) => out.push_str(&esc(&t)),
            Event::SoftBreak => out.push(' '),
            Event::HardBreak => out.push_str("  \n"),
            Event::Rule => out.push_str("\u{2014}\u{2014}\u{2014}\n\n"),
            _ => {}
        }
        let _ = (in_head, in_cell);
    }
    out
}

fn show<T>(r: &Result<T, impl std::fmt::Display>) -> String {
    match r {
        Ok(_) => "ok".to_string(),
        Err(e) => {
            let s = e.to_string();
            let n = s.lines().count();
            let first = s.lines().next().unwrap_or("");
            let mut kinds: Vec<&str> = s.lines().collect();
            kinds.sort();
            kinds.dedup();
            format!("error, {n} message line(s), {} distinct: first \"{first}\"; kinds {:?}", kinds.len(), kinds)
        }
    }
}

fn fixture(rel: &str) -> String {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).expect("repository root");
    let p = root.join("fixtures").join("clients").join(rel);
    String::from_utf8(std::fs::read(&p).unwrap_or_else(|_| panic!("fixture {rel}"))).unwrap()
}

/// A skill-shaped Markdown document of about `kb` kilobytes: front matter, headings, lists, tables, fenced blocks, links.
fn generated(kb: usize) -> String {
    let mut s = String::from("---\nname: ams-big-skill\ndescription: Generated document for the preview limits.\n---\n\n# Big skill\n\n");
    let mut i = 0;
    while s.len() < kb * 1024 {
        i += 1;
        s.push_str(&format!("## Section {i}\n\nA paragraph with **bold**, *italic*, ~~strike~~, `inline code` and a [link](https://example.invalid/{i}). Second sentence to give the paragraph some width so wrapping happens at the preview width.\n\n- item one of section {i}\n- item two with `code`\n  - nested item\n\n1. first step\n2. second step\n\n| Column A | Column B | Column C |\n|---|---|---|\n| a{i} | b{i} | c{i} |\n| long cell text here | more | end |\n\n```bash\nams scan --section {i}\nams compare --left a --right b\n```\n\n> quoted note for section {i}\n\n---\n\n"));
    }
    s
}

#[test]
fn spk1_markdown_transform() {
    let mut r = Rec::new("spk1-markdown");
    h::init();
    let files = [
        ("kilo valid skill", "kilo/skill/cases/valid/home/.kilo/skills/ams-valid-skill/SKILL.md"),
        ("kilo shell-placeholder skill", "kilo/skill/cases/shell-placeholder/home/.kilo/skills/ams-shell-skill/SKILL.md"),
        ("copilot-vscode user-invocable-flags skill", "copilot-vscode/skill/cases/user-invocable-flags/home/.copilot/skills/ams-flags-skill/SKILL.md"),
        ("kiro bom-prefixed skill", "kiro/skill/cases/bom-prefixed/kiro-home/skills/ams-bom-skill/SKILL.md"),
    ];
    for (name, rel) in files {
        let src = fixture(rel);
        let t = transform(&src);
        let direct = slint::StyledText::from_markdown(&src);
        let via = slint::StyledText::from_markdown(&t);
        r.note(format!("{name}: {} bytes; direct from_markdown {}; after transform {}", src.len(), show(&direct), show(&via)));
        r.check("P1.7", via.is_ok(), &format!("{name}: the transformed text is accepted by StyledText::from_markdown"));
    }
    // generated documents
    for kb in [20usize, 200] {
        let src = generated(kb);
        let t0 = Instant::now();
        let t = transform(&src);
        let tt = t0.elapsed();
        let direct = slint::StyledText::from_markdown(&src);
        let t1 = Instant::now();
        let via = slint::StyledText::from_markdown(&t);
        let tm = t1.elapsed();
        r.note(format!("generated {} KB ({} bytes): direct from_markdown {}", src.len() / 1024, src.len(), show(&direct)));
        r.note(format!("  transform {:.1} ms -> {} bytes; from_markdown on the result {:.1} ms: {}", tt.as_secs_f64() * 1000.0, t.len(), tm.as_secs_f64() * 1000.0, show(&via)));
        r.check("P1.7", via.is_ok(), &format!("{kb} KB generated document is accepted after the transform"));
        if let Ok(styled) = via {
            let ui = MdView::new().unwrap();
            ui.set_body(styled);
            ui.set_label("Skill preview".into());
            ui.show().unwrap();
            let t2 = Instant::now();
            let buf = ui.window().take_snapshot().unwrap();
            r.note(format!("  first software render of the {kb} KB preview (720 x 480 window, layout of the whole text included): {:.0} ms, {}x{}", t2.elapsed().as_secs_f64() * 1000.0, buf.width(), buf.height()));
            let sv = i_slint_backend_testing::ElementHandle::find_by_accessible_label(&ui, "Skill preview").next().unwrap();
            let mut ms = Vec::new();
            for _ in 0..10 {
                let t3 = Instant::now();
                sv.scroll(0.0, -120.0);
                let _ = ui.window().take_snapshot().unwrap();
                ms.push(t3.elapsed().as_secs_f64() * 1000.0);
            }
            ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
            r.note(format!("  10 wheel notches plus a render each: median {:.0} ms, max {:.0} ms", ms[5], ms[9]));
        }
    }
    // per-construct acceptance: which Markdown pieces StyledText rejects before the transform
    for (what, md) in [
        ("heading", "# Title"), ("bold", "**b**"), ("inline code", "`c`"), ("link", "[a](https://example.invalid)"),
        ("unordered list", "- a\n- b"), ("nested list", "- a\n  - b"), ("ordered list", "1. a\n2. b"),
        ("fenced code", "```\nx\n```"), ("table", "| a | b |\n|---|---|\n| 1 | 2 |"), ("block quote", "> q"),
        ("rule", "---"), ("image", "![alt](x.png)"), ("html", "<div>x</div>"), ("hard break", "a  \nb"),
    ] {
        let res = slint::StyledText::from_markdown(md);
        r.note(format!("raw {what:<14} -> {}", show(&res)));
    }
    r.finish();
}

#[test]
fn spk1_tr_in_a_build() {
    let mut r = Rec::new("spk1-tr");
    h::init();
    let ui = TrView::new().unwrap();
    r.eq("TR", ui.get_one().to_string(), "Review before writing".to_string(), "@tr() without a catalogue returns the source string");
    r.eq("TR", ui.get_many().to_string(), "3 files will change".to_string(), "plural form for n = 3");
    ui.set_n(1);
    r.eq("TR", ui.get_many().to_string(), "1 file will change".to_string(), "singular form for n = 1");
    r.eq("TR", ui.get_ctx().to_string(), "Apply".to_string(), "context form");
    let used = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/ui")).unwrap().filter_map(|e| e.ok()).filter(|e| std::fs::read_to_string(e.path()).map(|s| s.contains("@tr(")).unwrap_or(false)).count();
    r.note(format!("the design sketch itself uses @tr() in {used} of its 14 .slint files (string literals only); the harness above proves the macro compiles on 1.19.1"));
    r.finish();
}
