//! Contrast pairs that only the write screens introduce, read from the `Tokens` global in each colour
//! set and checked with the WCAG 2.x formula (A11Y-5, A11Y-7): text on the diff row backgrounds,
//! line numbers, the kept-comment label, the warning text under the diff and the sheet surface, and the
//! focus ring of the raw diff pane. Text needs 4.5:1, a glyph or an edge 3:1.

use super::contrast::ratio;
use super::harness::{Config, Rig, init};
use crate::generated::Tokens;
use slint::{Color, ComponentHandle};

#[test]
fn the_write_screens_contrast_pairs_hold_in_every_colour_set() {
    init();
    let rig = Rig::open(Default::default(), &Config::default());
    let t = rig.ui.global::<Tokens>();
    let mut fails = Vec::new();
    let mut pairs = 0usize;
    let mut tightest: Vec<(f64, String)> = Vec::new();
    for (set, over, hc) in [("dark", 2, false), ("light", 1, false), ("hc", 2, true)] {
        t.set_scheme_override(over);
        t.set_high_contrast(hc);
        let mut check = |name: String, a: Color, b: Color, need: f64| {
            let r = ratio(a, b);
            pairs += 1;
            tightest.push((r, format!("{set} {name} {r:.2}")));
            if r + 1e-9 < need {
                fails.push(format!("{set}: {name} = {r:.2} < {need}"));
            }
        };
        // a diff row is drawn on one of these backgrounds; its text, its sign and its numbers must read on all of them
        let rows = [
            ("diff-add", t.get_diff_add()),
            ("diff-del", t.get_diff_del()),
            ("diff-chg", t.get_diff_chg()),
            ("diff-keep", t.get_diff_keep()),
            ("pin-tint (redacted row)", t.get_pin_tint()),
            ("link-tint (kept comment row)", t.get_link_tint()),
            ("inset (pane floor, padding)", t.get_inset()),
        ];
        for (rn, rc) in rows {
            check(format!("text on {rn}"), t.get_text(), rc, 4.5);
            check(format!("text-2 on {rn}"), t.get_text_2(), rc, 4.5);
            check(
                format!("text-muted (line numbers) on {rn}"),
                t.get_text_muted(),
                rc,
                4.5,
            );
        }
        check(
            "link (comment kept) on link-tint".into(),
            t.get_link(),
            t.get_link_tint(),
            4.5,
        );
        // the cut-diff note and the warning callouts sit on the page floor, the panel and the sheet
        for (sn, sc) in [
            ("base", t.get_base()),
            ("panel", t.get_panel()),
            ("raised", t.get_raised()),
        ] {
            check(format!("warn text on {sn}"), t.get_warn(), sc, 4.5);
            check(format!("danger text on {sn}"), t.get_danger(), sc, 4.5);
            check(format!("ok glyph on {sn}"), t.get_ok(), sc, 3.0);
            check(format!("accent glyph on {sn}"), t.get_accent(), sc, 3.0);
            check(format!("text-muted on {sn}"), t.get_text_muted(), sc, 4.5);
        }
        // the sheet is drawn on `raised`: its text roles, links and the apply button's kinds
        for (tn, tc) in [
            ("text", t.get_text()),
            ("text-2", t.get_text_2()),
            ("link", t.get_link()),
        ] {
            check(format!("{tn} on raised (sheet)"), tc, t.get_raised(), 4.5);
        }
        check(
            "danger on danger-tint (Restore snapshot)".into(),
            t.get_danger(),
            t.get_danger_tint(),
            4.5,
        );
        check(
            "on-accent on accent (Apply)".into(),
            t.get_on_accent(),
            t.get_accent(),
            4.5,
        );
        // the focus ring of the raw diff pane is drawn on the pane floor and over the panel
        for (sn, sc) in [
            ("inset (pane)", t.get_inset()),
            ("panel", t.get_panel()),
            ("raised", t.get_raised()),
        ] {
            check(format!("focus ring on {sn}"), t.get_focus(), sc, 3.0);
        }
        // the pane edge and the hatched padding edge
        check(
            "line-strong on inset (control edge)".into(),
            t.get_line_strong(),
            t.get_inset(),
            3.0,
        );
        // the acknowledgement boxes are drawn on `raised`
        check(
            "line-strong on raised (check box edge)".into(),
            t.get_line_strong(),
            t.get_raised(),
            3.0,
        );
    }
    tightest.sort_by(|a, b| a.0.total_cmp(&b.0));
    println!("write-screen contrast: {pairs} pairs checked; five tightest:");
    for (_, s) in tightest.iter().take(5) {
        println!("  {s}");
    }
    assert_eq!(pairs, 3 * 47, "the checked pairs");
    assert!(fails.is_empty(), "contrast failures: {fails:#?}");
}
