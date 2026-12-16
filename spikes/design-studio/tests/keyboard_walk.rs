// Proof 3 and 5 on the headless testing backend: the 22-step keyboard walk, focus checks, the sheet
// Tab trap and focus return. Keys go through the window event entry point (WindowEvent), focus is read from the window's
// focus item. No window is shown and no operating-system input is used.
mod common;
use ams_design_studio::gallery::Config;
use ams_design_studio::headless as h;
use ams_design_studio::{Nav, PageState, Route, SheetKind};
use common::*;
use slint::platform::Key;
use slint::ComponentHandle;

fn std_cfg(route: Route) -> Config {
    Config { route, standard_mode: true, ..Config::default() }
}

#[test]
fn walk_part_a_read_only_shell_and_coverage() {
    let mut r = Rec::new("walk-a-shell-coverage");
    let ui = h::open(&Config::default());
    let nav = ui.global::<Nav>();

    // S1 start point
    r.at("S1", "start", &ui);
    r.eq("S1", focus_str(&ui), "Text | Overview, heading".to_string(), "start focus");

    // S2 full Tab cycle
    let order = cycle(&ui, 24, false);
    for (i, s) in order.iter().enumerate() {
        r.note(format!("tab {i:>2}: {s}"));
    }
    let want_tail = [
        "Button | Skip to content", "Button | Overview", "Button | Last change op-0007. Review restore",
        "ListItem | Overview", "ListItem | Clients", "ListItem | Inventory", "ListItem | Coverage",
        "ListItem | Skills", "ListItem | Activity", "ListItem | Settings", "Button | Check for updates",
        "Button | About AgentMindStudio", "Main | Page content",
    ];
    let pos = order.iter().position(|s| s == want_tail[0]);
    r.check("S2", pos.is_some_and(|p| order[p..p + want_tail.len()] == want_tail), "order: Skip, breadcrumb, Last change, 7 navigation items, Check for updates, About, main region");
    r.check("S2", order.iter().any(|s| s == "Button | Scan now") && order.iter().any(|s| s == "RadioButton | Ready"), "page content and the gallery bar are in the cycle");
    r.check("S2", !order.iter().any(|s| s.contains("Read-only") || s.contains("3 ready")), "mode chip and status chip are not tab stops");
    h::tab(&ui);
    r.eq("S2", focus_str(&ui), "Text | Overview, heading".to_string(), "the 25th Tab closes the cycle at the heading (24 stops)");

    // S3 skip link
    r.check("S3", tab_to_exact(&ui, "Button | Skip to content", 30), "Tab reaches Skip to content");
    h::key(&ui, Key::Return);
    r.at("S3", "Enter on Skip to content", &ui);
    r.eq("S3", focus_str(&ui), "Main | Page content".to_string(), "focus moves to the main region");
    h::tab(&ui);
    r.at("S3", "next Tab", &ui);
    r.eq("S3", focus_str(&ui), "Text | Overview, heading".to_string(), "next stop is the page heading");
    h::tab(&ui);
    r.eq("S3", focus_str(&ui), "Button | Scan now".to_string(), "then Scan now");

    // S4 scan: busy banner, disabled button, Cancel reachable
    h::key(&ui, Key::Return);
    r.at("S4", "Enter on Scan now", &ui);
    r.eq("S4", nav.get_page_state() as i32, PageState::Busy as i32, "page state is busy");
    r.eq("S4", enabled(&ui, "Scanning"), Some(false), "the button now reads Scanning and is disabled");
    r.check("S4", h::find(&ui, "Scanning 5 surfaces, 3 of 5 done").is_some(), "busy banner shows");
    r.check("S4", tab_to_exact(&ui, "Button | Cancel", 6), "Cancel is reachable by Tab");
    h::key(&ui, Key::Return);
    r.eq("S4", nav.get_page_state() as i32, PageState::Ready as i32, "Cancel returns to ready");

    // S5 card: Enter, Space, Left, Right
    r.check("S5", tab_to(&ui, "ListItem | Codex, Ready", 40), "card reachable (one stop per card)");
    let card = || h::find_prefix(&ui, "Codex, Ready").unwrap();
    r.eq("S5", card().accessible_expanded(), Some(false), "Codex collapsed at start");
    h::key(&ui, Key::Return);
    r.eq("S5", card().accessible_expanded(), Some(true), "Enter expands");
    h::key(&ui, Key::LeftArrow);
    r.eq("S5", card().accessible_expanded(), Some(false), "Left collapses");
    h::key(&ui, Key::RightArrow);
    r.eq("S5", card().accessible_expanded(), Some(true), "Right expands");
    h::space(&ui);
    r.eq("S5", card().accessible_expanded(), Some(false), "Space toggles");
    let in_card = (0..3).map(|_| { h::tab(&ui); focus_str(&ui) }).collect::<Vec<_>>();
    r.check("S5", in_card.iter().all(|s| !s.contains("Codex, Ready")) && in_card[0].contains("Kiro"), "no tab stop inside a card: next Tab goes to the next card");

    // S6 Enter on a navigation item moves focus to the new page heading
    r.check("S6", tab_to_exact(&ui, "ListItem | Coverage", 40), "Tab reaches the Coverage item");
    h::key(&ui, Key::Return);
    r.at("S6", "Enter on Coverage", &ui);
    r.eq("S6", focus_str(&ui), "Text | Coverage, heading".to_string(), "focus is on the page heading");

    // S7 grid: Tab enters at one cell, next Tab leaves, Shift+Tab returns to the same cell
    let grid = h::find_prefix(&ui, "Coverage matrix").expect("grid");
    let cells: Vec<String> = h::descendants(&grid).iter().filter_map(|e| e.accessible_label()).map(|l| l.to_string()).collect();
    r.check("S7", cells.len() >= 6 * 3, &format!("grid exposes {} labelled elements", cells.len()));
    r.check("S7", tab_to(&ui, "ListItem | collision, Copilot CLI", 6), "Tab enters the grid at the active cell");
    let entry = focus_str(&ui);
    r.at("S7", "grid entered", &ui);
    h::tab(&ui);
    r.at("S7", "Tab again", &ui);
    let after = focus_str(&ui);
    r.check("S7", !cells.iter().any(|c| after.ends_with(c.as_str())), "second Tab leaves the grid");
    h::shift_tab(&ui);
    r.eq("S7", focus_str(&ui), entry.clone(), "Shift+Tab returns to the same cell");

    // S8 arrows, Home, End, Ctrl+Home, Ctrl+End
    h::key(&ui, Key::RightArrow);
    r.at("S8", "Right", &ui);
    r.check("S8", focus_str(&ui).contains("Copilot VS Code"), "Right moves to the next column");
    h::key(&ui, Key::DownArrow);
    r.at("S8", "Down", &ui);
    let down = focus_str(&ui);
    r.check("S8", down.contains("Copilot VS Code") && !down.contains("collision"), "Down moves to the next row, same column");
    h::key(&ui, Key::End);
    r.at("S8", "End", &ui);
    r.check("S8", focus_str(&ui).contains(", Kilo,"), "End goes to the last column");
    h::key(&ui, Key::Home);
    r.at("S8", "Home", &ui);
    r.check("S8", focus_str(&ui).contains(", row"), "Home goes to the row header");
    h::ctrl(&ui, Key::End);
    r.at("S8", "Ctrl+End", &ui);
    let last = focus_str(&ui);
    r.check("S8", last.contains(", Kilo,") && !last.contains("collision"), "Ctrl+End goes to the last cell");
    h::ctrl(&ui, Key::Home);
    r.at("S8", "Ctrl+Home", &ui);
    r.check("S8", focus_str(&ui).contains("collision") && focus_str(&ui).contains(", row"), "Ctrl+Home goes to the first row header");
    h::key(&ui, Key::UpArrow);
    r.check("S8", focus_str(&ui).contains("collision") && focus_str(&ui).contains(", row"), "Up at the top stays");

    // S9 Enter opens the comparison
    h::key(&ui, Key::RightArrow);
    h::key(&ui, Key::Return);
    r.at("S9", "Enter on a cell", &ui);
    r.eq("S9", nav.get_route() as i32, Route::Compare as i32, "route is Compare");
    r.check("S9", focus_str(&ui).ends_with(", heading"), "focus is on the Compare heading");
    r.finish();
}

#[test]
fn walk_part_b_compare_settings_plan_and_apply_sheet() {
    let mut r = Rec::new("walk-b-compare-plan-sheet");
    let ui = h::open(&Config { route: Route::Compare, ..Config::default() });
    let nav = ui.global::<Nav>();

    // S10 segmented control and disabled actions
    r.check("S10", tab_to_exact(&ui, "RadioButton | Semantic", 10), "Semantic radio reachable");
    h::key(&ui, Key::RightArrow);
    r.at("S10", "Right", &ui);
    r.eq("S10", focus_str(&ui), "RadioButton | Raw".to_string(), "Right selects Raw and focus follows");
    h::key(&ui, Key::LeftArrow);
    r.eq("S10", focus_str(&ui), "RadioButton | Semantic".to_string(), "Left selects Semantic and focus follows");
    let stops = cycle(&ui, 30, false);
    r.check("S10", !stops.iter().any(|s| s.contains("Use left endpoint in right")), "a disabled action is not a tab stop");
    r.check("S10", h::find(&ui, "Read-only mode. The preview would not replace credentials.").is_some(), "its reason is a text element beside it");
    r.eq("S10", enabled(&ui, "Use left endpoint in right"), Some(false), "the disabled action is exposed as disabled");
    r.eq("S10", enabled(&ui, "Review plan"), Some(false), "Review plan is disabled in read-only mode");
    drop(nav);
    r.note(format!("Compare Tab cycle: {}", stops.join(" ; ")));
    r.check("S10", !stops.iter().any(|s| s.contains("Unified") || s.contains("Current file")), "Semantic view: no raw diff stop (the raw diff pane is a tab stop only in Raw view, step S23)");
    r.finish();
}

#[test]
fn walk_part_c_settings_mode_and_plan() {
    let mut r = Rec::new("walk-c-settings-plan");
    let ui = h::open(&Config { route: Route::Settings, ..Config::default() });
    let nav = ui.global::<Nav>();
    // S11 Settings mode
    r.check("S11", tab_to_exact(&ui, "RadioButton | Read-only", 12), "Mode radio reachable");
    h::key(&ui, Key::RightArrow);
    r.at("S11", "Right on Mode", &ui);
    r.eq("S11", focus_str(&ui), "RadioButton | Standard".to_string(), "Standard selected, focus follows");
    r.check("S11", !nav.get_read_only(), "Nav is in standard mode");
    r.check("S11", h::find(&ui, "Standard mode").is_some(), "the mode chip reads Standard mode");
    nav.invoke_navigate(Route::Compare);
    h::settle();
    r.check("S11", tab_to(&ui, "Button | Review plan", 40), "Review plan is reachable in Standard mode");
    r.eq("S11", enabled(&ui, "Review plan"), Some(true), "and enabled");
    h::key(&ui, Key::Return);
    r.at("S11", "Enter on Review plan", &ui);
    r.eq("S11", nav.get_route() as i32, Route::Plan as i32, "route is Plan");
    r.eq("S11", focus_str(&ui), "Text | Plan: add local-tool, heading".to_string(), "focus is on the Plan heading");

    // S12 check box, conflict combo box
    r.check("S12", tab_to_exact(&ui, "Checkbox | Target Kiro (IDE and CLI)", 8), "target check box reachable");
    let cb = || h::find(&ui, "Target Kiro (IDE and CLI)").unwrap();
    let before = cb().accessible_checked();
    h::space(&ui);
    r.eq("S12", cb().accessible_checked(), before.map(|b| !b), "Space toggles the target check box");
    h::space(&ui);
    r.eq("S12", cb().accessible_checked(), before, "Space again restores it");
    h::tab(&ui);
    r.at("S12", "Tab to combo box", &ui);
    let combo_label = "Conflict action for Kiro (IDE and CLI)";
    let combo = || h::find(&ui, combo_label).unwrap();
    r.check("S12", focus_str(&ui).contains(combo_label), "Tab reaches the conflict combo box");
    let v0 = combo().accessible_value();
    h::key(&ui, Key::DownArrow);
    let v1 = combo().accessible_value();
    r.note(format!("combo value before {v0:?}, after Down {v1:?}"));
    r.check("S12", v0 != v1, "Down changes the value directly");
    h::space(&ui);
    r.note(format!("after Space: accessible_expanded = {:?}", combo().accessible_expanded()));
    h::key(&ui, Key::Escape);

    // S13 final review sheet
    r.check("S13", tab_to(&ui, "Button | Continue to final review", 20), "Continue to final review reachable");
    h::key(&ui, Key::Return);
    r.at("S13", "Enter on Continue", &ui);
    r.eq("S13", nav.get_sheet() as i32, SheetKind::Apply as i32, "the apply sheet is open");
    r.eq("S13", focus_str(&ui), "Button | Cancel".to_string(), "focus is on Cancel");

    // S14 Tab trap, forward and back, Apply disabled
    let allowed = ["Button | Show raw diff", "Checkbox | I reviewed the field that is not carried over",
        "Checkbox | Write to Kiro and Kilo, the two targets listed above", "Button | Cancel", "Button | Apply to 2 targets"];
    let fwd = cycle(&ui, 10, false);
    r.note(format!("Tab x10: {}", fwd.join(" ; ")));
    r.check("S14", fwd.iter().all(|s| allowed.contains(&s.as_str())), "Tab never leaves the sheet");
    r.check("S14", !fwd.iter().any(|s| s.contains("Apply to 2 targets")), "disabled Apply is not a stop, the wrap does not wait for it");
    let back = cycle(&ui, 10, true);
    r.note(format!("Shift+Tab x10: {}", back.join(" ; ")));
    r.check("S14", back.iter().all(|s| allowed.contains(&s.as_str())), "Shift+Tab never leaves the sheet");

    // S15 Apply enabled after both acknowledgements
    r.eq("S15", enabled(&ui, "Apply to 2 targets"), Some(false), "Apply starts disabled");
    r.check("S15", h::find(&ui, "Confirm the targets to enable Apply.").is_some(), "with its reason beside it");
    r.check("S15", tab_to_exact(&ui, "Checkbox | I reviewed the field that is not carried over", 8), "first acknowledgement reachable");
    h::space(&ui);
    h::tab(&ui);
    h::space(&ui);
    r.eq("S15", enabled(&ui, "Apply to 2 targets"), Some(true), "Apply enabled after both acknowledgements");
    let fwd = cycle(&ui, 10, false);
    r.check("S14", fwd.iter().all(|s| allowed.contains(&s.as_str())) && fwd.iter().any(|s| s.contains("Apply to 2 targets")), "with Apply enabled the cycle includes it and still stays inside");

    // S16 Escape closes, focus returns to the invoker (proof 5.2)
    h::key(&ui, Key::Escape);
    r.at("S16", "Escape before Apply", &ui);
    r.eq("S16", nav.get_sheet() as i32, SheetKind::None as i32, "the sheet closed");
    h::settle();
    r.eq("S16", focus_str(&ui), "Button | Continue to final review".to_string(), "focus is back on the invoking button");

    // S17 applying phase
    r.check("S17", tab_to(&ui, "Button | Continue to final review", 3), "invoker focused");
    h::key(&ui, Key::Return);
    r.check("S17", tab_to_exact(&ui, "Checkbox | I reviewed the field that is not carried over", 8), "ack 1");
    h::space(&ui);
    h::tab(&ui);
    h::space(&ui);
    r.check("S17", tab_to_exact(&ui, "Button | Apply to 2 targets", 8), "Apply reachable");
    h::key(&ui, Key::Return);
    r.at("S17", "Enter on Apply", &ui);
    r.eq("S17", nav.get_phase(), 1, "phase is applying");
    r.check("S17", h::find(&ui, "Writing, do not close the app").is_some(), "sheet title reads Writing, do not close the app");
    h::key(&ui, Key::Escape);
    r.eq("S17", nav.get_sheet() as i32, SheetKind::Apply as i32, "Escape has no effect while applying");
    r.eq("S17", enabled(&ui, "Close"), Some(false), "Close is unavailable while files change");
    h::tab(&ui);
    let t1 = focus_str(&ui);
    h::shift_tab(&ui);
    let t2 = focus_str(&ui);
    r.note(format!("Tab -> {t1}; Shift+Tab -> {t2}"));
    r.check("S17", t1 == t2 && t1.contains("Writing, do not close the app"), "Tab and Shift+Tab stay on the sheet region");
    r.finish();
}

#[test]
fn walk_part_d_restore_activity_raw_skills_instructions() {
    let mut r = Rec::new("walk-d-restore-activity-raw-skills-instructions");

    // S18 restore sheet from Activity (Standard mode), Tab cycle, Escape
    let ui = h::open(&std_cfg(Route::Activity));
    let nav = ui.global::<Nav>();
    r.check("S18", tab_to_exact(&ui, "Button | Review restore", 30), "Review restore reachable on Activity");
    h::key(&ui, Key::Return);
    r.at("S18", "Enter on Review restore", &ui);
    r.eq("S18", nav.get_sheet() as i32, SheetKind::Restore as i32, "restore sheet open");
    r.eq("S18", focus_str(&ui), "Button | Cancel".to_string(), "focus on Cancel");
    let c = cycle(&ui, 6, false);
    r.note(format!("Tab x6: {}", c.join(" ; ")));
    r.check("S18", c.iter().all(|s| s == "Button | Cancel" || s == "Button | Restore snapshot"), "Tab cycles Cancel and Restore snapshot only");
    let b = cycle(&ui, 4, true);
    r.check("S18", b.iter().all(|s| s == "Button | Cancel" || s == "Button | Restore snapshot"), "Shift+Tab stays inside too");
    h::key(&ui, Key::Escape);
    h::settle();
    r.eq("S18", nav.get_sheet() as i32, SheetKind::None as i32, "Escape closes");
    r.eq("S18", focus_str(&ui), "Button | Review restore".to_string(), "focus returns to Review restore");
    drop(ui);

    // S19 Activity list
    let ui = h::open(&std_cfg(Route::Activity));
    r.check("S19", tab_to(&ui, "ListItem | op-0007", 12) || tab_to(&ui, "ListItem | Add local-tool", 12) || tab_to(&ui, "ListItem | op-", 12), "operation list reachable");
    let first = focus_str(&ui);
    h::key(&ui, Key::DownArrow);
    let second = focus_str(&ui);
    h::key(&ui, Key::DownArrow);
    let third = focus_str(&ui);
    h::key(&ui, Key::UpArrow);
    let back = focus_str(&ui);
    r.note(format!("{first} ; {second} ; {third} ; {back}"));
    r.check("S19", first != second && second != third, "Down moves focus item to item");
    r.eq("S19", back, second.clone(), "Up moves back");
    h::tab(&ui);
    r.at("S19", "Tab", &ui);
    r.eq("S19", focus_str(&ui), "Button | Review restore".to_string(), "Tab reaches Review restore");
    drop(ui);

    // S20 Raw Config: Tab leaves the editor
    let ui = h::open(&Config { route: Route::Raw, ..Config::default() });
    r.check("S20", tab_to(&ui, "Raw configuration text", 12), "editor reachable");
    let ed = focus_str(&ui);
    h::tab(&ui);
    let out = focus_str(&ui);
    h::shift_tab(&ui);
    let back = focus_str(&ui);
    h::shift_tab(&ui);
    let out2 = focus_str(&ui);
    r.note(format!("editor {ed}; Tab -> {out}; Shift+Tab -> {back}; Shift+Tab -> {out2}"));
    r.check("S20", out != ed && !out.contains("Raw configuration text"), "Tab leaves the editor");
    r.eq("S20", back, ed.clone(), "Shift+Tab returns");
    r.check("S20", out2 != ed, "Shift+Tab leaves it again");
    drop(ui);

    // S21 Skills: Install disabled until the telemetry choice
    let ui = h::open(&Config { route: Route::Skills, ..Config::default() });
    r.eq("S21", enabled(&ui, "Install to 1 client"), Some(false), "Install disabled in read-only mode");
    r.check("S21", h::find(&ui, "Read-only mode.").is_some(), "with its reason");
    drop(ui);
    let ui = h::open(&std_cfg(Route::Skills));
    r.eq("S21", enabled(&ui, "Install to 1 client"), Some(false), "Install disabled before the telemetry choice");
    r.check("S21", h::find(&ui, "Choose the telemetry setting to continue.").is_some(), "reason names the telemetry choice");
    r.check("S21", tab_to(&ui, "telemetry", 20), "telemetry switch reachable");
    r.check("S21", focus_str(&ui).starts_with("Switch |"), "it is exposed as a switch");
    h::space(&ui);
    r.eq("S21", enabled(&ui, "Install to 1 client"), Some(true), "Install enabled after Space on the switch");
    h::tab(&ui);
    r.at("S21", "Tab", &ui);
    r.eq("S21", focus_str(&ui), "Button | Install to 1 client".to_string(), "Install is reachable by Tab");
    drop(ui);

    // S22 Instructions: only copy and open
    let ui = h::open(&Config { route: Route::Instructions, ..Config::default() });
    let stops = cycle(&ui, 40, false);
    let mut page: Vec<String> = stops.iter().filter(|s| s.starts_with("Button |")).cloned().collect();
    page.sort();
    page.dedup();
    r.note(format!("buttons in the Tab cycle: {page:?}"));
    let shell = ["Skip to content", "Last change op-0007. Review restore", "Check for updates", "About AgentMindStudio", "Apply sheet", "Restore sheet"];
    let page_only: Vec<&String> = page.iter().filter(|s| !shell.iter().any(|x| s.ends_with(x)) && !["Coverage", "Instructions", "Codex and Kiro"].iter().any(|x| s.ends_with(x))).collect();
    r.eq("S22", page_only.iter().map(|s| s.to_string()).collect::<Vec<_>>(), vec!["Button | Copy redacted summary".to_string(), "Button | Open source location".to_string()], "page actions");
    r.finish();
}

#[test]
fn walk_part_e_compare_raw_diff_keyboard_scroll() {
    // S23 (AMS-Q67): the raw diff pane on Compare is one tab stop, scrolls by keyboard, and Tab leaves it.
    let mut r = Rec::new("walk-e-compare-raw-diff");
    let ui = h::open(&Config { route: Route::Compare, diff_lines: Some(400), size: (1280.0, 1000.0), ..Config::default() });
    let p = ui.global::<ams_design_studio::Probe>();
    r.check("S23", tab_to_exact(&ui, "RadioButton | Semantic", 10), "Semantic radio reachable");
    h::key(&ui, Key::RightArrow);
    r.eq("S23", focus_str(&ui), "RadioButton | Raw".to_string(), "Right selects Raw");
    h::tab(&ui);
    r.eq("S23", focus_str(&ui), "RadioButton | Side by side".to_string(), "Tab: layout choice");
    h::tab(&ui);
    r.at("S23", "Tab to the raw diff", &ui);
    r.eq("S23", focus_str(&ui), "Groupbox | Raw diff, 400 lines".to_string(), "the raw diff pane is the next stop");
    h::key(&ui, Key::DownArrow);
    r.eq("S23", p.get_left_y(), -32.0, "Down scrolls one line (32 px)");
    h::key(&ui, Key::PageDown);
    r.check("S23", p.get_left_y() < -300.0 && p.get_left_y() == p.get_right_y(), "Page Down scrolls one viewport, both panes together");
    h::key(&ui, Key::End);
    h::key(&ui, Key::Home);
    r.eq("S23", (p.get_left_y(), p.get_right_y()), (0.0, 0.0), "End then Home returns both panes to the top");
    h::tab(&ui);
    r.at("S23", "Tab leaves", &ui);
    r.check("S23", !focus_str(&ui).contains("Raw diff"), "Tab leaves the pane (no trap)");
    h::shift_tab(&ui);
    r.eq("S23", focus_str(&ui), "Groupbox | Raw diff, 400 lines".to_string(), "Shift+Tab comes back");
    h::shift_tab(&ui);
    r.eq("S23", focus_str(&ui), "RadioButton | Side by side".to_string(), "Shift+Tab leaves backwards");
    r.finish();
}