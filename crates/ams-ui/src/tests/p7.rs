//! The setup file sheets (Phase 7, AMS-D138, AMS-D139), headless on the Slint testing backend with the fake
//! setup service and the fake write service (no window, no operating-system input, no file dialog, no
//! clipboard, no profile). They prove every state of the Export sheet and of the Import sheet, the keyboard
//! walk and the focus rules, the stepper that cannot skip a step, the queue that stops at the first refusal,
//! an apply that waits for the review acknowledgement, the large text and narrow layouts, and that no secret
//! value reaches a rendered string or an accessible name (TST-53, TST-55, TST-59, TST-70, TST-S5).

use super::collisions;
use super::fake::{Behavior, FakeService};
use super::fakesetup::{CANARY, ExMode, FakePicker, FakeSetup, ImMode, QueueWrite};
use super::fakewrite::{FakeWrite, WBehavior};
use super::harness::{self as h, ColorSet, Config, InlineRunner, ManualRunner, init, settle};
use crate::AppWindow;
use crate::controller::{Controller, Runner};
use crate::generated::{
    ExportPhase, ImportPhase, Nav, QueuePhase, Route, SetupActions, SetupStore, SheetKind, Tokens,
};
use crate::setupctl::SetupController;
use crate::writectl::WriteController;
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, Model};
use std::sync::Arc;

pub(crate) struct PRig {
    pub ui: AppWindow,
    pub setup: Arc<FakeSetup>,
    pub w: Arc<FakeWrite>,
    pub q: Arc<QueueWrite>,
    pub picker: Arc<FakePicker>,
    _controller: Arc<Controller>,
    _writes: Arc<WriteController>,
    _setup: Arc<SetupController>,
}

impl PRig {
    pub(crate) fn open(ex: ExMode, im: ImMode, cfg: &Config) -> PRig {
        Self::open_with(ex, im, cfg, Arc::new(InlineRunner), true, true)
    }

    pub(crate) fn open_read_only(ex: ExMode, im: ImMode, cfg: &Config) -> PRig {
        Self::open_with(ex, im, cfg, Arc::new(InlineRunner), false, true)
    }

    pub(crate) fn open_with(
        ex: ExMode,
        im: ImMode,
        cfg: &Config,
        runner: Arc<dyn Runner>,
        standard: bool,
        with_picker: bool,
    ) -> PRig {
        init();
        let svc = Arc::new(FakeService::with(Behavior::default()));
        let w = Arc::new(FakeWrite::with(WBehavior::default()));
        let q = Arc::new(QueueWrite::new(Arc::clone(&w)));
        let setup = Arc::new(FakeSetup::with(ex, im));
        let picker = Arc::new(FakePicker::default());
        let ui = AppWindow::new().expect("create the window");
        let tokens = ui.global::<Tokens>();
        tokens.set_high_contrast(cfg.set == ColorSet::HighContrast);
        tokens.set_scheme_override(if cfg.set == ColorSet::Light { 1 } else { 2 });
        tokens.set_text_scale(cfg.text_scale);
        tokens.set_letter(cfg.spacing.0);
        tokens.set_line_factor(cfg.spacing.1);
        tokens.set_space_scale(cfg.spacing.2);
        ui.invoke_apply_scheme();
        ui.global::<Nav>().set_read_only(!standard);
        let controller = Controller::install(&ui, svc, runner);
        let writes = WriteController::install(&ui, Arc::clone(&controller), q.clone());
        let pk: Option<Arc<dyn crate::FilePicker>> = if with_picker {
            Some(picker.clone())
        } else {
            None
        };
        let sc = SetupController::install(
            &ui,
            Arc::clone(&controller),
            setup.clone(),
            Some(q.clone()),
            Some(Arc::clone(&writes)),
            pk,
        );
        tokens.set_scheme_override(if cfg.set == ColorSet::Light { 1 } else { 2 });
        ui.invoke_apply_scheme();
        ui.show().expect("show on the testing backend");
        let win = ui.window();
        win.dispatch_event(WindowEvent::WindowActiveChanged(true));
        win.set_size(slint::LogicalSize::new(cfg.size.0, cfg.size.1));
        settle();
        ui.global::<Nav>().set_read_only(!standard);
        ui.global::<Nav>().set_route(Route::Inventory);
        settle();
        PRig {
            ui,
            setup,
            w,
            q,
            picker,
            _controller: controller,
            _writes: writes,
            _setup: sc,
        }
    }

    pub(crate) fn store(&self) -> SetupStore<'_> {
        self.ui.global::<SetupStore>()
    }

    pub(crate) fn actions(&self) -> SetupActions<'_> {
        self.ui.global::<SetupActions>()
    }

    pub(crate) fn nav(&self) -> Nav<'_> {
        self.ui.global::<Nav>()
    }

    pub(crate) fn open_export(&self) {
        self.actions().invoke_open_export();
        settle();
    }

    pub(crate) fn open_import(&self, client: i32) {
        self.actions().invoke_open_import(client);
        settle();
    }

    pub(crate) fn read(&self, path: &str) {
        self.store().set_im_path(path.into());
        self.actions().invoke_import_path_edited(path.into());
        self.actions().invoke_import_read();
        settle();
    }

    pub(crate) fn next(&self) {
        self.actions().invoke_import_next();
        settle();
    }

    /// File, Servers and Targets done for the Codex target: the Review step with plan 1 shown.
    pub(crate) fn to_review(&self) {
        self.open_import(2);
        self.read("setup-sample.amssetup.json");
        self.next();
        self.next();
        self.next();
    }

    /// Acknowledges every warning of the plan on screen and the file list.
    pub(crate) fn acknowledge(&self) {
        let rows = self.store().get_im_rv_warnings();
        for i in 0..rows.row_count() {
            let r = rows.row_data(i).expect("row");
            if r.needs_ack && !r.acked {
                self.actions()
                    .invoke_import_ack_toggle(i32::try_from(i).expect("index"));
            }
        }
        self.store().set_im_ack_files(true);
        settle();
    }

    pub(crate) fn apply(&self) {
        self.actions().invoke_import_apply();
        settle();
    }

    pub(crate) fn has(&self, needle: &str) -> bool {
        h::all_strings(&self.ui).iter().any(|s| s.contains(needle))
    }
}

fn cfg() -> Config {
    Config {
        size: (1280.0, 3200.0),
        ..Config::default()
    }
}

fn ex_ready() -> PRig {
    let r = PRig::open(ExMode::Ok, ImMode::Ok, &cfg());
    r.open_export();
    r
}

// ---- the entry points -----------------------------------------------------------------------------------

#[test]
fn inventory_offers_both_buttons_for_mcp_servers_only_and_in_both_modes() {
    for standard in [true, false] {
        let r = PRig::open_with(
            ExMode::Ok,
            ImMode::Ok,
            &cfg(),
            Arc::new(InlineRunner),
            standard,
            true,
        );
        assert!(h::find(&r.ui, "Export setup file").is_some(), "{standard}");
        assert!(h::find(&r.ui, "Import setup file").is_some(), "{standard}");
        let e = h::find(&r.ui, "Export setup file").expect("button");
        assert_eq!(
            e.accessible_enabled(),
            Some(true),
            "an export changes no client file"
        );
    }
    let r = PRig::open(ExMode::Ok, ImMode::Ok, &cfg());
    r.ui.global::<crate::generated::Store>().set_inv_kind(1);
    settle();
    assert!(h::find(&r.ui, "Export setup file").is_none(), "Skills kind");
    assert!(h::find(&r.ui, "Import setup file").is_none(), "Skills kind");
}

#[test]
fn a_client_with_no_servers_offers_import_on_the_clients_page() {
    let r = PRig::open(ExMode::Ok, ImMode::Ok, &cfg());
    r.nav().set_route(Route::Clients);
    settle();
    let store = r.ui.global::<crate::generated::Store>();
    let clients = store.get_clients();
    let mut row = clients.row_data(2).expect("Codex row");
    row.health = crate::generated::Health::NotConfigured;
    clients.set_row_data(2, row);
    store.set_client_idx(2);
    settle();
    assert!(h::find(&r.ui, "Import setup file").is_some());
    h::press(&r.ui, "Import setup file");
    settle();
    assert_eq!(r.nav().get_sheet(), SheetKind::ImportSetup);
    // the client of the page is the target of the import
    r.read("setup-sample.amssetup.json");
    r.next();
    let targets = r.store().get_im_targets();
    assert!(
        targets.row_data(2).expect("Codex").selected,
        "Codex is picked"
    );
}

// ---- Export: every state -------------------------------------------------------------------------------

#[test]
fn export_ready_lists_the_servers_ticked_and_puts_focus_on_export() {
    let r = ex_ready();
    assert_eq!(r.store().get_ex_phase(), ExportPhase::Ready);
    assert_eq!(r.store().get_ex_rows().row_count(), 4);
    assert_eq!(r.store().get_ex_checked(), 4);
    assert!(r.has("docs-search"));
    assert!(r.has("1 secret name needed"));
    assert_eq!(h::focus_label(&r.ui), "Servers and output file, heading");
    // no path yet: Export is inert and says why
    let go = h::find(&r.ui, "Export").expect("Export");
    assert_eq!(go.accessible_enabled(), Some(false));
    assert!(r.has("Type the output file path to enable Export."));
}

#[test]
fn export_empty_loading_and_error_states() {
    let r = PRig::open(ExMode::NoServers, ImMode::Ok, &cfg());
    r.open_export();
    assert_eq!(r.store().get_ex_phase(), ExportPhase::Empty);
    assert!(r.has("No MCP servers to export"));
    assert!(h::find(&r.ui, "Close").is_some() || h::find(&r.ui, "Cancel").is_some());

    let runner = Arc::new(ManualRunner::default());
    let r = PRig::open_with(ExMode::Ok, ImMode::Ok, &cfg(), runner.clone(), true, true);
    r.open_export();
    assert_eq!(r.store().get_ex_phase(), ExportPhase::Loading);
    assert!(r.has("Reading the MCP servers"));
    assert!(
        h::find(&r.ui, "Cancel").is_some(),
        "Cancel is offered while loading"
    );
    runner.run_all();
    settle();
    assert_eq!(r.store().get_ex_phase(), ExportPhase::Ready);

    let r = PRig::open(ExMode::PreviewError, ImMode::Ok, &cfg());
    r.open_export();
    assert_eq!(r.store().get_ex_phase(), ExportPhase::Error);
    assert!(r.has("Error code AMS-SET-009"));
}

#[test]
fn export_blocked_lists_every_finding_at_once_and_focus_lands_on_the_first() {
    let r = PRig::open(ExMode::Blocked, ImMode::Ok, &cfg());
    r.open_export();
    r.actions().invoke_export_path_edited("x".into());
    r.store()
        .set_ex_path("C:\\Exports\\team.amssetup.json".into());
    r.actions().invoke_export_run();
    settle();
    settle();
    assert_eq!(r.store().get_ex_phase(), ExportPhase::Blocked);
    assert_eq!(r.store().get_ex_findings().row_count(), 2);
    assert!(r.has("AMS-SET-005, server issue-tracker, field header.Authorization"));
    assert!(r.has("AMS-SET-006, server notes-local, field args[2]"));
    assert!(r.has("NOTHING WAS WRITTEN"));
    let f = h::focus_label(&r.ui);
    assert!(
        f.starts_with("AMS-SET-005, server issue-tracker"),
        "first finding has focus, got {f}"
    );
    // no value, no length, anywhere
    assert!(!r.has(CANARY));
}

#[test]
fn export_existing_file_asks_for_the_replacement_before_it_writes() {
    let r = PRig::open(ExMode::Exists, ImMode::Ok, &cfg());
    r.open_export();
    r.store()
        .set_ex_path("C:\\Exports\\team.amssetup.json".into());
    r.actions().invoke_export_run();
    settle();
    assert_eq!(r.store().get_ex_phase(), ExportPhase::Error);
    assert!(r.store().get_ex_overwrite_needed());
    assert!(r.has("A file already exists there"));
    assert!(r.has("Error code AMS-SET-007"));
    // inert until confirmed
    let before = r.setup.called("export");
    r.actions().invoke_export_run();
    settle();
    assert_eq!(
        r.setup.called("export"),
        before,
        "no export without the confirmation"
    );
    r.store().set_ex_overwrite(true);
    settle();
    r.actions().invoke_export_run();
    settle();
    assert_eq!(r.store().get_ex_phase(), ExportPhase::Done);
    let last = r
        .setup
        .last_export
        .lock()
        .expect("lock")
        .clone()
        .expect("request");
    assert!(last.overwrite, "the request carries the confirmation");
}

#[test]
fn export_refusals_show_four_parts_and_the_code_as_text() {
    for (mode, code) in [
        (ExMode::PathRefused, "AMS-SET-008"),
        (ExMode::WriteFailed, "AMS-SET-009"),
    ] {
        let r = PRig::open(mode, ImMode::Ok, &cfg());
        r.open_export();
        r.store()
            .set_ex_path("C:\\Exports\\team.amssetup.json".into());
        r.actions().invoke_export_run();
        settle();
        assert_eq!(r.store().get_ex_phase(), ExportPhase::Error, "{code}");
        assert!(r.has(&format!("Error code {code}")), "{code}");
        assert!(r.has("WHAT WAS PROTECTED"), "{code}");
        assert!(r.has("CAUSE"), "{code}");
        assert!(r.has("WHAT YOU CAN DO"), "{code}");
    }
    // nothing selected: the sheet does not even ask the service
    let r = ex_ready();
    for i in 0..4 {
        r.actions().invoke_export_toggle(i);
    }
    settle();
    r.store()
        .set_ex_path("C:\\Exports\\team.amssetup.json".into());
    r.actions().invoke_export_run();
    settle();
    assert_eq!(r.setup.called("export"), 0);
    assert!(r.has("Pick at least one server to enable Export."));
}

#[test]
fn export_success_shows_name_size_checksum_as_text_and_the_no_secret_note() {
    let r = ex_ready();
    r.store()
        .set_ex_path("C:\\Exports\\team.amssetup.json".into());
    r.actions().invoke_export_run();
    settle();
    assert_eq!(r.store().get_ex_phase(), ExportPhase::Done);
    assert!(r.has("team-setup.amssetup.json"));
    assert!(r.has("1.4 KiB") || r.has("1,482") || r.has("1482"));
    assert!(r.has("9f2c4e6a1b3d5f70"), "the SHA-256 is text");
    assert!(r.has("No secret values written."));
    assert!(r.has("absolute path on the source machine"));
    assert!(h::find(&r.ui, "Close").is_some());
    assert_eq!(h::focus_label(&r.ui), "Close");
}

#[test]
fn export_browse_uses_the_fake_chooser_and_is_absent_without_one() {
    let r = ex_ready();
    *r.picker.save.lock().expect("lock") = Some("C:\\Exports\\picked.amssetup.json".into());
    h::press_in_sheet(&r.ui, "Browse");
    settle();
    assert_eq!(r.store().get_ex_path(), "C:\\Exports\\picked.amssetup.json");
    assert_eq!(*r.picker.calls.lock().expect("lock"), 1);

    let r = PRig::open_with(
        ExMode::Ok,
        ImMode::Ok,
        &cfg(),
        Arc::new(InlineRunner),
        true,
        false,
    );
    r.open_export();
    assert!(h::find(&r.ui, "Browse").is_none());
}

// ---- Import: the stepper ----------------------------------------------------------------------------------

#[test]
fn import_file_step_idle_reading_ready_and_every_refusal_code() {
    let r = PRig::open(ExMode::Ok, ImMode::Ok, &cfg());
    r.open_import(-1);
    assert_eq!(r.store().get_im_phase(), ImportPhase::Idle);
    assert!(r.has("No file chosen yet."));
    assert_eq!(h::focus_label(&r.ui), "Step 1 of 4: File, heading");
    let next = h::find(&r.ui, "Next").expect("Next");
    assert_eq!(
        next.accessible_enabled(),
        Some(false),
        "Next is in the tree and inert"
    );
    r.read("setup-sample.amssetup.json");
    assert_eq!(r.store().get_im_phase(), ImportPhase::Ready);
    assert!(r.has("File read and checked"));
    assert!(r.has("Format 1"));
    assert!(r.has("1a2b3c4d5e6f7081"), "the checksum is text");
    for code in [
        "AMS-SET-001",
        "AMS-SET-002",
        "AMS-SET-003",
        "AMS-SET-004",
        "AMS-SET-010",
    ] {
        let r = PRig::open(ExMode::Ok, ImMode::Refused(code), &cfg());
        r.open_import(-1);
        r.read("setup-sample.amssetup.json");
        assert_eq!(r.store().get_im_phase(), ImportPhase::Error, "{code}");
        assert!(r.has(&format!("Error code {code}")), "{code}");
        assert!(r.has("WHAT YOU CAN DO"), "{code}");
        assert_eq!(r.store().get_im_step(), 0);
    }
}

#[test]
fn import_reading_shows_a_progress_line_until_the_read_ends() {
    let runner = Arc::new(ManualRunner::default());
    let r = PRig::open_with(ExMode::Ok, ImMode::Ok, &cfg(), runner.clone(), true, true);
    r.open_import(-1);
    runner.run_all();
    r.read("setup-sample.amssetup.json");
    assert_eq!(r.store().get_im_phase(), ImportPhase::Reading);
    assert!(r.has("Reading the file: size, syntax, format number, checksum, limits"));
    runner.run_all();
    settle();
    assert_eq!(r.store().get_im_phase(), ImportPhase::Ready);
}

#[test]
fn the_stepper_cannot_skip_a_step_and_each_step_heading_takes_focus() {
    let r = PRig::open(ExMode::Ok, ImMode::Ok, &cfg());
    r.open_import(-1);
    // step 1 without a file
    r.next();
    assert_eq!(r.store().get_im_step(), 0, "no file, no step");
    r.read("setup-sample.amssetup.json");
    r.next();
    assert_eq!(r.store().get_im_step(), 1);
    assert_eq!(h::focus_label(&r.ui), "Step 2 of 4: Servers, heading");
    // nothing picked
    for i in 0..3 {
        r.actions().invoke_import_toggle_server(i);
    }
    settle();
    r.next();
    assert_eq!(r.store().get_im_step(), 1, "no server, no step");
    assert!(r.has("Pick at least one server to enable Next."));
    r.actions().invoke_import_toggle_server(0);
    r.actions().invoke_import_toggle_server(1);
    settle();
    r.next();
    assert_eq!(r.store().get_im_step(), 2);
    assert_eq!(h::focus_label(&r.ui), "Step 3 of 4: Targets, heading");
    // no target yet
    r.next();
    assert_eq!(r.store().get_im_step(), 2, "no target, no step");
    assert!(r.has("Choose a target for every picked server to enable Next."));
    // the strip is not a control: it holds no button
    assert!(h::find(&r.ui, "Step 4 of 4: Review, not reached yet").is_some());
    r.actions().invoke_import_pick_target(2);
    settle();
    r.next();
    assert_eq!(
        r.store().get_im_step(),
        2,
        "the second server has no target yet"
    );
    r.actions().invoke_import_focus_server(1);
    r.actions().invoke_import_pick_target(3);
    settle();
    assert_eq!(r.store().get_im_with_target(), 2);
    r.next();
    assert_eq!(r.store().get_im_step(), 3);
    assert_eq!(
        h::focus_label(&r.ui),
        "Cancel",
        "the review opens on Cancel"
    );
    // Back goes one step at a time
    r.actions().invoke_import_back();
    settle();
    assert_eq!(r.store().get_im_step(), 2);
}

#[test]
fn targets_that_cannot_be_picked_stay_in_the_tree_with_their_reason_in_text() {
    let r = PRig::open(ExMode::Ok, ImMode::Ok, &cfg());
    r.open_import(-1);
    r.read("setup-sample.amssetup.json");
    r.next();
    r.next();
    for (label, reason) in [
        (
            "Copilot CLI. Read only: no verified write row",
            "Read only: no verified write row",
        ),
        (
            "Kilo. Unverified version: writes blocked",
            "Unverified version: writes blocked",
        ),
        ("Cline. Not detected", "Not detected"),
    ] {
        let e = h::find(&r.ui, label).unwrap_or_else(|| panic!("{label}"));
        assert_eq!(e.accessible_enabled(), Some(false), "{label} is inert");
        assert!(r.has(&format!("{reason}. Not picked.")), "{reason}");
    }
    let before = r.store().get_im_with_target();
    r.actions().invoke_import_pick_target(0);
    settle();
    assert_eq!(
        r.store().get_im_with_target(),
        before,
        "a read-only client cannot be picked"
    );
    for ok in ["Codex", "Kiro", "Claude Code", "Cursor"] {
        let e = h::find(&r.ui, ok).unwrap_or_else(|| panic!("{ok}"));
        assert_eq!(e.accessible_enabled(), Some(true), "{ok}");
    }
}

#[test]
fn conflict_choices_default_to_keep_target_and_have_no_merge() {
    let r = PRig::open(ExMode::Ok, ImMode::Ok, &cfg());
    r.open_import(-1);
    r.read("setup-sample.amssetup.json");
    r.next();
    r.next();
    assert_eq!(r.store().get_im_conflict(), 0);
    for o in ["Keep target", "Overwrite", "Add as a renamed copy"] {
        assert!(h::find(&r.ui, o).is_some(), "{o}");
    }
    assert!(!r.has("Merge"), "no merge choice");
    assert!(r.has("Keep target: an entry with the same name stays as it is"));
    r.actions().invoke_import_conflict(2);
    settle();
    assert!(r.has("docs-search-copy"));
    r.actions().invoke_import_conflict(1);
    settle();
    assert!(r.has("The review shows the difference first."));
}

// ---- Import: review, queue and apply -----------------------------------------------------------------------

#[test]
fn the_review_shows_plan_one_of_three_with_the_exact_file_and_opens_with_cancel() {
    let r = PRig::open(ExMode::Ok, ImMode::Ok, &cfg());
    r.to_review();
    assert_eq!(r.store().get_im_queue(), QueuePhase::Review);
    assert!(r.has("Plan 1 of 3"));
    assert!(r.has("Resolved path:"));
    assert!(r.has("Nothing has been written yet."));
    assert_eq!(h::focus_label(&r.ui), "Cancel", "the safe answer is first");
    assert!(r.has("docs-search to Codex"));
    assert_eq!(r.q.plan_count(), 1);
    assert_eq!(r.w.called("apply"), 0);
}

#[test]
fn apply_waits_for_the_review_acknowledgement() {
    let r = PRig::open(ExMode::Ok, ImMode::Ok, &cfg());
    r.to_review();
    r.apply();
    assert_eq!(r.w.called("confirm"), 0, "nothing acknowledged");
    assert_eq!(r.w.called("apply"), 0);
    let apply = h::find(&r.ui, "Apply plan 1 of 3").expect("Apply is in the tree");
    assert_eq!(apply.accessible_enabled(), Some(false));
    // the warnings alone are not enough
    let rows = r.store().get_im_rv_warnings();
    for i in 0..rows.row_count() {
        if rows.row_data(i).expect("row").needs_ack {
            r.actions()
                .invoke_import_ack_toggle(i32::try_from(i).expect("index"));
        }
    }
    settle();
    r.apply();
    assert_eq!(r.w.called("apply"), 0, "the file list is not acknowledged");
    r.store().set_im_ack_files(true);
    settle();
    r.apply();
    assert_eq!(r.w.called("confirm"), 1);
    assert_eq!(r.w.called("apply"), 1);
}

#[test]
fn three_plans_apply_one_by_one_each_with_its_own_review_and_restore_point() {
    let r = PRig::open(ExMode::Ok, ImMode::Ok, &cfg());
    r.to_review();
    for n in 1..=3 {
        assert_eq!(r.store().get_im_queue(), QueuePhase::Review, "plan {n}");
        assert_eq!(r.store().get_im_n(), n);
        assert!(r.has(&format!("Plan {n} of 3")));
        // every plan needs its own acknowledgement
        assert!(
            !r.store().get_im_ack_files(),
            "plan {n} starts unacknowledged"
        );
        r.acknowledge();
        r.apply();
    }
    assert_eq!(r.store().get_im_queue(), QueuePhase::Done);
    assert_eq!(r.w.called("apply"), 3);
    assert_eq!(r.q.plan_count(), 3);
    assert_eq!(r.store().get_im_done().row_count(), 3);
    assert!(r.has("3 of 3 plans applied and verified"));
    for i in 0..3 {
        assert!(
            r.store()
                .get_im_done()
                .row_data(i)
                .expect("row")
                .can_restore
        );
    }
    assert!(h::find(&r.ui, "Restore").is_some());
    // the secrets the target still needs: names only
    assert!(r.has("DOCS_TOKEN"));
    assert!(r.has("Needs a binding in the target client. Value hidden."));
    assert!(h::find(&r.ui, "Close").is_some());
    // Back is gone once something was applied
    assert!(h::find(&r.ui, "Back").is_none_or(|b| b.accessible_enabled() != Some(true)));
}

#[test]
fn a_refused_plan_stops_the_queue_and_leaves_the_earlier_plan_applied() {
    let r = PRig::open(ExMode::Ok, ImMode::Ok, &cfg());
    *r.q.refuse_plan.lock().expect("lock") = Some(2);
    r.to_review();
    r.acknowledge();
    r.apply();
    assert_eq!(r.store().get_im_queue(), QueuePhase::Refused);
    assert_eq!(r.store().get_im_n(), 2);
    assert!(r.has("Error code AMS-SET-012"));
    assert!(r.has("Stopped at the first refusal."));
    assert_eq!(
        r.w.called("apply"),
        1,
        "plan 1 applied, nothing after the refusal"
    );
    assert_eq!(r.q.plan_count(), 2, "plan 3 was never built");
    assert_eq!(r.store().get_im_done().row_count(), 1);
    // nothing more can be applied
    r.acknowledge();
    r.apply();
    assert_eq!(r.w.called("apply"), 1);
    assert!(h::find(&r.ui, "Close").is_some());
}

#[test]
fn a_refusal_of_the_first_plan_applies_nothing() {
    let r = PRig::open(ExMode::Ok, ImMode::Ok, &cfg());
    *r.q.refuse_plan.lock().expect("lock") = Some(1);
    r.to_review();
    assert_eq!(r.store().get_im_queue(), QueuePhase::Refused);
    assert_eq!(r.w.called("apply"), 0);
    assert_eq!(r.store().get_im_done().row_count(), 0);
}

#[test]
fn read_only_mode_reads_and_shows_but_builds_and_applies_no_plan() {
    let r = PRig::open_read_only(ExMode::Ok, ImMode::Ok, &cfg());
    r.to_review();
    assert_eq!(r.store().get_im_step(), 3);
    assert!(r.has("Switch to Standard mode to apply"));
    assert_eq!(r.q.plan_count(), 0, "no plan in Read-only mode");
    r.store().set_im_ack_files(true);
    r.apply();
    assert_eq!(r.w.called("apply"), 0);
    assert_eq!(r.store().get_im_queue(), QueuePhase::Idle);
}

#[test]
fn back_from_the_review_drops_the_plan_and_close_drops_it_too() {
    let r = PRig::open(ExMode::Ok, ImMode::Ok, &cfg());
    r.to_review();
    r.actions().invoke_import_back();
    settle();
    assert_eq!(r.store().get_im_step(), 2);
    assert_eq!(r.w.called("cancel_plan"), 1);
    r.next();
    assert_eq!(r.q.plan_count(), 2, "a new plan is built on the way back");
    h::key(&r.ui, Key::Escape);
    assert_eq!(r.nav().get_sheet(), SheetKind::None);
    assert_eq!(r.w.called("cancel_plan"), 2, "closing drops the held plan");
    assert_eq!(r.w.called("apply"), 0);
}

#[test]
fn restore_of_an_applied_plan_opens_the_restore_review_and_closes_the_sheet() {
    let r = PRig::open(ExMode::Ok, ImMode::Ok, &cfg());
    r.to_review();
    for _ in 0..3 {
        r.acknowledge();
        r.apply();
    }
    r.actions().invoke_import_restore(1);
    settle();
    assert_eq!(r.nav().get_sheet(), SheetKind::None);
    assert_eq!(r.nav().get_route(), Route::Restore);
    assert_eq!(r.w.called("restore_preview"), 1);
}

// ---- keyboard, focus return, scaling --------------------------------------------------------------------

#[test]
fn escape_closes_each_sheet_and_focus_returns_to_the_button_that_opened_it() {
    let r = PRig::open(ExMode::Ok, ImMode::Ok, &cfg());
    h::press(&r.ui, "Export setup file");
    settle();
    assert_eq!(r.nav().get_sheet(), SheetKind::ExportSetup);
    h::key(&r.ui, Key::Escape);
    settle();
    assert_eq!(r.nav().get_sheet(), SheetKind::None);
    assert_eq!(h::focus_label(&r.ui), "Export setup file");
    h::press(&r.ui, "Import setup file");
    settle();
    assert_eq!(r.nav().get_sheet(), SheetKind::ImportSetup);
    h::key(&r.ui, Key::Escape);
    settle();
    assert_eq!(r.nav().get_sheet(), SheetKind::None);
    assert_eq!(h::focus_label(&r.ui), "Import setup file");
}

#[test]
fn the_keyboard_walk_stays_inside_each_sheet_and_wraps() {
    let r = ex_ready();
    r.store()
        .set_ex_path("C:\\Exports\\team.amssetup.json".into());
    settle();
    let mut seen = Vec::new();
    for _ in 0..40 {
        h::tab(&r.ui);
        seen.push(h::focus_label(&r.ui));
    }
    for must in [
        "Output file path",
        "Cancel",
        "Export",
        "Servers and output file, heading",
    ] {
        assert!(seen.iter().any(|s| s == must), "{must} in {seen:?}");
    }
    assert!(
        seen.iter()
            .all(|s| s != "Skip to content" && s != "Export setup file"),
        "the page behind the sheet is out of the walk: {seen:?}"
    );
    // Shift+Tab walks back
    h::shift_tab(&r.ui);
    let back = h::focus_label(&r.ui);
    assert!(!back.is_empty());

    let r = PRig::open(ExMode::Ok, ImMode::Ok, &cfg());
    r.open_import(2);
    r.read("setup-sample.amssetup.json");
    let mut seen = Vec::new();
    for _ in 0..40 {
        h::tab(&r.ui);
        seen.push(h::focus_label(&r.ui));
    }
    for must in ["Setup file path", "Read file", "Cancel", "Next"] {
        assert!(seen.iter().any(|s| s == must), "{must} in {seen:?}");
    }
    assert!(seen.iter().all(|s| s != "Skip to content"), "{seen:?}");
}

#[test]
fn space_toggles_a_server_and_the_arrow_keys_move_the_conflict_choice() {
    let r = ex_ready();
    h::tab_to(&r.ui, "docs-search", 12).expect("the first server takes focus");
    assert_eq!(r.store().get_ex_checked(), 4);
    h::space(&r.ui);
    assert_eq!(r.store().get_ex_checked(), 3);
    h::space(&r.ui);
    assert_eq!(r.store().get_ex_checked(), 4);
    drop(r);

    let r = PRig::open(ExMode::Ok, ImMode::Ok, &cfg());
    r.open_import(-1);
    r.read("setup-sample.amssetup.json");
    r.next();
    r.next();
    h::tab_to(&r.ui, "Keep target", 30).expect("the conflict choice takes focus");
    h::key(&r.ui, Key::RightArrow);
    assert_eq!(r.store().get_im_conflict(), 1);
    h::key(&r.ui, Key::RightArrow);
    assert_eq!(r.store().get_im_conflict(), 2);
}

fn boxes_inside(r: &PRig, w: f32) -> Vec<String> {
    collisions::boxes(&r.ui, true)
        .into_iter()
        .filter(|b| b.x1 > w + 1.0 || b.x0 < -1.0)
        .map(|b| format!("{} ({:.0} to {:.0})", b.name, b.x0, b.x1))
        .collect()
}

fn open_all_states(r: &PRig, step: i32) {
    match step {
        0 => r.open_export(),
        1 => {
            r.open_import(2);
            r.read("setup-sample.amssetup.json");
        }
        2 => {
            r.open_import(2);
            r.read("setup-sample.amssetup.json");
            r.next();
        }
        3 => {
            r.open_import(2);
            r.read("setup-sample.amssetup.json");
            r.next();
            r.next();
        }
        _ => r.to_review(),
    }
}

#[test]
fn text_size_2_25_and_the_narrow_layout_leave_nothing_clipped_or_overlapping() {
    for (scale, size) in [
        (1.0_f32, (1280.0_f32, 3200.0_f32)),
        (2.25, (1280.0, 6000.0)),
        (1.0, (400.0, 4000.0)),
        (2.25, (640.0, 9000.0)),
    ] {
        for step in 0..5 {
            let r = PRig::open(
                ExMode::Blocked,
                ImMode::Ok,
                &Config {
                    size,
                    text_scale: scale,
                    ..Config::default()
                },
            );
            open_all_states(&r, step);
            if step == 0 {
                r.store()
                    .set_ex_path("C:\\Exports\\team.amssetup.json".into());
                r.actions().invoke_export_run();
                settle();
            }
            h::settle();
            let wide = boxes_inside(&r, size.0);
            assert!(
                wide.is_empty(),
                "scale {scale}, width {}, step {step}: {wide:?}",
                size.0
            );
            let (pairs, _, n) = collisions::collisions(&r.ui, true);
            assert!(n > 4, "the sheet is in the tree");
            assert!(
                pairs.is_empty(),
                "scale {scale}, width {}, step {step}: {pairs:?}",
                size.0
            );
        }
    }
}

#[test]
fn wcag_text_spacing_adds_no_overlap_on_the_sheets() {
    for step in 0..5 {
        let r = PRig::open(
            ExMode::Ok,
            ImMode::Ok,
            &Config {
                size: (1280.0, 6000.0),
                spacing: h::WCAG_SPACING,
                ..Config::default()
            },
        );
        open_all_states(&r, step);
        h::settle();
        let (pairs, _, _) = collisions::collisions(&r.ui, true);
        assert!(pairs.is_empty(), "step {step}: {pairs:?}");
    }
}

// ---- redaction and the accessibility tree -------------------------------------------------------------------

#[test]
fn no_secret_value_reaches_a_rendered_string_or_an_accessible_name_in_any_state() {
    let leaks = |r: &PRig, what: &str| {
        for s in h::all_strings(&r.ui) {
            assert!(!s.contains(CANARY), "{what}: {s}");
            assert!(!s.contains("sk-"), "{what}: {s}");
            assert!(!s.contains("Bearer "), "{what}: {s}");
        }
    };
    for mode in [
        ExMode::Ok,
        ExMode::Blocked,
        ExMode::Exists,
        ExMode::WriteFailed,
    ] {
        let r = PRig::open(mode, ImMode::Ok, &cfg());
        r.open_export();
        leaks(&r, "export ready");
        r.store()
            .set_ex_path("C:\\Exports\\team.amssetup.json".into());
        r.actions().invoke_export_run();
        settle();
        leaks(&r, "export result");
    }
    let r = PRig::open(ExMode::Ok, ImMode::Ok, &cfg());
    r.open_import(-1);
    for step in 0..4 {
        leaks(&r, "import step");
        if step == 0 {
            r.read("setup-sample.amssetup.json");
        } else if step == 2 {
            r.actions().invoke_import_pick_target(2);
            r.actions().invoke_import_focus_server(1);
            r.actions().invoke_import_pick_target(2);
            r.actions().invoke_import_focus_server(2);
            r.actions().invoke_import_pick_target(2);
            settle();
        }
        r.next();
    }
    leaks(&r, "review");
    r.acknowledge();
    for _ in 0..3 {
        r.apply();
        leaks(&r, "applied");
        r.acknowledge();
    }
}

#[test]
fn every_control_of_the_sheets_has_an_accessible_name_and_disabled_ones_stay_in_the_tree() {
    let r = ex_ready();
    for e in h::all(&r.ui) {
        let role = h::role_of(&e);
        if matches!(
            role.as_str(),
            "Button" | "Checkbox" | "TextInput" | "RadioButton"
        ) {
            assert!(
                e.accessible_label().is_some_and(|l| !l.is_empty()),
                "unnamed {role}"
            );
        }
    }
    let go = h::find(&r.ui, "Export").expect("Export is in the tree while inert");
    assert_eq!(go.accessible_enabled(), Some(false));
    let r = PRig::open(ExMode::Ok, ImMode::Ok, &cfg());
    r.open_import(-1);
    for e in h::all(&r.ui) {
        let role = h::role_of(&e);
        if matches!(
            role.as_str(),
            "Button" | "Checkbox" | "TextInput" | "RadioButton"
        ) {
            assert!(
                e.accessible_label().is_some_and(|l| !l.is_empty()),
                "unnamed {role}"
            );
        }
    }
    for l in ["Next", "Cancel", "Read file"] {
        assert!(h::find(&r.ui, l).is_some(), "{l}");
    }
}

#[test]
fn the_page_behind_each_sheet_is_disabled_not_hidden() {
    let r = ex_ready();
    let e = h::find(&r.ui, "Import setup file").expect("the button behind the sheet");
    assert_eq!(e.accessible_enabled(), Some(false));
    drop(r);
    let r = PRig::open(ExMode::Ok, ImMode::Ok, &cfg());
    r.open_import(-1);
    let e = h::find(&r.ui, "Export setup file").expect("the button behind the sheet");
    assert_eq!(e.accessible_enabled(), Some(false));
}

#[test]
fn the_file_chooser_fills_the_import_path_and_never_reads_the_file_itself() {
    let r = PRig::open(ExMode::Ok, ImMode::Ok, &cfg());
    r.open_import(-1);
    *r.picker.open.lock().expect("lock") = Some("C:\\Imports\\sample.amssetup.json".into());
    h::press_in_sheet(&r.ui, "Browse");
    settle();
    assert_eq!(r.store().get_im_path(), "C:\\Imports\\sample.amssetup.json");
    assert_eq!(
        r.setup.called("import_read"),
        0,
        "choosing a file reads nothing"
    );
    // a path typed after a read drops the read
    r.read("a.amssetup.json");
    assert_eq!(r.store().get_im_phase(), ImportPhase::Ready);
    r.actions().invoke_import_path_edited("b".into());
    settle();
    assert_eq!(r.store().get_im_phase(), ImportPhase::Idle);
}

// ---- evidence ------------------------------------------------------------------------------------------

/// Renders every state of both sheets headless (software renderer into a buffer, no window) to PNG files in a
/// scratch folder under the temporary directory. Run on demand:
/// `cargo test -p ams-ui p7_screenshots -- --ignored --nocapture`.
#[test]
#[ignore = "writes PNG files to the temporary directory"]
fn p7_screenshots() {
    let dir = std::env::temp_dir().join("ams-p7-shots");
    for set in [ColorSet::Dark, ColorSet::Light] {
        let tag = if set == ColorSet::Dark {
            "dark"
        } else {
            "light"
        };
        let c = Config {
            set,
            size: (1280.0, 900.0),
            ..Config::default()
        };
        let shoot = |r: &PRig, name: &str| {
            settle();
            let (w, hh) = h::save_png(&r.ui, &dir.join(format!("{tag}-setup-{name}.png")));
            println!("{tag}-setup-{name}.png {w}x{hh}");
        };
        let r = PRig::open(ExMode::Ok, ImMode::Ok, &c);
        shoot(&r, "inventory");
        r.open_export();
        shoot(&r, "export-ready");
        r.store()
            .set_ex_path("C:\\Exports\\team.amssetup.json".into());
        r.actions().invoke_export_run();
        settle();
        shoot(&r, "export-done");
        let r = PRig::open(ExMode::Blocked, ImMode::Ok, &c);
        r.open_export();
        r.store()
            .set_ex_path("C:\\Exports\\team.amssetup.json".into());
        r.actions().invoke_export_run();
        settle();
        shoot(&r, "export-blocked");
        let r = PRig::open(ExMode::Ok, ImMode::Refused("AMS-SET-002"), &c);
        r.open_import(-1);
        shoot(&r, "import-file-empty");
        r.read("setup-sample.amssetup.json");
        shoot(&r, "import-file-error");
        let r = PRig::open(ExMode::Ok, ImMode::Ok, &c);
        r.open_import(2);
        r.read("setup-sample.amssetup.json");
        shoot(&r, "import-file-ready");
        r.next();
        shoot(&r, "import-servers");
        r.next();
        shoot(&r, "import-targets");
        r.next();
        shoot(&r, "import-review");
        r.acknowledge();
        r.apply();
        shoot(&r, "import-review-plan-2");
        r.acknowledge();
        r.apply();
        r.acknowledge();
        r.apply();
        shoot(&r, "import-done");
        let r = PRig::open(ExMode::Ok, ImMode::Ok, &c);
        *r.q.refuse_plan.lock().expect("lock") = Some(2);
        r.to_review();
        r.acknowledge();
        r.apply();
        shoot(&r, "import-refused");
        let r = PRig::open_read_only(ExMode::Ok, ImMode::Ok, &c);
        r.to_review();
        shoot(&r, "import-read-only");
    }
}
