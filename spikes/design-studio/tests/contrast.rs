// Proof 6.1: read every Tokens colour through the generated API in each colour set and check the
// pairs of tokens.md section 2 with the WCAG 2.x formula. Guards against drift between the .slint
// file and the documented ratios.
slint::slint! {
    import { Tokens } from "ui/tokens.slint";
    export { Tokens }
    export component Probe inherits Window { }
}

fn lin(c: u8) -> f64 {
    let c = c as f64 / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}
fn lum(c: slint::Color) -> f64 {
    0.2126 * lin(c.red()) + 0.7152 * lin(c.green()) + 0.0722 * lin(c.blue())
}
fn ratio(a: slint::Color, b: slint::Color) -> f64 {
    let (la, lb) = (lum(a), lum(b));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

#[test]
fn contrast_pairs_hold_in_every_colour_set() {
    i_slint_backend_testing::init_no_event_loop();
    let p = Probe::new().unwrap();
    let t = p.global::<Tokens>();
    let mut fails = Vec::new();
    let mut tightest: Vec<(f64, String)> = Vec::new();
    for (set, over, hc) in [("dark", 2, false), ("light", 1, false), ("hc", 2, true)] {
        t.set_scheme_override(over);
        t.set_high_contrast(hc);
        let surfaces = [("base", t.get_base()), ("panel", t.get_panel()), ("raised", t.get_raised()), ("inset", t.get_inset()), ("hover", t.get_hover())];
        let mut check = |name: String, a: slint::Color, b: slint::Color, need: f64| {
            let r = ratio(a, b);
            tightest.push((r, format!("{set} {name} {r:.2}")));
            if r + 1e-9 < need {
                fails.push(format!("{set}: {name} = {r:.2} < {need}"));
            }
        };
        for (tn, tc) in [("text", t.get_text()), ("text-2", t.get_text_2()), ("text-muted", t.get_text_muted())] {
            for (sn, sc) in surfaces {
                check(format!("{tn} on {sn}"), tc, sc, 4.5);
            }
        }
        for (sn, sc) in [("panel", t.get_panel()), ("raised", t.get_raised())] {
            check(format!("accent on {sn}"), t.get_accent(), sc, 4.5);
        }
        check("link on panel".into(), t.get_link(), t.get_panel(), 4.5);
        check("link on link-tint".into(), t.get_link(), t.get_link_tint(), 4.5);
        for (n, c) in [("ok", t.get_ok()), ("warn", t.get_warn()), ("danger", t.get_danger()), ("pin", t.get_pin())] {
            check(format!("{n} on panel"), c, t.get_panel(), 4.5);
        }
        check("on-accent on accent".into(), t.get_on_accent(), t.get_accent(), 4.5);
        for (n, c) in [("ok-tint", t.get_ok_tint()), ("warn-tint", t.get_warn_tint()), ("danger-tint", t.get_danger_tint()), ("pin-tint", t.get_pin_tint()), ("link-tint", t.get_link_tint())] {
            check(format!("text on {n}"), t.get_text(), c, 4.5);
        }
        for (n, s, tint) in [("ok", t.get_ok(), t.get_ok_tint()), ("warn", t.get_warn(), t.get_warn_tint()), ("danger", t.get_danger(), t.get_danger_tint()), ("pin", t.get_pin(), t.get_pin_tint())] {
            check(format!("{n} on its tint"), s, tint, 4.5);
        }
        for (sn, sc) in [("panel", t.get_panel()), ("raised", t.get_raised()), ("inset", t.get_inset()), ("base", t.get_base())] {
            check(format!("line-strong on {sn}"), t.get_line_strong(), sc, 3.0);
        }
        check("accent border on panel".into(), t.get_accent(), t.get_panel(), 3.0);
        for (sn, sc) in surfaces {
            check(format!("focus on {sn}"), t.get_focus(), sc, 3.0);
        }
    }
    tightest.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    println!("checked {} pairs; five tightest:", tightest.len());
    for (_, s) in tightest.iter().take(5) {
        println!("  {s}");
    }
    assert!(fails.is_empty(), "contrast failures: {fails:#?}");
}
