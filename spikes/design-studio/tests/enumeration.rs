// Proof 8: enumeration tests TST-54, TST-55, TST-56 on the headless testing backend.
// The sketch is compiled again here through the slint! macro (paths are relative to the crate root).
use i_slint_backend_testing::{AccessibleRole, ElementHandle, ElementRoot};
use std::collections::BTreeSet;
use std::ops::ControlFlow;

slint::slint! {
    import { AppWindow } from "ui/app.slint";
    import { StateBadge, StateGlyph, StateWords } from "ui/parts.slint";
    import { MarkBadge, MarkWords } from "ui/diff.slint";
    import { CellState, Mark, Compat, Health } from "ui/data.slint";
    import { RawScreen } from "ui/screens-c.slint";

    // Raw Config opened on an instruction source: only the refusal callout may appear.
    export component RawHarness inherits Window { RawScreen { instruction-source: true; } }
    export { AppWindow }
    export { Nav, Tokens, Route, PageState, SheetKind } from "ui/app.slint";
    export { CellState, Mark, Compat, Health }

    // One badge and one glyph for a chosen value, so the test can read label and path per value.
    export component BadgeHarness inherits Window {
        in property <CellState> st;
        in property <Mark> mk;
        in property <Compat> cp;
        in property <Health> hl;
        out property <string> cell-word: StateWords.cell-word(root.st);
        out property <string> cell-path: g.d;
        out property <string> mark-word: MarkWords.word(root.mk);
        out property <string> mark-sign: MarkWords.sign(root.mk);
        out property <string> compat-word: StateWords.compat-word(root.cp);
        out property <string> health-word: StateWords.health-word(root.hl);
        VerticalLayout {
            StateBadge { state: root.st; }
            g := StateGlyph { state: root.st; }
            MarkBadge { mark: root.mk; }
        }
    }
}

const ROUTES: [Route; 11] = [
    Route::Overview, Route::Clients, Route::Inventory, Route::Coverage, Route::Compare, Route::Plan,
    Route::Skills, Route::Activity, Route::Settings, Route::Raw, Route::Instructions,
];
const STATES: [PageState; 7] = [
    PageState::Ready, PageState::Loading, PageState::Empty, PageState::Error, PageState::Busy,
    PageState::Conflict, PageState::Stale,
];

fn texts(app: &AppWindow) -> Vec<(Option<AccessibleRole>, String)> {
    let mut out = Vec::new();
    app.root_element().visit_descendants(|e: ElementHandle| {
        let role = e.accessible_role();
        for s in [e.accessible_label(), e.accessible_description(), e.accessible_value(), e.accessible_id()]
            .into_iter()
            .flatten()
        {
            if !s.is_empty() {
                out.push((role, s.to_string()));
            }
        }
        ControlFlow::<()>::Continue(())
    });
    out
}

fn buttons(app: &AppWindow) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    app.root_element().visit_descendants(|e: ElementHandle| {
        if e.accessible_role() == Some(AccessibleRole::Button) {
            if let Some(l) = e.accessible_label() { out.insert(l.to_string()); }
        }
        ControlFlow::<()>::Continue(())
    });
    out
}

#[test]
fn tst_54_tst_55_tst_56() {
    i_slint_backend_testing::init_no_event_loop();

    // ---- TST-55: every state value has its own word, label and glyph ----------------------------
    let h = BadgeHarness::new().unwrap();
    let cells = [CellState::Present, CellState::Missing, CellState::Linked, CellState::Conflict, CellState::Incompatible, CellState::Intentional];
    let mut words = BTreeSet::new();
    let mut paths = BTreeSet::new();
    for s in cells {
        h.set_st(s);
        let word = h.get_cell_word().to_string();
        let labels: Vec<String> = texts_of(&h);
        assert!(labels.iter().any(|l| l == &word), "badge label for {s:?} is not the word {word}: {labels:?}");
        words.insert(word);
        paths.insert(h.get_cell_path().to_string());
    }
    assert_eq!(words.len(), cells.len(), "cell words not unique");
    assert_eq!(paths.len(), cells.len(), "cell glyph paths not unique");
    let marks = [Mark::Same, Mark::Added, Mark::Removed, Mark::Changed, Mark::Preserved, Mark::Redacted];
    let mut mw = BTreeSet::new();
    let mut ms = BTreeSet::new();
    for m in marks {
        h.set_mk(m);
        let word = h.get_mark_word().to_string();
        let labels = texts_of(&h);
        assert!(labels.iter().any(|l| l == &word), "mark label for {m:?} is not the word {word}: {labels:?}");
        mw.insert(word);
        ms.insert(h.get_mark_sign().to_string());
    }
    assert_eq!(mw.len(), marks.len(), "mark words not unique");
    println!("TST-55 mark signs: {ms:?} ({} distinct of {})", ms.len(), marks.len());
    let compat = [Compat::Exact, Compat::Convertible, Compat::Partial, Compat::Unsupported, Compat::Blocked];
    let cw: BTreeSet<String> = compat.iter().map(|c| { h.set_cp(*c); h.get_compat_word().to_string() }).collect();
    assert_eq!(cw.len(), compat.len(), "compat words not unique");
    let health = [Health::Ready, Health::NotConfigured, Health::Partial, Health::Unverified, Health::Blocked, Health::NotDetected];
    let hw: BTreeSet<String> = health.iter().map(|x| { h.set_hl(*x); h.get_health_word().to_string() }).collect();
    assert_eq!(hw.len(), health.len(), "health words not unique");
    println!("TST-55 pass: {} cell states, {} marks, {} compat, {} health values, glyph paths distinct: {}", cells.len(), marks.len(), compat.len(), health.len(), paths.len());

    // ---- TST-56: no credential value anywhere in the accessibility tree -----------------------
    // The fixtures hold reference names only (AMS_FAKE_*). These strings would be values.
    let forbidden = ["fake-default", "Bearer ", "sk-", "ghp_", "xoxb-", "password=", "secret="];
    let app = AppWindow::new().unwrap();
    // The page scrolls now, and the testing backend lists only items inside the viewport, so give the window the
    // height of the whole page; otherwise strings below the fold would escape the scan.
    app.window().set_size(slint::LogicalSize::new(1280.0, 3200.0));
    let nav = app.global::<Nav>();
    let mut checked = 0usize;
    let mut strings = 0usize;
    for r in ROUTES {
        for st in STATES {
            for sheet in [SheetKind::None, SheetKind::Apply, SheetKind::Restore] {
                nav.set_route(r);
                nav.set_page_state(st);
                nav.set_sheet(sheet);
                let all = texts(&app);
                strings += all.len();
                for (_, s) in &all {
                    for f in forbidden {
                        assert!(!s.contains(f), "value-like text {f:?} on {r:?}/{st:?}/{sheet:?}: {s}");
                    }
                }
                checked += 1;
            }
        }
    }
    nav.set_sheet(SheetKind::None);
    nav.set_page_state(PageState::Ready);
    nav.set_route(Route::Raw);
    let raw = texts(&app);
    let redacted = raw.iter().filter(|(_, s)| s.to_lowercase().contains("redact")).count();
    println!("TST-56 pass: {checked} route x state x sheet trees, {strings} strings scanned, raw route has {redacted} redacted labels");
    assert!(redacted > 0, "Raw Config shows no redacted value label");

    // ---- TST-54: Instructions route offers only copy and open, plus navigation ------------------
    let shell: BTreeSet<String> = ["Skip to content", "Last change op-0007. Review restore", "Check for updates", "About AgentMindStudio", "Apply sheet", "Restore sheet"]
        .iter().map(|s| s.to_string()).collect();
    nav.set_route(Route::Instructions);
    let b = buttons(&app);
    let crumbs: BTreeSet<String> = ["Coverage", "Instructions", "Codex and Kiro"].iter().map(|s| s.to_string()).collect();
    let page: BTreeSet<String> = b.difference(&shell).cloned().collect::<BTreeSet<_>>().difference(&crumbs).cloned().collect();
    println!("TST-54 Instructions buttons beyond shell and breadcrumb: {page:?}");
    let expected: BTreeSet<String> = ["Copy redacted summary", "Open source location"].iter().map(|s| s.to_string()).collect();
    assert_eq!(page, expected);

    let rh = RawHarness::new().unwrap();
    let mut roles = Vec::new();
    rh.root_element().visit_descendants(|e: ElementHandle| {
        if let (Some(r), Some(l)) = (e.accessible_role(), e.accessible_label()) {
            if matches!(r, AccessibleRole::Button | AccessibleRole::TextInput | AccessibleRole::Switch | AccessibleRole::Checkbox) { roles.push(format!("{r:?}: {l}")); }
        }
        ControlFlow::<()>::Continue(())
    });
    println!("TST-54 RawScreen(instruction-source) interactive elements: {roles:?}");
    assert_eq!(roles, vec!["Button: Open comparison".to_string()]);
}

fn texts_of(h: &BadgeHarness) -> Vec<String> {
    let mut out = Vec::new();
    h.root_element().visit_descendants(|e: ElementHandle| {
        if let Some(l) = e.accessible_label() { out.push(l.to_string()); }
        ControlFlow::<()>::Continue(())
    });
    out
}
