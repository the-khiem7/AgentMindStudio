//! Headless tests of the Phase 3 screens (Slint testing backend, no window, no operating-system input):
//! the Coverage actions on missing and present bindings with the reason where a row offers nothing
//! (INV-7), the portable structure apart from the credential overrides with the compatibility class
//! and its plain-language text, enable and disable, the reload guidance per client after an apply, a
//! keyboard walk through all of it and the apply sheet, every page state, contrast pairs, and a planted
//! secret that reaches no rendered string or accessible label.

use super::contrast::ratio;
use super::fake::PLANTED;
use super::fakewrite::{WBehavior, sample_actions};
use super::harness::{self as h, Config, Rig, init};
use super::wrig::WRig;
use crate::generated::{ApplyPhase, PageState, Route, SheetKind, Tokens};
use ams_view::{
    ArtifactKind, ClientCapabilityView, ClientId, CompatView, CoverageState, ItemKey, RowOp,
    RowWrite, WritePlanRequest,
};
use slint::platform::Key;
use slint::{ComponentHandle, Model};

/// A tall window, so a whole page is laid out and every element of it is in the tree.
fn tall() -> Config {
    Config {
        size: (1280.0, 3200.0),
        ..Config::default()
    }
}

fn rig() -> WRig {
    WRig::open(WBehavior::default(), &tall())
}

fn coverage() -> WRig {
    let r = rig();
    r.go(Route::Coverage);
    r
}

fn rows(r: &WRig) -> Vec<crate::generated::ActRow> {
    let m = r.store().get_cov_actions();
    (0..m.row_count()).filter_map(|i| m.row_data(i)).collect()
}

fn buttons(r: &WRig) -> Vec<String> {
    h::interactive(&r.ui)
        .into_iter()
        .filter(|(role, _)| role == "Button")
        .map(|(_, l)| l)
        .collect()
}

fn entry<'a>(
    rows: &'a [crate::generated::ActRow],
    item: &str,
    client: &str,
) -> &'a crate::generated::ActRow {
    rows.iter()
        .find(|a| a.item == item && a.client == client)
        .unwrap_or_else(|| panic!("no entry for {item} in {client}"))
}

// ---- Coverage: operations by capability -------------------------------------------------------------

#[test]
fn a_missing_binding_offers_add_only_where_the_target_row_is_verified_and_writable() {
    let r = coverage();
    assert!(r.store().get_cov_actions_shown());
    let rows = rows(&r);
    // Codex and Kiro rows are verified and writable
    assert!(entry(&rows, "primary-alias", "Kiro").can_add);
    assert!(!entry(&rows, "primary-alias", "Kiro").can_enable);
    assert!(entry(&rows, "primary-alias", "Kiro").reason.is_empty());
    assert_eq!(entry(&rows, "primary-alias", "Kiro").state, "Missing");
    // an unverified row and a read-only row offer nothing and say why
    for (item, client, reason) in [
        (
            "primary-alias",
            "Copilot VS Code",
            "Copilot VS Code: not verified on this computer",
        ),
        (
            "local-tool",
            "Copilot CLI",
            "Copilot CLI: not verified on this computer",
        ),
        (
            "primary-alias",
            "Kilo",
            "Kilo: read only, AMS does not change its files",
        ),
    ] {
        let e = entry(&rows, item, client);
        assert!(
            !(e.can_add || e.can_enable || e.can_disable || e.can_remove),
            "{item} in {client} must offer nothing"
        );
        assert_eq!(e.reason, reason);
    }
    // on screen: the Add buttons that exist are exactly the writable rows, and the reason is text
    let b = buttons(&r);
    assert!(b.contains(&"Add primary-alias to Kiro".to_owned()), "{b:?}");
    assert!(
        !b.iter()
            .any(|l| l.contains("Copilot") || l.contains("Kilo")),
        "a closed row has no button: {b:?}"
    );
    let strings = h::all_strings(&r.ui);
    assert!(
        strings
            .iter()
            .any(|s| s.contains("Copilot CLI: not verified on this computer")),
        "the reason is shown"
    );
}

#[test]
fn a_present_binding_offers_enable_or_disable_by_its_state_and_remove() {
    let r = coverage();
    let rows = rows(&r);
    let kiro = entry(&rows, "local-tool", "Kiro");
    assert!(kiro.can_disable && !kiro.can_enable && kiro.can_remove && !kiro.can_add);
    let codex = entry(&rows, "local-tool", "Codex");
    assert!(codex.can_enable && !codex.can_disable && codex.can_remove);
    // a present binding in a closed row is not listed at all
    assert!(
        !rows
            .iter()
            .any(|a| a.client == "Kilo" && a.item == "local-tool")
    );
    assert!(
        !rows
            .iter()
            .any(|a| a.client == "Copilot VS Code" && a.item == "local-tool")
    );
    let b = buttons(&r);
    for l in [
        "Disable local-tool in Kiro",
        "Remove local-tool from Kiro",
        "Enable local-tool in Codex",
    ] {
        assert!(b.contains(&l.to_owned()), "{l}: {b:?}");
    }
    assert!(!b.contains(&"Enable local-tool in Kiro".to_owned()));
}

#[test]
fn a_service_that_mis_states_a_capability_still_offers_nothing_on_a_closed_row() {
    let r = rig();
    let mut v = sample_actions(ArtifactKind::Mcp);
    // an unverified and a read-only row that claim every operation
    v.capabilities[0] = ClientCapabilityView {
        client: ClientId::CopilotCli,
        write: RowWrite::Unverified,
        ops: vec![RowOp::Add, RowOp::Enable, RowOp::Disable, RowOp::Remove],
        reason: None,
    };
    v.capabilities[4] = ClientCapabilityView {
        client: ClientId::Kilo,
        write: RowWrite::ReadOnly,
        ops: vec![RowOp::Add, RowOp::Remove],
        reason: None,
    };
    *r.w.actions_override.lock().unwrap() = Some(v);
    r.go(Route::Coverage);
    for a in rows(&r) {
        if a.client == "Copilot CLI" || a.client == "Kilo" {
            assert!(
                !(a.can_add || a.can_enable || a.can_disable || a.can_remove),
                "{} in {}",
                a.item,
                a.client
            );
        }
    }
    let b = buttons(&r);
    assert!(
        !b.iter()
            .any(|l| l.contains("Copilot CLI") || l.contains("Kilo"))
    );
}

#[test]
fn instructions_are_never_offered_a_write() {
    let mut v = sample_actions(ArtifactKind::Instruction);
    let kiro = v.rows[0].cells[ClientId::Kiro.index()].clone();
    assert_eq!(kiro.state, CoverageState::Missing);
    for c in ClientId::ALL {
        assert!(v.offered(&v.rows[0], c).is_empty(), "{c:?}");
    }
    v.kind = ArtifactKind::Skill;
    assert!(v.offered(&v.rows[0], ClientId::Kiro).is_empty());
    v.kind = ArtifactKind::Mcp;
    assert_eq!(v.offered(&v.rows[0], ClientId::Kiro), vec![RowOp::Add]);
}

#[test]
fn without_the_phase_3_methods_the_matrix_shows_no_action_panel() {
    let r = WRig::open(
        WBehavior {
            no_p3: true,
            ..Default::default()
        },
        &tall(),
    );
    r.go(Route::Coverage);
    assert!(!r.store().get_cov_actions_shown());
    assert!(!buttons(&r).iter().any(|l| l.starts_with("Add ")));
}

#[test]
fn in_read_only_mode_no_action_runs_and_the_reason_is_beside_the_buttons() {
    let r = WRig::open_read_only(WBehavior::default(), &Config::default());
    r.go(Route::Coverage);
    let btn = h::find(&r.ui, "Add primary-alias to Kiro").expect("the button is drawn");
    assert_eq!(btn.accessible_enabled(), Some(false));
    assert!(
        h::all_strings(&r.ui)
            .iter()
            .any(|s| s.contains("Read-only mode: switch to Standard mode"))
    );
    // the intent itself is refused too
    r.actions().invoke_coverage_act(0, 0);
    h::settle();
    assert_eq!(r.w.called("create_plan"), 0);
    assert_eq!(r.nav().get_route(), Route::Coverage);
}

// ---- acting on a cell ---------------------------------------------------------------------------------

#[test]
fn add_builds_a_plan_for_that_cell_and_opens_plan_with_the_structure() {
    let r = coverage();
    h::press(&r.ui, "Add primary-alias to Kiro");
    assert_eq!(r.nav().get_route(), Route::Plan);
    assert_eq!(r.w.called("create_plan"), 1);
    match r.w.last_request.lock().unwrap().clone() {
        Some(WritePlanRequest::AddBinding { from, to, .. }) => {
            assert_eq!(from, ItemKey(1));
            assert_eq!(to, ClientId::Kiro);
        }
        other => panic!("unexpected request {other:?}"),
    }
    assert!(r.store().get_has_review());
    assert!(r.store().get_cmp_shown());
    assert_eq!(r.store().get_plan_subject(), "primary-alias");
    // nothing was written: no apply, no confirm
    assert_eq!(r.w.called("apply") + r.w.called("confirm"), 0);
}

#[test]
fn enable_and_disable_act_on_the_binding_of_that_client() {
    let r = coverage();
    h::press(&r.ui, "Disable local-tool in Kiro");
    match r.w.last_request.lock().unwrap().clone() {
        Some(WritePlanRequest::DisableBinding { item }) => assert_eq!(item, ItemKey(24)),
        other => panic!("unexpected request {other:?}"),
    }
    r.go(Route::Coverage);
    h::press(&r.ui, "Enable local-tool in Codex");
    match r.w.last_request.lock().unwrap().clone() {
        Some(WritePlanRequest::UpdateBinding { item, edit }) => {
            assert_eq!(item, ItemKey(23));
            assert_eq!(edit.enabled, Some(true));
        }
        other => panic!("unexpected request {other:?}"),
    }
    assert_eq!(r.w.called("create_plan"), 2);
}

#[test]
fn remove_is_confirmed_before_a_plan_is_built() {
    let r = coverage();
    h::press(&r.ui, "Remove local-tool from Kiro");
    assert_eq!(r.nav().get_route(), Route::Plan);
    assert_eq!(r.store().get_plan_state(), PageState::Confirm);
    assert_eq!(r.w.called("create_plan"), 0);
    r.actions().invoke_accept_plan_request();
    h::settle();
    assert_eq!(r.w.called("create_plan"), 1);
    match r.w.last_request.lock().unwrap().clone() {
        Some(WritePlanRequest::RemoveBinding { item }) => assert_eq!(item, ItemKey(24)),
        other => panic!("unexpected request {other:?}"),
    }
}

// ---- Compare and Plan: structure, overrides, compatibility -----------------------------------------------

#[test]
fn compare_and_plan_show_the_portable_structure_apart_from_redacted_overrides() {
    let r = coverage();
    h::press(&r.ui, "Add primary-alias to Kiro");
    for route in [Route::Plan, Route::Compare] {
        r.go(route);
        let strings = h::all_strings(&r.ui);
        let has = |needle: &str| strings.iter().any(|s| s.contains(needle));
        // the portable fields
        assert!(has("Remote, streamable HTTP"), "{route:?}");
        assert!(has("https://shared.example.invalid/mcp"), "{route:?}");
        // the overrides are named and their values are the words
        assert!(has("Codex, bearer_token_env_var"), "{route:?}");
        assert!(has("Kiro, AMS_FAKE_TOKEN_ONE"), "{route:?}");
        assert!(has("Redacted value"), "{route:?}");
        // the two groups carry their own headings
        assert!(has("PORTABLE STRUCTURE"), "{route:?}");
        assert!(has("CREDENTIAL OVERRIDES"), "{route:?}");
    }
    let portable: Vec<String> = r
        .store()
        .get_cmp_portable()
        .iter()
        .map(|f| f.k.to_string())
        .collect();
    assert!(
        !portable
            .iter()
            .any(|k| k.contains("bearer_token_env_var") || k.contains("AMS_FAKE_TOKEN")),
        "an override is not in the portable list: {portable:?}"
    );
    let overrides = r.store().get_cmp_overrides();
    assert_eq!(overrides.row_count(), 2);
    for o in overrides.iter() {
        assert_eq!(o.note, "Redacted value");
    }
}

#[test]
fn every_compatibility_class_shows_its_plain_language_text_and_the_lossy_warnings() {
    let r = coverage();
    h::press(&r.ui, "Add primary-alias to Kiro");
    let compat = r.store().get_cmp_compat();
    assert_eq!(compat.row_count(), 5);
    let want = [
        ("Codex", CompatView::Exact),
        ("Kiro", CompatView::Convertible),
        ("Kilo", CompatView::Partial),
        ("Copilot VS Code", CompatView::Unsupported),
        ("Copilot CLI", CompatView::Blocked),
    ];
    let strings = h::all_strings(&r.ui);
    for (i, (client, class)) in want.into_iter().enumerate() {
        let row = compat.row_data(i).expect("row");
        assert_eq!(row.client, client);
        assert_eq!(row.word, class.label());
        assert_eq!(row.text, class.plain_text());
        assert!(
            strings
                .iter()
                .any(|s| s.contains(&format!("{client}: {}", class.label()))),
            "{client} class word on screen"
        );
        assert!(
            strings.iter().any(|s| s.contains(class.plain_text())),
            "{client} plain text on screen"
        );
    }
    // the lossy conversion is a warning with the client named
    let kilo = compat.row_data(2).expect("kilo");
    assert_eq!(kilo.lossy.row_count(), 1);
    assert!(
        strings
            .iter()
            .any(|s| s.contains("Not carried over to Kilo") && s.contains("no Kilo equivalent"))
    );
    // exact and convertible lose nothing
    assert_eq!(compat.row_data(0).expect("codex").lossy.row_count(), 0);
    assert_eq!(compat.row_data(1).expect("kiro").lossy.row_count(), 0);
}

#[test]
fn the_class_words_and_texts_are_distinct_and_plain() {
    let all = [
        CompatView::Exact,
        CompatView::Convertible,
        CompatView::Partial,
        CompatView::Unsupported,
        CompatView::Blocked,
    ];
    for (i, a) in all.iter().enumerate() {
        assert!(a.plain_text().ends_with('.'));
        assert!(a.plain_text().len() > 30);
        for b in &all[i + 1..] {
            assert_ne!(a.label(), b.label());
            assert_ne!(a.plain_text(), b.plain_text());
        }
    }
}

#[test]
fn a_service_without_compare_data_leaves_the_plan_page_as_before() {
    let r = WRig::open(
        WBehavior {
            no_p3: true,
            ..Default::default()
        },
        &tall(),
    );
    r.build_default_plan();
    assert!(r.store().get_has_review());
    assert!(!r.store().get_cmp_shown());
    r.go(Route::Plan);
    assert!(
        !h::all_strings(&r.ui)
            .iter()
            .any(|s| s.contains("PORTABLE STRUCTURE"))
    );
}

#[test]
fn closing_a_plan_hides_the_structure_with_it() {
    let r = coverage();
    h::press(&r.ui, "Add primary-alias to Kiro");
    assert!(r.store().get_cmp_shown());
    r.actions().invoke_rescan_after_conflict();
    h::settle();
    assert!(!r.store().get_cmp_shown());
    assert_eq!(r.store().get_cmp_portable().row_count(), 0);
}

// ---- after an apply: reload guidance -----------------------------------------------------------------------

fn apply_from_coverage(r: &WRig) {
    r.go(Route::Coverage);
    h::press(&r.ui, "Add primary-alias to Kiro");
    r.actions().invoke_open_review();
    h::settle();
    r.acknowledge_all();
    h::press(&r.ui, "Apply to 2 file(s)");
}

#[test]
fn after_an_apply_the_sheet_lists_restart_or_reload_guidance_per_client() {
    let r = rig();
    apply_from_coverage(&r);
    assert_eq!(r.phase(), ApplyPhase::Done);
    let reload = r.store().get_apply_reload();
    assert_eq!(reload.row_count(), 3);
    let want = [
        ("Codex", "Start a new session"),
        ("Kiro", "Restart the client"),
        ("Kilo", "Reload the window"),
    ];
    for (i, (client, action)) in want.into_iter().enumerate() {
        let row = reload.row_data(i).expect("row");
        assert_eq!(row.client, client);
        assert_eq!(row.action, action);
    }
    let strings = h::all_strings(&r.ui);
    assert!(strings.iter().any(|s| s.contains("RESTART OR RELOAD")));
    assert!(
        strings
            .iter()
            .any(|s| s.contains("Quit Kiro and start it again"))
    );
    assert_eq!(r.w.called("reload_guidance"), 1);
}

#[test]
fn guidance_is_not_requested_for_a_failed_apply_and_is_cleared_with_the_review() {
    let r = WRig::open(
        WBehavior {
            apply: super::fakewrite::ApplyMode::Fails,
            ..Default::default()
        },
        &tall(),
    );
    apply_from_coverage(&r);
    assert_eq!(r.phase(), ApplyPhase::Failed);
    assert_eq!(r.w.called("reload_guidance"), 0);
    assert_eq!(r.store().get_apply_reload().row_count(), 0);
    // a service that cannot give guidance still lets the apply finish
    let r = WRig::open(
        WBehavior {
            no_p3: true,
            ..Default::default()
        },
        &tall(),
    );
    r.review();
    r.acknowledge_all();
    h::press(&r.ui, "Apply to 2 file(s)");
    assert_eq!(r.phase(), ApplyPhase::Done);
    assert_eq!(r.store().get_apply_reload().row_count(), 0);
}

// ---- keyboard walk --------------------------------------------------------------------------------------------

#[test]
fn the_new_actions_and_the_apply_sheet_are_walked_by_keyboard_alone() {
    let r = coverage();
    // Tab reaches the action, Enter builds the plan and moves focus to the Plan heading
    assert!(
        h::tab_to(&r.ui, "Add primary-alias to Kiro", 80).is_some(),
        "the Add action is a tab stop"
    );
    h::key(&r.ui, Key::Return);
    assert_eq!(r.nav().get_route(), Route::Plan);
    assert!(r.store().get_has_review());
    assert_eq!(h::focus_label(&r.ui), "Plan, heading");
    // the plan page: onward by Tab to the final review, opened by Enter
    assert!(h::tab_to(&r.ui, "Continue to final review", 80).is_some());
    h::key(&r.ui, Key::Return);
    assert_eq!(r.nav().get_sheet(), SheetKind::Apply);
    assert_eq!(h::focus_label(&r.ui), "Cancel");
    // the sheet keeps Tab inside it: a full turn comes back to Cancel and never leaves
    let mut seen = Vec::new();
    for _ in 0..12 {
        h::tab(&r.ui);
        seen.push(h::focus_label(&r.ui));
    }
    assert!(seen.iter().any(|l| l == "Cancel"), "{seen:?}");
    assert!(seen.iter().any(|l| l == "Show raw diff"), "{seen:?}");
    assert!(
        seen.iter().all(|l| l == "Cancel"
            || l == "Show raw diff"
            || l.starts_with("I reviewed:")
            || l.starts_with("Write to the")
            || l.starts_with("Apply to")),
        "focus left the sheet: {seen:?}"
    );
    // Apply is inert until the acknowledgements, then Enter on it applies
    r.acknowledge_all();
    assert!(h::tab_to(&r.ui, "Apply to 2 file(s)", 20).is_some());
    h::key(&r.ui, Key::Return);
    assert_eq!(r.phase(), ApplyPhase::Done);
    assert!(
        h::all_strings(&r.ui)
            .iter()
            .any(|s| s.contains("Start a new session"))
    );
    // Escape closes the sheet; the page behind is back
    h::key(&r.ui, Key::Escape);
    assert_eq!(r.nav().get_sheet(), SheetKind::None);
}

#[test]
fn a_closed_row_adds_no_tab_stop_to_the_coverage_page() {
    let r = coverage();
    let mut stops = Vec::new();
    for _ in 0..80 {
        h::tab(&r.ui);
        let l = h::focus_label(&r.ui);
        if stops.first() == Some(&l) {
            break;
        }
        stops.push(l);
    }
    assert!(stops.iter().any(|l| l == "Disable local-tool in Kiro"));
    assert!(
        !stops
            .iter()
            .any(|l| l.contains("in Copilot") || l.contains("in Kilo") || l.contains("to Kilo")),
        "{stops:?}"
    );
}

// ---- every state ---------------------------------------------------------------------------------------------------

#[test]
fn every_page_state_of_the_changed_routes_draws_without_the_panels_breaking_it() {
    let states = [
        PageState::Ready,
        PageState::Loading,
        PageState::Empty,
        PageState::Error,
        PageState::Busy,
        PageState::Stale,
        PageState::Conflict,
        PageState::Confirm,
    ];
    let mut n = 0;
    for st in states {
        for route in [Route::Coverage, Route::Compare, Route::Plan] {
            let r = rig();
            r.go(Route::Coverage);
            h::press(&r.ui, "Add primary-alias to Kiro");
            r.go(route);
            match route {
                Route::Coverage => r.store().set_coverage_state(st),
                Route::Compare => r.store().set_compare_state(st),
                _ => r.store().set_plan_state(st),
            }
            h::settle();
            assert!(!h::all(&r.ui).is_empty());
            n += 1;
        }
    }
    // the sheet in every phase, with the reload guidance filled
    for phase in [
        ApplyPhase::Review,
        ApplyPhase::Running,
        ApplyPhase::Done,
        ApplyPhase::Conflict,
        ApplyPhase::Failed,
    ] {
        let r = rig();
        apply_from_coverage(&r);
        r.store().set_apply_phase(phase);
        r.nav().set_sheet(SheetKind::Apply);
        h::settle();
        let shows = h::all_strings(&r.ui)
            .iter()
            .any(|s| s.contains("RESTART OR RELOAD"));
        assert_eq!(shows, phase == ApplyPhase::Done, "{phase:?}");
        n += 1;
    }
    assert_eq!(n, 29);
}

// ---- contrast -----------------------------------------------------------------------------------------------------------

#[test]
fn the_phase_3_contrast_pairs_hold_in_every_colour_set() {
    init();
    let rig = Rig::open(Default::default(), &Config::default());
    let t = rig.ui.global::<Tokens>();
    let mut fails = Vec::new();
    let mut pairs = 0usize;
    for (set, over, hc) in [("dark", 2, false), ("light", 1, false), ("hc", 2, true)] {
        t.set_scheme_override(over);
        t.set_high_contrast(hc);
        let mut check = |name: &str, a: slint::Color, b: slint::Color, need: f64| {
            let r = ratio(a, b);
            pairs += 1;
            if r + 1e-9 < need {
                fails.push(format!("{set}: {name} = {r:.2} < {need}"));
            }
        };
        // the action panel and the structure panel are Panels: heading text, body text, small text, the
        // reason text and the button label sit on the panel colour
        for (sn, sc) in [("panel", t.get_panel()), ("base", t.get_base())] {
            check(&format!("text on {sn}"), t.get_text(), sc, 4.5);
            check(
                &format!("text-2 (reasons) on {sn}"),
                t.get_text_2(),
                sc,
                4.5,
            );
            check(
                &format!("text-muted (labels) on {sn}"),
                t.get_text_muted(),
                sc,
                4.5,
            );
            check(&format!("focus ring on {sn}"), t.get_focus(), sc, 3.0);
            check(
                &format!("line-strong (button edge) on {sn}"),
                t.get_line_strong(),
                sc,
                3.0,
            );
        }
        // the lossy-conversion callout is a warn callout inside a panel
        check("text on warn-tint", t.get_text(), t.get_warn_tint(), 4.5);
        check("warn edge on panel", t.get_warn(), t.get_panel(), 3.0);
        // the reload guidance on the sheet surface
        check("text on raised", t.get_text(), t.get_raised(), 4.5);
        check("text-2 on raised", t.get_text_2(), t.get_raised(), 4.5);
        check(
            "text-muted on raised",
            t.get_text_muted(),
            t.get_raised(),
            4.5,
        );
        // the disabled button label is a muted label on the inset fill, with its reason beside it
        check(
            "text-muted on inset (disabled button)",
            t.get_text_muted(),
            t.get_inset(),
            4.5,
        );
    }
    assert_eq!(pairs, 3 * 16, "the checked pairs");
    assert!(fails.is_empty(), "contrast failures: {fails:#?}");
}

// ---- the planted secret ------------------------------------------------------------------------------------------------

const FORBIDDEN: [&str; 6] = [
    "sk-planted",
    "Bearer ",
    "ghp_",
    "xoxb-",
    "password=",
    "4f9c1d7ab2e84",
];

fn assert_clean(strings: &[String], where_: &str) {
    for s in strings {
        assert!(!s.contains(PLANTED), "planted secret in {where_}: {s}");
        for f in FORBIDDEN {
            assert!(!s.contains(f), "value-like text {f:?} in {where_}: {s}");
        }
    }
}

#[test]
fn a_planted_secret_reaches_no_rendered_string_or_accessible_label_of_the_changed_routes() {
    let mut trees = 0usize;
    let mut scanned = 0usize;
    for route in [Route::Coverage, Route::Compare, Route::Plan] {
        for st in [
            PageState::Ready,
            PageState::Loading,
            PageState::Empty,
            PageState::Error,
            PageState::Busy,
            PageState::Stale,
            PageState::Conflict,
            PageState::Confirm,
        ] {
            let r = rig();
            r.go(Route::Coverage);
            h::press(&r.ui, "Add primary-alias to Kiro");
            r.go(route);
            match route {
                Route::Coverage => r.store().set_coverage_state(st),
                Route::Compare => r.store().set_compare_state(st),
                _ => r.store().set_plan_state(st),
            }
            h::settle();
            let all = h::all_strings(&r.ui);
            scanned += all.len();
            assert_clean(&all, &format!("{route:?}/{st:?}"));
            trees += 1;
        }
    }
    for phase in [
        ApplyPhase::Review,
        ApplyPhase::Running,
        ApplyPhase::Done,
        ApplyPhase::Conflict,
        ApplyPhase::Failed,
    ] {
        let r = rig();
        apply_from_coverage(&r);
        r.store().set_apply_phase(phase);
        r.nav().set_sheet(SheetKind::Apply);
        h::settle();
        let all = h::all_strings(&r.ui);
        scanned += all.len();
        assert_clean(&all, &format!("sheet/{phase:?}"));
        trees += 1;
    }
    // the rows the Store holds, not only the ones on screen
    let r = coverage();
    h::press(&r.ui, "Add primary-alias to Kiro");
    let mut held: Vec<String> = Vec::new();
    for f in r.store().get_cmp_portable().iter() {
        held.extend([f.k.to_string(), f.v.to_string()]);
    }
    for o in r.store().get_cmp_overrides().iter() {
        held.extend([o.client.to_string(), o.name.to_string(), o.note.to_string()]);
    }
    for c in r.store().get_cmp_compat().iter() {
        held.extend([c.client.to_string(), c.word.to_string(), c.text.to_string()]);
        held.extend(c.lossy.iter().map(|l| l.to_string()));
    }
    assert!(held.len() > 20);
    assert_clean(&held, "the Store rows");
    // the credential line of the service's own text was redacted, not dropped
    assert!(
        r.store()
            .get_cmp_portable()
            .iter()
            .any(|f| f.k == "Authorization header" && f.v.contains("Redacted value"))
    );
    println!(
        "phase 3 redaction: {trees} trees, {scanned} strings scanned, none carries the planted secret"
    );
    assert_eq!(trees, 29);
}

#[test]
fn the_phase_3_scan_would_catch_a_leak() {
    let r = coverage();
    h::press(&r.ui, "Add primary-alias to Kiro");
    r.store()
        .set_cmp_portable(crate::convert_write::model(vec![crate::generated::KvRow {
            k: "Header".into(),
            v: PLANTED.into(),
            mono: true,
        }]));
    h::settle();
    let all = h::all_strings(&r.ui);
    assert!(std::panic::catch_unwind(|| assert_clean(&all, "control")).is_err());
}
