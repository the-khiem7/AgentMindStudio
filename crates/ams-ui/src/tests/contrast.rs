//! Contrast pairs read from the `Tokens` global in each colour set, checked with the WCAG 2.x formula
//! (A11Y-5, A11Y-7): text 4.5:1, control edges and focus ring 3:1.

use super::harness::{Config, Rig, init};
use crate::generated::Tokens;
use slint::{Color, ComponentHandle};

fn lin(c: u8) -> f64 {
    let c = f64::from(c) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn lum(c: Color) -> f64 {
    0.2126 * lin(c.red()) + 0.7152 * lin(c.green()) + 0.0722 * lin(c.blue())
}

pub(crate) fn ratio(a: Color, b: Color) -> f64 {
    let (la, lb) = (lum(a), lum(b));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

#[test]
fn contrast_pairs_hold_in_every_colour_set() {
    init();
    let rig = Rig::open(Default::default(), &Config::default());
    let t = rig.ui.global::<Tokens>();
    let mut fails = Vec::new();
    let mut pairs = 0usize;
    let mut tightest: Vec<(f64, String)> = Vec::new();
    for (set, over, hc) in [("dark", 2, false), ("light", 1, false), ("hc", 2, true)] {
        t.set_scheme_override(over);
        t.set_high_contrast(hc);
        let surfaces = [
            ("base", t.get_base()),
            ("panel", t.get_panel()),
            ("raised", t.get_raised()),
            ("inset", t.get_inset()),
            ("hover", t.get_hover()),
        ];
        let mut check = |name: String, a: Color, b: Color, need: f64| {
            let r = ratio(a, b);
            pairs += 1;
            tightest.push((r, format!("{set} {name} {r:.2}")));
            if r + 1e-9 < need {
                fails.push(format!("{set}: {name} = {r:.2} < {need}"));
            }
        };
        for (tn, tc) in [
            ("text", t.get_text()),
            ("text-2", t.get_text_2()),
            ("text-muted", t.get_text_muted()),
        ] {
            for (sn, sc) in surfaces {
                check(format!("{tn} on {sn}"), tc, sc, 4.5);
            }
        }
        for (sn, sc) in [("panel", t.get_panel()), ("raised", t.get_raised())] {
            check(format!("accent on {sn}"), t.get_accent(), sc, 4.5);
        }
        check("link on panel".into(), t.get_link(), t.get_panel(), 4.5);
        check(
            "link on link-tint".into(),
            t.get_link(),
            t.get_link_tint(),
            4.5,
        );
        for (n, c) in [
            ("ok", t.get_ok()),
            ("warn", t.get_warn()),
            ("danger", t.get_danger()),
            ("pin", t.get_pin()),
        ] {
            check(format!("{n} on panel"), c, t.get_panel(), 4.5);
        }
        check(
            "on-accent on accent".into(),
            t.get_on_accent(),
            t.get_accent(),
            4.5,
        );
        for (n, c) in [
            ("ok-tint", t.get_ok_tint()),
            ("warn-tint", t.get_warn_tint()),
            ("danger-tint", t.get_danger_tint()),
            ("pin-tint", t.get_pin_tint()),
            ("link-tint", t.get_link_tint()),
        ] {
            check(format!("text on {n}"), t.get_text(), c, 4.5);
        }
        for (n, s, tint) in [
            ("ok", t.get_ok(), t.get_ok_tint()),
            ("warn", t.get_warn(), t.get_warn_tint()),
            ("danger", t.get_danger(), t.get_danger_tint()),
            ("pin", t.get_pin(), t.get_pin_tint()),
        ] {
            check(format!("{n} on its tint"), s, tint, 4.5);
        }
        for (sn, sc) in [
            ("panel", t.get_panel()),
            ("raised", t.get_raised()),
            ("inset", t.get_inset()),
            ("base", t.get_base()),
        ] {
            check(format!("line-strong on {sn}"), t.get_line_strong(), sc, 3.0);
        }
        check(
            "accent border on panel".into(),
            t.get_accent(),
            t.get_panel(),
            3.0,
        );
        for (sn, sc) in surfaces {
            check(format!("focus on {sn}"), t.get_focus(), sc, 3.0);
        }
    }
    tightest.sort_by(|a, b| a.0.total_cmp(&b.0));
    println!("contrast: {pairs} pairs checked; five tightest:");
    for (_, s) in tightest.iter().take(5) {
        println!("  {s}");
    }
    assert_eq!(pairs, 129, "the checked pairs");
    assert!(fails.is_empty(), "contrast failures: {fails:#?}");
}
