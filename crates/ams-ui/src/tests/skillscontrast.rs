//! Contrast pairs that only the Skills page introduces, read from the `Tokens` global in each colour set and
//! checked with the WCAG 2.x formula (A11Y-5, A11Y-7): the flag text on a package card, the muted notes on
//! the panel, the chips of the runner status and of an installed row on their tints, the busy panel text
//! on its tint, and the focus ring of the page controls. Text needs 4.5:1, a glyph or an edge 3:1.

use super::contrast::ratio;
use super::harness::{Config, Rig, init};
use crate::generated::Tokens;
use slint::{Color, ComponentHandle};

#[test]
fn the_skills_page_contrast_pairs_hold_in_every_colour_set() {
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
        // a package card is an inset panel on the page panel; its flag text is the warning colour
        for (sn, sc) in [
            ("panel", t.get_panel()),
            ("inset (package card)", t.get_inset()),
        ] {
            check(format!("text on {sn}"), t.get_text(), sc, 4.5);
            check(format!("text-2 (notes) on {sn}"), t.get_text_2(), sc, 4.5);
            check(format!("warn (script flag) on {sn}"), t.get_warn(), sc, 4.5);
            check(format!("danger on {sn}"), t.get_danger(), sc, 4.5);
            check(format!("link on {sn}"), t.get_link(), sc, 4.5);
            check(format!("focus ring on {sn}"), t.get_focus(), sc, 3.0);
            check(
                format!("line-strong (check box edge) on {sn}"),
                t.get_line_strong(),
                sc,
                3.0,
            );
        }
        // the runner chip and the installed-row chips on their tints
        for (cn, tone, tint) in [
            ("ok chip (Ready)", t.get_ok(), t.get_ok_tint()),
            (
                "warn chip (Runner not installed, Edited locally)",
                t.get_warn(),
                t.get_warn_tint(),
            ),
            ("link chip (Linked folder)", t.get_link(), t.get_link_tint()),
        ] {
            check(format!("{cn} on its tint"), tone, tint, 4.5);
        }
        // the busy panel and the callouts: the body text on each tint, the glyph on its tint
        for (tn, tint) in [
            ("link-tint (busy panel, notes)", t.get_link_tint()),
            ("warn-tint (confirmations, findings)", t.get_warn_tint()),
            ("danger-tint (hooks, failures)", t.get_danger_tint()),
            ("ok-tint (done note)", t.get_ok_tint()),
        ] {
            check(format!("text on {tn}"), t.get_text(), tint, 4.5);
        }
        check(
            "link border on link-tint".into(),
            t.get_link(),
            t.get_link_tint(),
            3.0,
        );
        check(
            "on-accent on accent (Search, Review)".into(),
            t.get_on_accent(),
            t.get_accent(),
            4.5,
        );
        check(
            "danger on danger-tint (Remove)".into(),
            t.get_danger(),
            t.get_danger_tint(),
            4.5,
        );
        // the segmented control: its label on the accent and on the inset floor
        check(
            "text on inset (unselected view)".into(),
            t.get_text(),
            t.get_inset(),
            4.5,
        );
        check(
            "on-accent on accent (selected view)".into(),
            t.get_on_accent(),
            t.get_accent(),
            4.5,
        );
    }
    tightest.sort_by(|a, b| a.0.total_cmp(&b.0));
    println!("skills page contrast: {pairs} pairs checked; five tightest:");
    for (_, s) in tightest.iter().take(5) {
        println!("  {s}");
    }
    assert_eq!(pairs, 3 * 26, "the checked pairs");
    assert!(fails.is_empty(), "{fails:#?}");
}
