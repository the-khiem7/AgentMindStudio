//! The headless rig of the Skills page: the real window and the three controllers on the Slint testing
//! backend, the fake read, write and skills services, Standard mode unless a test asks for read-only. No
//! window is shown, no operating-system input is sent.

use super::fake::{Behavior, FakeService};
use super::fakeskills::{FakeSkills, SkBehavior};
use super::fakewrite::{FakeWrite, WBehavior};
use super::harness::{self as h, Config, InlineRunner, ManualRunner, init, settle};
use crate::AppWindow;
use crate::controller::{Controller, Runner};
use crate::generated::{
    Actions, ApplyPhase, Nav, Route, SheetKind, SkillsActions, SkillsStore, Store, Tokens,
};
use crate::skillsctl::SkillsController;
use crate::writectl::WriteController;
use slint::platform::WindowEvent;
use slint::{ComponentHandle, Model};
use std::sync::Arc;

pub(crate) struct SRig {
    pub ui: AppWindow,
    pub sk: Arc<FakeSkills>,
    pub w: Arc<FakeWrite>,
    pub svc: Arc<FakeService>,
    _controller: Arc<Controller>,
    _writes: Arc<WriteController>,
    _skills: Arc<SkillsController>,
}

impl SRig {
    pub(crate) fn open(b: SkBehavior, cfg: &Config) -> SRig {
        Self::open_with(b, cfg, Arc::new(InlineRunner), true)
    }

    pub(crate) fn open_read_only(b: SkBehavior, cfg: &Config) -> SRig {
        Self::open_with(b, cfg, Arc::new(InlineRunner), false)
    }

    /// Holds every service reply until the test delivers it, to look at the busy state.
    pub(crate) fn open_manual(b: SkBehavior, cfg: &Config) -> (SRig, Arc<ManualRunner>) {
        let runner = Arc::new(ManualRunner::default());
        let r = Self::open_with(b, cfg, runner.clone(), true);
        (r, runner)
    }

    pub(crate) fn open_with(
        b: SkBehavior,
        cfg: &Config,
        runner: Arc<dyn Runner>,
        standard: bool,
    ) -> SRig {
        init();
        let svc = Arc::new(FakeService::with(Behavior {
            long_names: b.long_names,
            ..Default::default()
        }));
        let w = Arc::new(FakeWrite::with(WBehavior::default()));
        let sk = Arc::new(FakeSkills::with(b));
        let ui = AppWindow::new().expect("create the window");
        let tokens = ui.global::<Tokens>();
        tokens.set_high_contrast(cfg.set == h::ColorSet::HighContrast);
        tokens.set_scheme_override(if cfg.set == h::ColorSet::Light { 1 } else { 2 });
        tokens.set_text_scale(cfg.text_scale);
        tokens.set_letter(cfg.spacing.0);
        tokens.set_line_factor(cfg.spacing.1);
        tokens.set_space_scale(cfg.spacing.2);
        ui.invoke_apply_scheme();
        ui.global::<Nav>().set_read_only(!standard);
        let controller = Controller::install(&ui, svc.clone(), runner);
        let writes = WriteController::install(&ui, Arc::clone(&controller), w.clone());
        let skills = SkillsController::install(
            &ui,
            Arc::clone(&controller),
            sk.clone(),
            Some(Arc::clone(&writes)),
        );
        tokens.set_scheme_override(if cfg.set == h::ColorSet::Light { 1 } else { 2 });
        ui.invoke_apply_scheme();
        ui.show().expect("show on the testing backend");
        let win = ui.window();
        win.dispatch_event(WindowEvent::WindowActiveChanged(true));
        win.set_size(slint::LogicalSize::new(cfg.size.0, cfg.size.1));
        settle();
        // the first load of Settings reads the mode from the fake; the test decides the mode
        ui.global::<Nav>().set_read_only(!standard);
        ui.global::<Nav>().set_route(cfg.route);
        settle();
        SRig {
            ui,
            sk,
            w,
            svc,
            _controller: controller,
            _writes: writes,
            _skills: skills,
        }
    }

    pub(crate) fn nav(&self) -> Nav<'_> {
        self.ui.global::<Nav>()
    }

    pub(crate) fn store(&self) -> SkillsStore<'_> {
        self.ui.global::<SkillsStore>()
    }

    pub(crate) fn actions(&self) -> SkillsActions<'_> {
        self.ui.global::<SkillsActions>()
    }

    pub(crate) fn wstore(&self) -> Store<'_> {
        self.ui.global::<Store>()
    }

    /// Opens the Skills page and lets its first loads finish.
    pub(crate) fn skills(&self) {
        self.nav().set_route(Route::Skills);
        settle();
    }

    /// Chooses the targets by label.
    pub(crate) fn pick(&self, label_prefix: &str) {
        let rows = self.store().get_targets();
        for i in 0..rows.row_count() {
            let row = rows.row_data(i).expect("row");
            if row.label.starts_with(label_prefix) && !row.selected {
                self.actions()
                    .invoke_toggle_target(i32::try_from(i).expect("index"));
            }
        }
        settle();
    }

    /// Search, confirm the run (telemetry off) and let the reply arrive.
    pub(crate) fn search(&self, q: &str) {
        self.actions().invoke_ask_search(q.into());
        settle();
        self.actions().invoke_confirm_run();
        settle();
    }

    /// Preview a source on the chosen targets and confirm the run.
    pub(crate) fn preview(&self, source: &str) {
        self.actions().invoke_ask_preview(source.into(), "".into());
        settle();
        self.actions().invoke_confirm_run();
        settle();
    }

    /// Opens the apply sheet for the install of a source on Codex CLI.
    pub(crate) fn review(&self) {
        self.skills();
        self.pick("Codex CLI");
        self.preview("https://example.invalid/pkg");
        self.actions().invoke_review_plan();
        settle();
    }

    /// Acknowledges every extra confirmation and the folders.
    pub(crate) fn acknowledge_all(&self) {
        let n = self.wstore().get_review_extras().row_count();
        for i in 0..n {
            let row = self.wstore().get_review_extras().row_data(i).expect("row");
            if row.needs_ack && !row.acked {
                self.ui
                    .global::<Actions>()
                    .invoke_toggle_extra_ack(i32::try_from(i).expect("index"));
            }
        }
        self.wstore().set_ack_targets(true);
        settle();
    }

    pub(crate) fn phase(&self) -> ApplyPhase {
        self.wstore().get_apply_phase()
    }

    pub(crate) fn sheet_open(&self) -> bool {
        self.nav().get_sheet() == SheetKind::Apply
    }

    pub(crate) fn route(&self) -> Route {
        self.nav().get_route()
    }
}
