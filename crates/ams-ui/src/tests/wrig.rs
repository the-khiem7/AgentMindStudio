//! The headless rig of the write flow: the real window and both controllers on the Slint testing
//! backend, the fake read service and the fake write service, Standard mode (writes offered) unless a
//! test asks for read-only. No window is shown, no operating-system input is sent.

use super::fake::{Behavior, FakeService};
use super::fakewrite::{FakeWrite, WBehavior};
use super::harness::{self as h, Config, InlineRunner, init, settle};
use crate::AppWindow;
use crate::controller::{Controller, Runner};
use crate::generated::{Actions, ApplyPhase, Nav, PageState, Route, SheetKind, Store, Tokens};
use crate::writectl::WriteController;
use slint::ComponentHandle;
use slint::platform::WindowEvent;
use std::sync::Arc;

pub(crate) struct WRig {
    pub ui: AppWindow,
    pub svc: Arc<FakeService>,
    pub w: Arc<FakeWrite>,
    _controller: Arc<Controller>,
    _writes: Arc<WriteController>,
}

impl WRig {
    pub(crate) fn open(wb: WBehavior, cfg: &Config) -> WRig {
        Self::open_with(wb, cfg, Arc::new(InlineRunner), true)
    }

    pub(crate) fn open_read_only(wb: WBehavior, cfg: &Config) -> WRig {
        Self::open_with(wb, cfg, Arc::new(InlineRunner), false)
    }

    pub(crate) fn open_with(
        wb: WBehavior,
        cfg: &Config,
        runner: Arc<dyn Runner>,
        standard: bool,
    ) -> WRig {
        init();
        let svc = Arc::new(FakeService::with(Behavior {
            long_names: wb.long_names,
            ..Default::default()
        }));
        let w = Arc::new(FakeWrite::with(wb));
        let ui = AppWindow::new().expect("create the window");
        let tokens = ui.global::<Tokens>();
        tokens.set_high_contrast(cfg.set == h::ColorSet::HighContrast);
        tokens.set_scheme_override(if cfg.set == h::ColorSet::Light { 1 } else { 2 });
        tokens.set_text_scale(cfg.text_scale);
        tokens.set_letter(cfg.spacing.0);
        tokens.set_line_factor(cfg.spacing.1);
        tokens.set_space_scale(cfg.spacing.2);
        ui.invoke_apply_scheme();
        ui.global::<Nav>().set_route(cfg.route);
        let controller = Controller::install(&ui, svc.clone(), runner);
        let writes = WriteController::install(&ui, Arc::clone(&controller), w.clone());
        tokens.set_scheme_override(if cfg.set == h::ColorSet::Light { 1 } else { 2 });
        ui.invoke_apply_scheme();
        ui.show().expect("show on the testing backend");
        let win = ui.window();
        win.dispatch_event(WindowEvent::WindowActiveChanged(true));
        win.set_size(slint::LogicalSize::new(cfg.size.0, cfg.size.1));
        settle();
        ui.global::<Nav>().set_read_only(!standard);
        settle();
        WRig {
            ui,
            svc,
            w,
            _controller: controller,
            _writes: writes,
        }
    }

    pub(crate) fn nav(&self) -> Nav<'_> {
        self.ui.global::<Nav>()
    }

    pub(crate) fn store(&self) -> Store<'_> {
        self.ui.global::<Store>()
    }

    pub(crate) fn actions(&self) -> Actions<'_> {
        self.ui.global::<Actions>()
    }

    pub(crate) fn go(&self, r: Route) {
        self.nav().set_route(r);
        settle();
    }

    /// Opens the detail of an MCP item in Inventory (the second row, primary-alias) and chooses Plan a change.
    pub(crate) fn plan_page(&self) {
        self.go(Route::Inventory);
        self.actions().invoke_open_node(1);
        settle();
        self.actions().invoke_plan_from_detail();
        settle();
    }

    /// Builds the default plan (add to Kilo, merge supported fields).
    pub(crate) fn build_default_plan(&self) {
        self.plan_page();
        self.actions().invoke_build_plan(0, 4, 3);
        settle();
    }

    /// Plan page, plan built, apply sheet open, nothing acknowledged.
    pub(crate) fn review(&self) {
        self.build_default_plan();
        self.actions().invoke_open_review();
        settle();
    }

    /// Acknowledges every warning that needs it and the files.
    pub(crate) fn acknowledge_all(&self) {
        let n = slint::Model::row_count(&self.store().get_review_warnings());
        for i in 0..n {
            let row = slint::Model::row_data(&self.store().get_review_warnings(), i).expect("row");
            if row.needs_ack && !row.acked {
                self.actions()
                    .invoke_toggle_ack(i32::try_from(i).expect("row index"));
            }
        }
        self.store().set_ack_targets(true);
        settle();
    }

    pub(crate) fn phase(&self) -> ApplyPhase {
        self.store().get_apply_phase()
    }

    pub(crate) fn sheet_open(&self) -> bool {
        self.nav().get_sheet() == SheetKind::Apply
    }

    pub(crate) fn state_of(&self, r: Route) -> PageState {
        let s = self.store();
        match r {
            Route::Compare => s.get_compare_state(),
            Route::Plan => s.get_plan_state(),
            Route::Activity => s.get_activity_state(),
            Route::Restore => s.get_restore_state(),
            Route::RawConfig => s.get_rawedit_state(),
            _ => s.get_overview_state(),
        }
    }
}
