// GT-07 follow-up: the drop-down in the high-contrast token set, closed and with its list open.
// Pixel reads from the software renderer plus the accessibility tree of the testing backend (no window, no input).
// Pass conditions: text >= 4.5:1, border and focus ring >= 3:1 against the high-contrast background, the expanded state
// true while the list is open, and every colour taken from the Tokens (no Windows accent, no fluent palette).
mod common;
use ams_design_studio::gallery::{ColorSet, Config};
use ams_design_studio::headless as h;
use ams_design_studio::{AppWindow, Route};
use common::*;
use i_slint_backend_testing::ElementHandle;
use slint::platform::Key;

type Px = [u8; 3];

fn lin(c: u8) -> f64 {
    let c = c as f64 / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}
fn lum(p: Px) -> f64 {
    0.2126 * lin(p[0]) + 0.7152 * lin(p[1]) + 0.0722 * lin(p[2])
}
fn ratio(a: Px, b: Px) -> f64 {
    let (la, lb) = (lum(a), lum(b));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}
fn near(a: Px, b: Px) -> bool {
    (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= 3)
}
fn hex(p: Px) -> String {
    format!("#{:02X}{:02X}{:02X}", p[0], p[1], p[2])
}

struct Shot {
    w: i32,
    h: i32,
    data: Vec<Px>,
}
impl Shot {
    fn of(ui: &AppWindow) -> Shot {
        let b = h::snapshot(ui);
        let data = b.as_slice().iter().map(|p| [p.r, p.g, p.b]).collect();
        Shot { w: b.width() as i32, h: b.height() as i32, data }
    }
    fn at(&self, x: i32, y: i32) -> Px {
        self.data[(y.clamp(0, self.h - 1) * self.w + x.clamp(0, self.w - 1)) as usize]
    }
    /// The pixel in the rectangle with the highest contrast against `bg`.
    fn extreme(&self, x0: i32, y0: i32, x1: i32, y1: i32, bg: Px) -> (Px, f64) {
        let mut best = (bg, 1.0);
        for y in y0..y1 {
            for x in x0..x1 {
                let p = self.at(x, y);
                let r = ratio(p, bg);
                if r > best.1 {
                    best = (p, r);
                }
            }
        }
        best
    }
}

struct Rect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}
fn rect_of(e: &ElementHandle) -> Rect {
    let (p, s) = (e.absolute_position(), e.size());
    Rect { x: p.x.round() as i32, y: p.y.round() as i32, w: s.width.round() as i32, h: s.height.round() as i32 }
}

const PAGE: Px = [0, 0, 0]; // Tokens.panel and Tokens.raised in the high-contrast set
const WHITE: Px = [255, 255, 255];
const CYAN: Px = [0, 255, 255]; // Tokens.focus in the high-contrast set
/// The Windows accent on the reference host is #FFB900; the fluent style tints its focus and selection with it.
fn near_accent(p: Px) -> bool {
    (p[0] as i32 - 255).abs() < 40 && p[2] < 90 && p[1] > 90 && p[1] < 230 || (p[0] > 200 && p[1] > 150 && p[2] < 60)
}

struct Measured {
    text: (Px, f64),
    border_min: (Px, f64),
    fill: Px,
}

/// Closed drop-down: fill, text and the weakest of the four edges.
fn measure_closed(s: &Shot, r: &Rect) -> Measured {
    let page = s.at(r.x - 6, r.y + r.h / 2);
    let fill = s.at(r.x + 6, r.y + r.h / 2);
    let text = s.extreme(r.x + 10, r.y + 6, r.x + r.w - 26, r.y + r.h - 6, fill);
    let edges = [
        s.extreme(r.x + r.w / 2, r.y - 1, r.x + r.w / 2 + 1, r.y + 2, page),
        s.extreme(r.x + r.w / 2, r.y + r.h - 2, r.x + r.w / 2 + 1, r.y + r.h + 1, page),
        s.extreme(r.x - 1, r.y + r.h / 2, r.x + 2, r.y + r.h / 2 + 1, page),
        s.extreme(r.x + r.w - 2, r.y + r.h / 2, r.x + r.w + 1, r.y + r.h / 2 + 1, page),
    ];
    let border_min = edges.iter().copied().fold((WHITE, f64::MAX), |a, b| if b.1 < a.1 { b } else { a });
    Measured { text, border_min, fill }
}

/// Focus ring: the strongest pixel in the 4 px band around the control.
fn ring(s: &Shot, r: &Rect) -> (Px, f64) {
    let mut best = (PAGE, 1.0);
    // above and below the centre of the control, outside the ring gap (2 px) and inside its width (3 px)
    let cx = r.x + r.w / 2;
    for (x0, y0, x1, y1) in [(cx - 20, r.y - 5, cx + 20, r.y - 2), (cx - 20, r.y + r.h + 2, cx + 20, r.y + r.h + 5)] {
        let e = s.extreme(x0, y0, x1, y1, PAGE);
        if e.1 > best.1 {
            best = e;
        }
    }
    best
}

struct Case {
    route: Route,
    label: &'static str,
    tag: &'static str,
    items: usize,
}

const CASES: [Case; 2] = [
    Case { route: Route::Plan, label: "Conflict action for Kiro (IDE and CLI)", tag: "plan-conflict", items: 5 },
    Case { route: Route::Inventory, label: "Client filter", tag: "inventory-client", items: 6 },
];

fn shots_dir() -> std::path::PathBuf {
    match std::env::var("AMS_COMBO_SHOTS") {
        Ok(d) => d.into(),
        Err(_) => std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join("evidence").join("combo-shots"),
    }
}

#[test]
fn combo_box_in_high_contrast() {
    let mut r = Rec::new("combobox-hc");
    for c in &CASES {
        let cfg = Config { route: c.route, set: ColorSet::HighContrast, standard_mode: true, size: (1467.0, 917.0), ..Config::default() };
        let ui = h::open(&cfg);
        let t = c.tag;
        let combo = || h::find(&ui, c.label).unwrap_or_else(|| panic!("combo '{}' in the tree", c.label));
        r.eq(t, h::role_of(&combo()), "Combobox".to_string(), "role");
        r.eq(t, combo().accessible_expanded(), Some(false), "closed: expanded");
        r.eq(t, combo().accessible_expandable(), Some(true), "expandable");

        // closed, not focused
        let rc = rect_of(&combo());
        let closed = Shot::of(&ui);
        let m = measure_closed(&closed, &rc);
        r.note(format!("{t} closed rect {}x{} at ({}, {}); fill {}; text {} ratio {:.2}; weakest edge {} ratio {:.2}", rc.w, rc.h, rc.x, rc.y, hex(m.fill), hex(m.text.0), m.text.1, hex(m.border_min.0), m.border_min.1));
        r.check(t, m.text.1 >= 4.5, &format!("closed text contrast {:.2} >= 4.5", m.text.1));
        r.check(t, m.border_min.1 >= 3.0, &format!("closed border contrast {:.2} >= 3 (edge pixel {})", m.border_min.1, hex(m.border_min.0)));
        r.check(t, ratio(m.fill, PAGE) < 3.0 || m.fill == PAGE, &format!("fill {} stays a plain surface", hex(m.fill)));
        r.check(t, near(m.text.0, WHITE), &format!("text colour is Tokens.text {} (got {})", hex(WHITE), hex(m.text.0)));
        r.check(t, near(m.border_min.0, WHITE), &format!("border colour is Tokens.line-strong {} (got {})", hex(WHITE), hex(m.border_min.0)));
        h::save_png(&ui, &shots_dir().join(format!("hc-{t}-closed.png")));

        // focused (Tab until the combo has focus)
        r.check(t, tab_to_exact(&ui, &format!("Combobox | {}", c.label), 80), "Tab reaches the drop-down");
        let focused = Shot::of(&ui);
        let rf = ring(&focused, &rc);
        r.note(format!("{t} focus ring pixel {} ratio {:.2}", hex(rf.0), rf.1));
        r.check(t, rf.1 >= 3.0, &format!("focus ring contrast {:.2} >= 3", rf.1));
        r.check(t, near(rf.0, CYAN), &format!("focus ring colour is Tokens.focus {} (got {})", hex(CYAN), hex(rf.0)));
        r.check(t, !near_accent(rf.0), "focus ring is not the Windows accent");
        h::save_png(&ui, &shots_dir().join(format!("hc-{t}-focus.png")));

        // open with the accessible expand action, then with the keyboard
        combo().invoke_accessible_expand_action();
        h::settle();
        r.eq(t, combo().accessible_expanded(), Some(true), "expand action: expanded while the list is open");
        let open = Shot::of(&ui);
        // The list starts at the combo's top edge (fluent) or under it (own control): find its rows by sampling below.
        let list_bg = open.at(rc.x + rc.w - 4, rc.y + rc.h + 40);
        let rows_top = rc.y + rc.h + 4 + 2 + 6; // gap, border, padding of the own list
        let mut worst_text = (WHITE, f64::MAX);
        let mut worst_bg = PAGE;
        for i in 0..c.items {
            let cy = rows_top + (i as i32) * 40;
            let row_bg = open.at(rc.x + rc.w - 9, cy + 20);
            let e = open.extreme(rc.x + 10, cy + 6, rc.x + rc.w - 34, cy + 34, row_bg);
            if e.1 < worst_text.1 {
                worst_text = e;
                worst_bg = row_bg;
            }
        }
        let edge = open.extreme(rc.x, rows_top + 40, rc.x + 1, rows_top + 80, PAGE);
        r.note(format!("{t} open: list background {}; weakest row text {} on {} ratio {:.2}; list edge {} ratio {:.2}", hex(list_bg), hex(worst_text.0), hex(worst_bg), worst_text.1, hex(edge.0), edge.1));
        r.check(t, worst_text.1 >= 4.5, &format!("open list text contrast {:.2} >= 4.5", worst_text.1));
        r.check(t, edge.1 >= 3.0, &format!("open list border contrast {:.2} >= 3", edge.1));
        r.check(t, list_bg == PAGE, &format!("list background is Tokens.raised {} (got {})", hex(PAGE), hex(list_bg)));
        h::save_png(&ui, &shots_dir().join(format!("hc-{t}-open.png")));

        // Escape closes, Space (or Alt+Down) opens again; the state follows
        h::key(&ui, Key::Escape);
        r.eq(t, combo().accessible_expanded(), Some(false), "Escape: collapsed");
        r.check(t, focus_str(&ui).contains(c.label), &format!("focus returns to the drop-down after Escape (at {})", focus_str(&ui)));
        h::space(&ui);
        r.eq(t, combo().accessible_expanded(), Some(true), "Space: expanded");
        h::key(&ui, Key::DownArrow);
        h::key(&ui, Key::Return);
        r.eq(t, combo().accessible_expanded(), Some(false), "Down then Return: list closed");
        r.note(format!("{t} value after Down + Return: {:?}", combo().accessible_value()));
    }
    r.finish();
}
