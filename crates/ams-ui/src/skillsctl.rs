//! The Skills page controller (FR-MKT-1 to FR-MKT-13). It turns the `SkillsActions` of the page into
//! `SkillsService` calls that run through the shared runner (a worker thread in the product, inline in
//! tests) and writes each reply into `SkillsStore` on the UI thread. It holds redacted view data only.
//!
//! A runner command never starts without the user's confirmation of the exact command and the telemetry
//! state (INV-16), a package is only previewed until the user reviews its plan, and a plan is applied only
//! through the apply sheet of the write flow, which keeps Apply inert until every acknowledgement is given.
//! Progress of a run is collected from the worker in a mailbox and drawn by a repeating one-shot timer at
//! 20 Hz at most (AMS-D36).

use crate::controller::{Controller, Reply};
use crate::convert as cv;
use crate::convert_write as cw;
use crate::generated::{
    AppWindow, Nav, PageState, Route, SkFile, SkFinding, SkHit, SkHook, SkInst, SkPkg, SkTarget,
    SkillsActions, SkillsStore,
};
use crate::writectl::{ExternalReview, Extra, WriteController};
use ams_service_api::{CancelToken, ServiceError, SkillsService};
use ams_view::{
    ApplyEvent, ApplyOutcome, ApplyResultView, ChangeRow, CompatView, DiffKind, DiffRow,
    InstallModeView, InstalledSkillsView, OpId, PathOutcome, PathProgressView, PlanReview,
    ReviewKind, RunPreviewView, RunnerStateView, RunnerStatusView, SafePart, SafeText,
    SkillChangeKind, SkillFindView, SkillInitView, SkillOperationKind, SkillPlanView,
    SkillPreviewId, SkillPreviewView, SkillProgressEvent, SkillRef, SkillScopeView,
    SkillSourceRequest, SkillStageView, SkillTargetId, SkillTargetView, SnapshotNote, StageView,
    TargetReview, TelemetryStateView, WarningKind,
};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel, Weak};
use std::sync::{Arc, Mutex, MutexGuard, Weak as ArcWeak};
use std::time::Duration;

/// How often a running command is drawn: 20 Hz at most.
const POLL: Duration = Duration::from_millis(50);

/// The most files of one package the page lists; the rest is counted.
const SHOWN_FILES: usize = 60;

/// The most change rows the apply sheet lists; the rest is counted.
const SHOWN_CHANGES: usize = 200;

/// The snapshot cap shown beside the size of a plan (AMS-D30).
const SNAPSHOT_CAP: u64 = 5 * 1024 * 1024 * 1024;

#[derive(Clone, Debug)]
enum Pending {
    InstallRunner,
    Find(String),
    Preview(SkillSourceRequest),
    Update(SkillRef),
    Init(String, Vec<SkillTargetId>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verb {
    Install,
    Update,
    Remove,
    NewSkill,
    /// Puts back the folder an earlier operation of the Activity list replaced or removed.
    Restore,
}

impl Verb {
    const fn word(self) -> &'static str {
        match self {
            Verb::Install => "Install",
            Verb::Update => "Update",
            Verb::Remove => "Remove",
            Verb::NewSkill => "Install the new skill",
            Verb::Restore => "Restore",
        }
    }
    const fn done(self) -> &'static str {
        match self {
            Verb::Install | Verb::NewSkill => "Installed",
            Verb::Update => "Updated",
            Verb::Remove => "Removed",
            Verb::Restore => "Restored",
        }
    }
}

struct Held {
    id: SkillPreviewId,
    verb: Verb,
    /// The plan `plan_update` made together with the preview, until the review takes it.
    plan: Option<SkillPlanView>,
}

#[derive(Default)]
struct SState {
    target_ids: Vec<SkillTargetId>,
    writable: Vec<bool>,
    notes: Vec<String>,
    installed: Vec<(SkillRef, Option<String>)>,
    pending: Option<Pending>,
    cancel: Option<CancelToken>,
    running: bool,
    run_seq: u64,
    status_seq: u64,
    held: Option<Held>,
}

pub(crate) struct SkillsController {
    ui: Weak<AppWindow>,
    controller: Arc<Controller>,
    skills: Arc<dyn SkillsService>,
    writes: Option<Arc<WriteController>>,
    state: Mutex<SState>,
    mailbox: Arc<Mutex<Vec<SkillProgressEvent>>>,
}

fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(items))
}

fn s(t: &SafeText) -> SharedString {
    t.as_str().into()
}

fn tele(t: TelemetryStateView, confirmed: bool) -> String {
    match (t, confirmed) {
        (TelemetryStateView::Off, true) => "Off".to_owned(),
        (TelemetryStateView::Off, false) => "Off, not confirmed yet".to_owned(),
        (TelemetryStateView::On, _) => "On".to_owned(),
    }
}

fn stage_text(st: SkillStageView) -> (&'static str, f32) {
    match st {
        SkillStageView::CheckRunner => ("Checking the runner", 0.1),
        SkillStageView::Stage => ("Preparing a staging folder", 0.2),
        SkillStageView::Fetch => ("Fetching the package", 0.4),
        SkillStageView::Inspect => ("Inspecting the package", 0.7),
        SkillStageView::Plan => ("Preparing the plan", 0.9),
        SkillStageView::Done => ("Done", 1.0),
        SkillStageView::Cancelled => ("Cancelled", 0.0),
    }
}

/// A catalogue error for a state the page itself found (no service answer is involved).
fn page_error(
    code: &'static str,
    what: &'static str,
    protected: &'static str,
    next: &'static str,
) -> ServiceError {
    ServiceError {
        code,
        what_failed: SafeText::from_catalogue(what),
        what_was_protected: SafeText::from_catalogue(protected),
        cause: None,
        next_action: SafeText::from_catalogue(next),
    }
}

impl SkillsController {
    /// Wires every skills `Actions` callback of `ui` to a new controller.
    pub(crate) fn install(
        ui: &AppWindow,
        controller: Arc<Controller>,
        skills: Arc<dyn SkillsService>,
        writes: Option<Arc<WriteController>>,
    ) -> Arc<SkillsController> {
        let c = Arc::new(SkillsController {
            ui: ui.as_weak(),
            controller,
            skills,
            writes,
            state: Mutex::new(SState::default()),
            mailbox: Arc::new(Mutex::new(Vec::new())),
        });
        let a = ui.global::<SkillsActions>();
        let k = || Arc::clone(&c);
        a.on_skills_navigated({
            let c = k();
            move |route| c.navigated(route)
        });
        a.on_set_view({
            let c = k();
            move |i| c.set_view(i)
        });
        a.on_refresh({
            let c = k();
            move || c.refresh()
        });
        a.on_ask_runner_install({
            let c = k();
            move || c.ask_runner_install()
        });
        a.on_ask_search({
            let c = k();
            move |q| c.ask_search(q.as_str())
        });
        a.on_ask_preview({
            let c = k();
            move |source, skill| c.ask_preview(source.as_str(), skill.as_str())
        });
        a.on_toggle_target({
            let c = k();
            move |i| c.toggle_target(i)
        });
        a.on_set_telemetry_choice({
            let c = k();
            move |i| c.set_telemetry_choice(i)
        });
        a.on_confirm_run({
            let c = k();
            move || c.confirm_run()
        });
        a.on_decline_run({
            let c = k();
            move || c.decline_run()
        });
        a.on_cancel_run({
            let c = k();
            move || c.cancel_run()
        });
        a.on_review_plan({
            let c = k();
            move || c.review_plan()
        });
        a.on_discard_preview({
            let c = k();
            move || c.discard_preview()
        });
        a.on_ask_update({
            let c = k();
            move |i| c.ask_update(i)
        });
        a.on_ask_remove({
            let c = k();
            move |i| c.ask_remove(i)
        });
        a.on_ask_init({
            let c = k();
            move |name| c.ask_init(name.as_str())
        });
        if let Some(w) = &c.writes {
            // the Restore button of an Activity row that changed a skill folder (AMS-D108)
            let weak = Arc::downgrade(&c);
            w.set_skill_restore(Arc::new(move |op| {
                if let Some(c) = weak.upgrade() {
                    c.ask_restore(op);
                }
            }));
        }
        a.on_dismiss_error({
            let c = k();
            move || c.with_ui(|ui| ui.global::<SkillsStore>().set_op_failed(false))
        });
        c
    }

    fn lock(&self) -> MutexGuard<'_, SState> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn with_ui(&self, f: impl FnOnce(&AppWindow)) {
        if let Some(ui) = self.ui.upgrade() {
            f(&ui);
        }
    }

    fn read_ui<T: Default>(&self, f: impl FnOnce(&AppWindow) -> T) -> T {
        self.ui.upgrade().map(|ui| f(&ui)).unwrap_or_default()
    }

    /// Skills works only in Standard mode (FR-SAFE-5). The page already shows its actions off in
    /// read-only mode; this is the second check.
    fn standard(&self) -> bool {
        self.read_ui(|ui| !ui.global::<Nav>().get_read_only())
    }

    /// Runs `work` away from the UI thread, then `done` on the UI thread with its result.
    fn spawn<T: Send + 'static>(
        self: &Arc<Self>,
        work: impl FnOnce() -> T + Send + 'static,
        done: impl FnOnce(&Arc<Self>, T) + Send + 'static,
    ) {
        let me = Arc::clone(self);
        self.controller.submit(Box::new(move || {
            let value = work();
            Reply::Ui(Box::new(move || done(&me, value)))
        }));
    }

    fn navigated(self: &Arc<Self>, route: Route) {
        if route == Route::Skills && self.standard() {
            self.refresh();
        }
    }

    // ---- status, targets and the installed list ---------------------------------------------------------

    fn refresh(self: &Arc<Self>) {
        if !self.standard() {
            return;
        }
        let seq = {
            let mut st = self.lock();
            st.status_seq += 1;
            st.status_seq
        };
        self.with_ui(|ui| {
            let store = ui.global::<SkillsStore>();
            if store.get_runner_state() != PageState::Ready {
                store.set_runner_state(PageState::Loading);
            }
            if matches!(
                store.get_installed_state(),
                PageState::Empty | PageState::Error
            ) {
                store.set_installed_state(PageState::Loading);
            }
        });
        let svc = Arc::clone(&self.skills);
        self.spawn(
            move || svc.runner_status(),
            move |me, r| me.on_status(seq, r),
        );
        let svc = Arc::clone(&self.skills);
        self.spawn(
            move || svc.skill_targets(),
            move |me, r| me.on_targets(seq, r),
        );
    }

    fn on_status(self: &Arc<Self>, seq: u64, r: Result<RunnerStatusView, ServiceError>) {
        if self.lock().status_seq != seq {
            return;
        }
        self.with_ui(|ui| {
            let store = ui.global::<SkillsStore>();
            match &r {
                Ok(v) => {
                    store.set_runner_word(
                        match v.state {
                            RunnerStateView::Ready => "Ready",
                            RunnerStateView::NodeMissing => "Node is missing",
                            RunnerStateView::NodeTooOld => "Node is too old",
                            RunnerStateView::RunnerMissing => "Runner not installed",
                            RunnerStateView::RunnerVersionMismatch => "Runner version differs",
                        }
                        .into(),
                    );
                    store.set_runner_ready(v.state == RunnerStateView::Ready);
                    store.set_runner_can_install(matches!(
                        v.state,
                        RunnerStateView::RunnerMissing | RunnerStateView::RunnerVersionMismatch
                    ));
                    store.set_runner_node(
                        v.node
                            .as_ref()
                            .map_or("Not found".into(), |n| n.as_str().into()),
                    );
                    store.set_runner_version(
                        v.runner
                            .as_ref()
                            .map_or("Not installed".into(), |n| n.as_str().into()),
                    );
                    store.set_telemetry_word(tele(v.telemetry, v.telemetry_confirmed).into());
                    store.set_runner_summary(s(&v.summary));
                    store.set_runner_state(PageState::Ready);
                }
                Err(e) => {
                    store.set_runner_error(cv::error_info(e));
                    store.set_runner_state(PageState::Error);
                }
            }
        });
    }

    fn on_targets(self: &Arc<Self>, seq: u64, r: Result<Vec<SkillTargetView>, ServiceError>) {
        if self.lock().status_seq != seq {
            return;
        }
        match r {
            Ok(list) => {
                let previous: Vec<(i32, bool)> = self.read_ui(|ui| {
                    ui.global::<SkillsStore>()
                        .get_targets()
                        .iter()
                        .map(|t| (t.id, t.selected))
                        .collect()
                });
                let rows: Vec<SkTarget> = list
                    .iter()
                    .map(|t| SkTarget {
                        id: i32::try_from(t.id.0).unwrap_or(0),
                        label: s(&t.label),
                        root: s(&t.root_display),
                        writable: t.writable,
                        note: t.note.as_ref().map(s).unwrap_or_default(),
                        selected: t.writable
                            && previous
                                .iter()
                                .any(|(id, on)| *on && *id == i32::try_from(t.id.0).unwrap_or(-1)),
                    })
                    .collect();
                {
                    let mut st = self.lock();
                    st.target_ids = list.iter().map(|t| t.id).collect();
                    st.writable = list.iter().map(|t| t.writable).collect();
                    st.notes = list
                        .iter()
                        .map(|t| {
                            t.note
                                .as_ref()
                                .map(|n| n.as_str().to_owned())
                                .unwrap_or_default()
                        })
                        .collect();
                }
                self.with_ui(|ui| {
                    let store = ui.global::<SkillsStore>();
                    let n = rows.iter().filter(|r| r.selected).count();
                    store.set_targets(model(rows));
                    store.set_selected_count(i32::try_from(n).unwrap_or(0));
                });
                self.load_installed();
            }
            Err(e) => self.with_ui(|ui| {
                let store = ui.global::<SkillsStore>();
                store.set_installed_error(cv::error_info(&e));
                store.set_installed_state(PageState::Error);
            }),
        }
    }

    fn load_installed(self: &Arc<Self>) {
        let seq = self.lock().status_seq;
        let svc = Arc::clone(&self.skills);
        self.spawn(
            move || svc.installed(),
            move |me, r| me.on_installed(seq, r),
        );
    }

    fn on_installed(self: &Arc<Self>, seq: u64, r: Result<InstalledSkillsView, ServiceError>) {
        if self.lock().status_seq != seq {
            return;
        }
        match r {
            Ok(view) => {
                let (ids, writable, notes) = {
                    let st = self.lock();
                    (st.target_ids.clone(), st.writable.clone(), st.notes.clone())
                };
                let mut refs = Vec::new();
                let mut rows = Vec::new();
                for r in &view.rows {
                    let at = ids.iter().position(|i| *i == r.target);
                    let can_write = at.and_then(|i| writable.get(i).copied()).unwrap_or(false);
                    let note = at.and_then(|i| notes.get(i).cloned()).unwrap_or_default();
                    let can_act = can_write && !r.linked;
                    let why = if r.linked {
                        "This folder is a link. AgentMindStudio never changes a linked folder."
                            .to_owned()
                    } else if !can_write {
                        format!("Read-only surface: AgentMindStudio does not change it. {note}")
                    } else {
                        String::new()
                    };
                    let source = r.source.as_ref().map(|t| t.as_str().to_owned());
                    refs.push((
                        SkillRef {
                            target: r.target,
                            name: r.name.as_str().to_owned(),
                        },
                        source
                            .as_ref()
                            .and_then(|t| t.split_once(' '))
                            .map(|(_, rest)| rest.to_owned()),
                    ));
                    rows.push(SkInst {
                        target: s(&r.target_label),
                        name: s(&r.name),
                        folder: s(&r.folder_display),
                        source: source.map_or("No source recorded".into(), SharedString::from),
                        version: r.version.as_ref().map_or("Unknown".into(), s),
                        edited: r.edited_locally,
                        linked: r.linked,
                        can_act,
                        why: why.into(),
                    });
                }
                let empty = rows.is_empty();
                self.lock().installed = refs;
                self.with_ui(|ui| {
                    let store = ui.global::<SkillsStore>();
                    store.set_installed(model(rows));
                    store.set_installed_state(if empty {
                        PageState::Empty
                    } else {
                        PageState::Ready
                    });
                });
            }
            Err(e) => self.with_ui(|ui| {
                let store = ui.global::<SkillsStore>();
                store.set_installed_error(cv::error_info(&e));
                store.set_installed_state(PageState::Error);
            }),
        }
    }

    fn set_view(self: &Arc<Self>, i: i32) {
        self.with_ui(|ui| ui.global::<SkillsStore>().set_view(i.clamp(0, 2)));
        if i == 1 && self.standard() {
            self.load_installed();
        }
    }

    fn toggle_target(self: &Arc<Self>, i: i32) {
        let Ok(i) = usize::try_from(i) else { return };
        self.with_ui(|ui| {
            let store = ui.global::<SkillsStore>();
            let rows = store.get_targets();
            if let Some(mut row) = rows.row_data(i) {
                // a read-only surface is never selectable (INV-7)
                if !row.writable {
                    return;
                }
                row.selected = !row.selected;
                rows.set_row_data(i, row);
            }
            let n = rows.iter().filter(|r| r.selected).count();
            store.set_selected_count(i32::try_from(n).unwrap_or(0));
        });
    }

    fn selected_targets(&self) -> Vec<SkillTargetId> {
        let ids = self.lock().target_ids.clone();
        let flags: Vec<bool> = self.read_ui(|ui| {
            ui.global::<SkillsStore>()
                .get_targets()
                .iter()
                .map(|t| t.selected && t.writable)
                .collect()
        });
        ids.into_iter()
            .zip(flags)
            .filter_map(|(id, on)| on.then_some(id))
            .collect()
    }

    // ---- the confirmation before a run -------------------------------------------------------------

    fn fail(&self, e: &ServiceError) {
        self.with_ui(|ui| {
            let store = ui.global::<SkillsStore>();
            store.set_op_error(cv::error_info(e));
            store.set_op_failed(true);
        });
    }

    fn clear_messages(&self) {
        self.with_ui(|ui| {
            let store = ui.global::<SkillsStore>();
            store.set_op_failed(false);
            store.set_note(SharedString::default());
        });
    }

    /// Shows the confirmation of a run: the exact command, the telemetry state and, when the choice has
    /// not been made, the choice itself.
    fn on_run_preview(self: &Arc<Self>, pending: Pending, r: Result<RunPreviewView, ServiceError>) {
        match r {
            Ok(v) => {
                let (kind, title) = match &pending {
                    Pending::InstallRunner => (1, "Install the skills runner"),
                    Pending::Find(_) => (2, "Search the skills directory"),
                    Pending::Preview(_) => (2, "Fetch the package into a staging folder"),
                    Pending::Update(_) => (2, "Fetch the stored source again"),
                    Pending::Init(..) => (2, "Create a template skill in a staging folder"),
                };
                self.lock().pending = Some(pending);
                self.with_ui(|ui| {
                    let store = ui.global::<SkillsStore>();
                    store.set_confirm_title(title.into());
                    store.set_confirm_command(s(&v.command));
                    store.set_confirm_telemetry_word(
                        tele(v.telemetry, !v.needs_telemetry_choice).into(),
                    );
                    store.set_confirm_needs_choice(v.needs_telemetry_choice && kind == 2);
                    store.set_confirm_telemetry(i32::from(v.telemetry == TelemetryStateView::On));
                    store.set_confirm_kind(kind);
                });
            }
            Err(e) => self.fail(&e),
        }
    }

    fn ask_runner_install(self: &Arc<Self>) {
        if !self.standard() || self.lock().running {
            return;
        }
        self.clear_messages();
        let svc = Arc::clone(&self.skills);
        self.spawn(
            move || svc.runner_install_preview(),
            |me, r| me.on_run_preview(Pending::InstallRunner, r),
        );
    }

    fn ask_search(self: &Arc<Self>, query: &str) {
        if !self.standard() || self.lock().running || query.trim().is_empty() {
            return;
        }
        self.clear_messages();
        let q = query.trim().to_owned();
        let req = self.request(&q, "", Vec::new());
        let svc = Arc::clone(&self.skills);
        self.spawn(
            move || svc.run_preview(SkillOperationKind::Find, &req),
            move |me, r| me.on_run_preview(Pending::Find(q), r),
        );
    }

    fn request(
        &self,
        source: &str,
        skill: &str,
        targets: Vec<SkillTargetId>,
    ) -> SkillSourceRequest {
        SkillSourceRequest {
            source: source.to_owned(),
            skill: (!skill.trim().is_empty()).then(|| skill.trim().to_owned()),
            targets,
            scope: SkillScopeView::User,
            mode: InstallModeView::Copy,
            allow_insecure_source: self
                .read_ui(|ui| ui.global::<SkillsStore>().get_allow_insecure()),
        }
    }

    fn ask_preview(self: &Arc<Self>, source: &str, skill: &str) {
        if !self.standard() || self.lock().running || source.trim().is_empty() {
            return;
        }
        let targets = self.selected_targets();
        if targets.is_empty() {
            return;
        }
        self.clear_messages();
        let req = self.request(source.trim(), skill, targets);
        let (svc, r2) = (Arc::clone(&self.skills), req.clone());
        self.spawn(
            move || svc.run_preview(SkillOperationKind::Preview, &r2),
            move |me, r| me.on_run_preview(Pending::Preview(req), r),
        );
    }

    fn ask_update(self: &Arc<Self>, i: i32) {
        if !self.standard() || self.lock().running {
            return;
        }
        let Some((skill, Some(source))) = usize::try_from(i)
            .ok()
            .and_then(|i| self.lock().installed.get(i).cloned())
        else {
            return;
        };
        self.clear_messages();
        let req = self.request(&source, &skill.name, vec![skill.target]);
        let svc = Arc::clone(&self.skills);
        self.spawn(
            move || svc.run_preview(SkillOperationKind::Update, &req),
            move |me, r| me.on_run_preview(Pending::Update(skill), r),
        );
    }

    fn ask_init(self: &Arc<Self>, name: &str) {
        if !self.standard() || self.lock().running || name.trim().is_empty() {
            return;
        }
        let targets = self.selected_targets();
        if targets.is_empty() {
            return;
        }
        self.clear_messages();
        let name = name.trim().to_owned();
        let req = self.request(&name, "", targets.clone());
        let svc = Arc::clone(&self.skills);
        self.spawn(
            move || svc.run_preview(SkillOperationKind::Init, &req),
            move |me, r| me.on_run_preview(Pending::Init(name, targets), r),
        );
    }

    fn set_telemetry_choice(self: &Arc<Self>, i: i32) {
        self.with_ui(|ui| {
            ui.global::<SkillsStore>()
                .set_confirm_telemetry(i.clamp(0, 1))
        });
    }

    fn decline_run(self: &Arc<Self>) {
        self.lock().pending = None;
        self.with_ui(|ui| ui.global::<SkillsStore>().set_confirm_kind(0));
    }

    // ---- a run ---------------------------------------------------------------------------------------------

    /// Marks a run as started and returns its sequence number and cancel token.
    fn begin(self: &Arc<Self>, text: &str, cancellable: bool) -> (u64, CancelToken) {
        let cancel = CancelToken::default();
        let seq = {
            let mut st = self.lock();
            st.running = true;
            st.run_seq += 1;
            st.cancel = Some(cancel.clone());
            st.run_seq
        };
        self.mailbox
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clear();
        self.with_ui(|ui| {
            let store = ui.global::<SkillsStore>();
            store.set_confirm_kind(0);
            store.set_busy_text(text.into());
            store.set_busy_progress(-1.0);
            store.set_busy_cancellable(cancellable);
            store.set_busy_lines(model(Vec::new()));
            store.set_busy(true);
        });
        let me = Arc::clone(self);
        slint::Timer::single_shot(POLL, move || me.tick());
        (seq, cancel)
    }

    fn end_run(&self) {
        {
            let mut st = self.lock();
            st.running = false;
            st.cancel = None;
        }
        self.with_ui(|ui| ui.global::<SkillsStore>().set_busy(false));
    }

    fn tick(self: Arc<Self>) {
        self.draw_events();
        if self.lock().running {
            let me = Arc::clone(&self);
            slint::Timer::single_shot(POLL, move || me.tick());
        }
    }

    fn draw_events(&self) {
        let events: Vec<SkillProgressEvent> =
            std::mem::take(&mut *self.mailbox.lock().unwrap_or_else(|p| p.into_inner()));
        if events.is_empty() {
            return;
        }
        self.with_ui(|ui| {
            let store = ui.global::<SkillsStore>();
            let mut lines: Vec<SharedString> = store.get_busy_lines().iter().collect();
            for e in &events {
                match e {
                    SkillProgressEvent::Stage(st) => {
                        let (text, p) = stage_text(*st);
                        store.set_busy_text(text.into());
                        store.set_busy_progress(p);
                    }
                    SkillProgressEvent::Line(l) => lines.push(s(l)),
                }
            }
            let keep = lines.len().saturating_sub(6);
            store.set_busy_lines(model(lines.split_off(keep)));
        });
    }

    fn cancel_run(self: &Arc<Self>) {
        if let Some(t) = self.lock().cancel.as_ref() {
            t.cancel();
        }
    }

    fn confirm_run(self: &Arc<Self>) {
        if !self.standard() {
            return;
        }
        let pending = self.lock().pending.take();
        let Some(pending) = pending else {
            self.with_ui(|ui| ui.global::<SkillsStore>().set_confirm_kind(0));
            return;
        };
        if self.lock().running {
            return;
        }
        let needs_choice = self.read_ui(|ui| ui.global::<SkillsStore>().get_confirm_needs_choice());
        let choice = if self.read_ui(|ui| ui.global::<SkillsStore>().get_confirm_telemetry()) == 1 {
            TelemetryStateView::On
        } else {
            TelemetryStateView::Off
        };
        let mailbox = Arc::clone(&self.mailbox);
        let svc = Arc::clone(&self.skills);
        match pending {
            Pending::InstallRunner => {
                let (seq, _) = self.begin("Installing the pinned skills runner", false);
                self.spawn(
                    move || {
                        svc.install_runner(&mut |e| {
                            mailbox.lock().unwrap_or_else(|p| p.into_inner()).push(e);
                        })
                    },
                    move |me, r| me.on_runner_installed(seq, r),
                );
            }
            Pending::Find(q) => {
                let (seq, cancel) = self.begin("Searching the skills directory", true);
                self.spawn(
                    move || {
                        if needs_choice {
                            svc.confirm_telemetry(choice)?;
                        }
                        svc.find(&q, &cancel, &mut |e| {
                            mailbox.lock().unwrap_or_else(|p| p.into_inner()).push(e);
                        })
                    },
                    move |me, r| me.on_found(seq, r),
                );
            }
            Pending::Preview(req) => {
                let (seq, cancel) = self.begin("Fetching the package", true);
                self.spawn(
                    move || {
                        if needs_choice {
                            svc.confirm_telemetry(choice)?;
                        }
                        svc.preview(&req, &cancel, &mut |e| {
                            mailbox.lock().unwrap_or_else(|p| p.into_inner()).push(e);
                        })
                    },
                    move |me, r| me.on_previewed(seq, Verb::Install, r),
                );
            }
            Pending::Update(skill) => {
                let (seq, cancel) = self.begin("Fetching the stored source again", true);
                self.spawn(
                    move || {
                        if needs_choice {
                            svc.confirm_telemetry(choice)?;
                        }
                        svc.plan_update(&skill, &cancel, &mut |e| {
                            mailbox.lock().unwrap_or_else(|p| p.into_inner()).push(e);
                        })
                    },
                    move |me, r| me.on_updated(seq, r),
                );
            }
            Pending::Init(name, targets) => {
                let (seq, cancel) = self.begin("Creating the template skill", true);
                self.spawn(
                    move || {
                        if needs_choice {
                            svc.confirm_telemetry(choice)?;
                        }
                        svc.init(&name, &targets, &cancel, &mut |e| {
                            mailbox.lock().unwrap_or_else(|p| p.into_inner()).push(e);
                        })
                    },
                    move |me, r| me.on_inited(seq, r),
                );
            }
        }
    }

    /// True when the reply belongs to the run that is still current. A stale reply changes nothing.
    fn current(&self, seq: u64) -> bool {
        self.lock().run_seq == seq
    }

    /// Ends a run that was cancelled by the user and says so; true when it was.
    fn cancelled_note(&self) -> bool {
        let was = self
            .lock()
            .cancel
            .as_ref()
            .is_some_and(CancelToken::is_cancelled);
        if was {
            self.with_ui(|ui| {
                ui.global::<SkillsStore>().set_note(
                    "The run was cancelled. Nothing was written and no staging folder is left."
                        .into(),
                );
            });
        }
        was
    }

    fn on_runner_installed(self: &Arc<Self>, seq: u64, r: Result<RunnerStatusView, ServiceError>) {
        if !self.current(seq) {
            return;
        }
        self.draw_events();
        self.end_run();
        match r {
            Ok(v) => {
                let ready = v.state == RunnerStateView::Ready;
                let seq = self.lock().status_seq;
                self.on_status(seq, Ok(v));
                if ready {
                    self.with_ui(|ui| {
                        ui.global::<SkillsStore>()
                            .set_note("The skills runner is installed.".into());
                    });
                }
            }
            Err(e) => self.fail(&e),
        }
    }

    fn on_found(self: &Arc<Self>, seq: u64, r: Result<SkillFindView, ServiceError>) {
        if !self.current(seq) {
            return;
        }
        self.draw_events();
        let cancelled = self.cancelled_note();
        self.end_run();
        self.refresh_status_only();
        match r {
            Ok(view) => {
                let rows: Vec<SkHit> = view
                    .hits
                    .iter()
                    .map(|h| SkHit {
                        source: s(&h.source),
                        skill: s(&h.skill),
                        installs: s(&h.installs_text),
                        url: h.url.as_ref().map(s).unwrap_or_default(),
                    })
                    .collect();
                let note = if rows.is_empty() {
                    "No skill matched this search. Try another word."
                } else {
                    ""
                };
                self.with_ui(|ui| {
                    let store = ui.global::<SkillsStore>();
                    store.set_hits(model(rows));
                    store.set_find_note(note.into());
                    store.set_find_state(PageState::Ready);
                });
            }
            Err(_) if cancelled => {}
            Err(e) => self.with_ui(|ui| {
                let store = ui.global::<SkillsStore>();
                store.set_find_error(cv::error_info(&e));
                store.set_find_state(PageState::Error);
            }),
        }
    }

    /// The telemetry choice may have changed what the runner panel says.
    fn refresh_status_only(self: &Arc<Self>) {
        let seq = {
            let mut st = self.lock();
            st.status_seq += 1;
            st.status_seq
        };
        let svc = Arc::clone(&self.skills);
        self.spawn(
            move || svc.runner_status(),
            move |me, r| me.on_status(seq, r),
        );
    }

    // ---- the preview of a staged package ---------------------------------------------------------------

    fn on_previewed(
        self: &Arc<Self>,
        seq: u64,
        verb: Verb,
        r: Result<SkillPreviewView, ServiceError>,
    ) {
        if !self.current(seq) {
            return;
        }
        self.draw_events();
        let cancelled = self.cancelled_note();
        self.end_run();
        self.refresh_status_only();
        match r {
            Ok(view) if cancelled => self.drop_staged(view.id, None),
            Ok(view) => self.show_preview(&view, verb, None, ""),
            Err(_) if cancelled => {}
            Err(e) => self.fail(&e),
        }
    }

    /// A run that finished after the user cancelled it: its staged package (and plan) is dropped.
    fn drop_staged(self: &Arc<Self>, id: SkillPreviewId, plan: Option<ams_view::PlanId>) {
        let svc = Arc::clone(&self.skills);
        self.spawn(
            move || {
                if let Some(p) = plan {
                    let _ = svc.cancel_skill_plan(p);
                }
                let _ = svc.discard_preview(id);
            },
            |_, ()| {},
        );
    }

    fn on_updated(
        self: &Arc<Self>,
        seq: u64,
        r: Result<(SkillPreviewView, SkillPlanView), ServiceError>,
    ) {
        if !self.current(seq) {
            return;
        }
        self.draw_events();
        let cancelled = self.cancelled_note();
        self.end_run();
        self.refresh_status_only();
        match r {
            Ok((view, plan)) if cancelled => self.drop_staged(view.id, Some(plan.plan)),
            Ok((view, plan)) => {
                let note = format!(
                    "{} file change(s) against the installed folder.{}",
                    plan.changes.len(),
                    if plan.edited_locally {
                        " The installed folder was edited after AgentMindStudio installed it; the update replaces those edits."
                    } else {
                        ""
                    }
                );
                self.show_preview(&view, Verb::Update, Some(plan), &note);
            }
            Err(_) if cancelled => {}
            Err(e) => self.fail(&e),
        }
    }

    fn on_inited(self: &Arc<Self>, seq: u64, r: Result<SkillInitView, ServiceError>) {
        if !self.current(seq) {
            return;
        }
        self.draw_events();
        let cancelled = self.cancelled_note();
        self.end_run();
        self.refresh_status_only();
        match r {
            Ok(v) if cancelled => self.drop_staged(v.preview.id, None),
            Ok(v) => self.show_preview(&v.preview, Verb::NewSkill, None, ""),
            Err(_) if cancelled => {}
            Err(e) => self.fail(&e),
        }
    }

    fn show_preview(
        self: &Arc<Self>,
        v: &SkillPreviewView,
        verb: Verb,
        plan: Option<SkillPlanView>,
        note: &str,
    ) {
        // a package that was previewed before is discarded: only one staged package is held
        let old = self.lock().held.replace(Held {
            id: v.id,
            verb,
            plan,
        });
        if let Some(old) = old {
            let svc = Arc::clone(&self.skills);
            self.spawn(move || svc.discard_preview(old.id).is_ok(), |_, _| {});
        }
        let packages: Vec<SkPkg> = v
            .skills
            .iter()
            .map(|p| {
                let files: Vec<SkFile> = p
                    .files
                    .iter()
                    .take(SHOWN_FILES)
                    .map(|f| SkFile {
                        path: s(&f.path),
                        size: cw::human_bytes(f.bytes).into(),
                        flag: if f.executable {
                            "Script or executable file: shown for review, never run by AgentMindStudio."
                                .into()
                        } else {
                            SharedString::default()
                        },
                    })
                    .collect();
                let hidden = p.files.len().saturating_sub(SHOWN_FILES);
                SkPkg {
                    name: s(&p.name),
                    desc: s(&p.description),
                    size: format!("{} file(s), {}", p.files.len(), cw::human_bytes(p.total_bytes)).into(),
                    files: model(files),
                    hooks: model(
                        p.hooks
                            .iter()
                            .map(|h| SkHook {
                                file: s(&h.file),
                                content: s(&h.content),
                            })
                            .collect(),
                    ),
                    more: if hidden > 0 {
                        format!("and {hidden} more file(s) that the review lists").into()
                    } else {
                        SharedString::default()
                    },
                }
            })
            .collect();
        let findings: Vec<SkFinding> = v
            .findings
            .iter()
            .map(|f| SkFinding {
                text: s(&f.text),
                blocking: f.blocking,
            })
            .collect();
        let totals = format!(
            "{} skill(s), {} file(s), {} in total",
            v.skills.len(),
            v.file_count,
            cw::human_bytes(v.total_bytes)
        );
        let origin = match verb {
            Verb::Install => "install",
            Verb::Update => "update",
            Verb::NewSkill => "new skill",
            Verb::Remove => "removal",
            Verb::Restore => "restore",
        };
        self.with_ui(|ui| {
            let store = ui.global::<SkillsStore>();
            store.set_preview_origin(origin.into());
            store.set_preview_command(s(&v.command));
            store.set_preview_telemetry(
                match v.telemetry {
                    TelemetryStateView::Off => "Off",
                    TelemetryStateView::On => "On",
                }
                .into(),
            );
            store.set_preview_packages(model(packages));
            store.set_preview_findings(model(findings));
            store.set_preview_caps(s(&v.caps));
            store.set_preview_totals(totals.into());
            store.set_preview_blocked(v.blocked);
            store.set_preview_needs_package(v.needs_package_confirmation);
            store.set_preview_needs_hook(v.needs_hook_confirmation);
            store.set_preview_plan(note.into());
            store.set_preview_shown(true);
        });
    }

    fn clear_preview(&self) {
        self.lock().held = None;
        self.with_ui(|ui| {
            let store = ui.global::<SkillsStore>();
            store.set_preview_shown(false);
            store.set_preview_packages(model(Vec::new()));
            store.set_preview_findings(model(Vec::new()));
        });
    }

    fn discard_preview(self: &Arc<Self>) {
        let held = self.lock().held.take();
        if let Some(w) = &self.writes {
            w.drop_external();
        }
        self.clear_preview();
        if let Some(h) = held {
            let svc = Arc::clone(&self.skills);
            self.spawn(move || svc.discard_preview(h.id).is_ok(), |_, _| {});
        }
    }

    // ---- the review ----------------------------------------------------------------------------------------

    fn review_plan(self: &Arc<Self>) {
        if !self.standard() || self.lock().running {
            return;
        }
        // a package with a blocking finding has no plan (the page keeps the button inert; this is the second check)
        if self.read_ui(|ui| ui.global::<SkillsStore>().get_preview_blocked()) {
            return;
        }
        let taken = {
            let mut st = self.lock();
            st.held.as_mut().map(|h| (h.id, h.verb, h.plan.take()))
        };
        let Some((id, verb, plan)) = taken else {
            return;
        };
        self.clear_messages();
        if let Some(plan) = plan {
            self.show_plans(vec![plan], verb);
            return;
        }
        let svc = Arc::clone(&self.skills);
        self.spawn(
            move || svc.plan_install(id),
            move |me, r| match r {
                Ok(plans) => me.show_plans(plans, verb),
                Err(e) => me.fail(&e),
            },
        );
    }

    fn ask_remove(self: &Arc<Self>, i: i32) {
        if !self.standard() || self.lock().running {
            return;
        }
        let Some((skill, _)) = usize::try_from(i)
            .ok()
            .and_then(|i| self.lock().installed.get(i).cloned())
        else {
            return;
        };
        self.clear_messages();
        let svc = Arc::clone(&self.skills);
        self.spawn(
            move || svc.plan_remove(&skill),
            |me, r| match r {
                Ok(plan) => me.show_plans(vec![plan], Verb::Remove),
                Err(e) => me.fail(&e),
            },
        );
    }

    /// Restores the skill folder of an earlier operation of the Activity list: the service makes the
    /// reviewed plan and the apply sheet shows it like any skill plan (AMS-D108).
    fn ask_restore(self: &Arc<Self>, operation: OpId) {
        if !self.standard() || self.lock().running {
            return;
        }
        self.clear_messages();
        let svc = Arc::clone(&self.skills);
        self.spawn(
            move || svc.plan_restore(operation),
            |me, r| match r {
                Ok(plan) => me.show_plans(vec![plan], Verb::Restore),
                Err(e) => {
                    // the error is shown on the Skills page, so the page opens
                    me.fail(&e);
                    me.with_ui(|ui| ui.global::<Nav>().set_route(Route::Skills));
                }
            },
        );
    }

    fn show_plans(self: &Arc<Self>, plans: Vec<SkillPlanView>, verb: Verb) {
        let Some(writes) = self.writes.clone() else {
            self.fail(&page_error(
                "AMS-SVC-010",
                "The apply review is not available in this build.",
                "Nothing was written.",
                "Use a build that has the write flow.",
            ));
            return;
        };
        if plans.is_empty() {
            return;
        }
        let (review, extras) = build_review(&plans, verb);
        let ext = Arc::new(SkillReview::new(
            Arc::clone(self),
            Arc::clone(&self.skills),
            plans,
            verb,
            &extras,
        ));
        writes.show_external(review, extras, ext);
    }

    /// The apply of a skill review ended on the UI thread: the page shows what happened and reads again.
    fn after_apply(self: &Arc<Self>, applied: bool, verb: Verb, folders: usize) {
        self.clear_preview();
        if applied {
            // the clients and the inventory are read again, so the inventory agrees with Installed
            self.controller.rescan_after_change();
            let text = format!(
                "{} {folders} skill folder(s). Restart or reload the client so it sees the change.",
                verb.done()
            );
            self.with_ui(|ui| ui.global::<SkillsStore>().set_note(text.into()));
        }
        self.refresh();
    }
}

// ---- building the review -----------------------------------------------------------------------------

fn bytes_part(n: u64) -> [SafePart<'static>; 2] {
    [SafePart::Number(n), SafePart::Words(" bytes")]
}

fn build_review(plans: &[SkillPlanView], verb: Verb) -> (PlanReview, Vec<Extra>) {
    let first = &plans[0];
    let total: u64 = plans.iter().flat_map(|p| &p.changes).map(|c| c.bytes).sum();
    let mut changes = Vec::new();
    let mut targets = Vec::new();
    let mut count = 0usize;
    for p in plans {
        let mut diff = Vec::new();
        for c in &p.changes {
            count += 1;
            let b = bytes_part(c.bytes);
            let (before, after) = match c.kind {
                SkillChangeKind::Added => (
                    SafeText::from_catalogue("not present"),
                    SafeText::compose(&b),
                ),
                SkillChangeKind::Changed => {
                    (SafeText::from_catalogue("present"), SafeText::compose(&b))
                }
                SkillChangeKind::Removed => {
                    (SafeText::compose(&b), SafeText::from_catalogue("removed"))
                }
            };
            if changes.len() < SHOWN_CHANGES {
                changes.push(ChangeRow {
                    entry: p.skill.clone(),
                    field: c.path.clone(),
                    before,
                    after,
                });
            }
            if diff.len() < SHOWN_CHANGES * 2 {
                let (kind, mark) = match c.kind {
                    SkillChangeKind::Added => (DiffKind::Added, "+ "),
                    SkillChangeKind::Changed => (DiffKind::Context, "~ "),
                    SkillChangeKind::Removed => (DiffKind::Removed, "- "),
                };
                let mut parts = vec![
                    SafePart::Words(mark),
                    SafePart::Text(&c.path),
                    SafePart::Words(" ("),
                ];
                parts.extend(bytes_part(c.bytes));
                parts.push(SafePart::Words(")"));
                diff.push(DiffRow {
                    kind,
                    old_line: None,
                    new_line: None,
                    text: SafeText::compose(&parts),
                    comment_kept: false,
                });
            }
        }
        targets.push(TargetReview {
            surfaces: vec![p.target_label.clone()],
            layer: SafeText::from_catalogue("Skill folder"),
            display_path: p.folder_display.clone(),
            resolved_path: p.folder_display.clone(),
            digest_before: SafeText::from_catalogue("n/a"),
            digest_after: SafeText::from_catalogue("n/a"),
            diff,
            diff_truncated: p.changes.len() > SHOWN_CHANGES * 2,
            reload: SafeText::from_catalogue("Restart the client if it does not show the change."),
        });
    }
    if count > changes.len() {
        let more = u64::try_from(count - changes.len()).unwrap_or(u64::MAX);
        changes.push(ChangeRow {
            entry: SafeText::from_catalogue("More files"),
            field: SafeText::compose(&[SafePart::Number(more), SafePart::Words(" more")]),
            before: SafeText::from_catalogue("listed in the folder"),
            after: SafeText::from_catalogue("changed"),
        });
    }
    let operation = SafeText::compose(&[
        SafePart::Words(verb.word()),
        SafePart::Words(" skill "),
        SafePart::Text(&first.skill),
    ]);
    let review = PlanReview {
        plan: first.plan,
        kind: ReviewKind::Operation,
        operation,
        targets,
        changes,
        drift: Vec::new(),
        preserved: Vec::new(),
        warnings: Vec::new(),
        compat: CompatView::Exact,
        snapshot: SnapshotNote {
            location: SafeText::from_catalogue("$AMS_DATA/snapshots"),
            wording: SafeText::from_catalogue(
                "A snapshot of each folder is taken immediately before the change.",
            ),
            bytes: total,
            cap_bytes: SNAPSHOT_CAP,
            prune: None,
        },
        rollback: first.rollback_note.clone(),
        reload: SafeText::from_catalogue("Restart or reload the client so it sees the change."),
        steps: [
            "Recheck that the skill folder is unchanged since this plan was made.",
            "Create and verify the snapshot of the folder.",
            "Write the new folder next to the old one and swap them.",
            "Read the folder back and check every file.",
            "Record the operation in the audit history.",
        ]
        .into_iter()
        .map(SafeText::from_catalogue)
        .collect(),
        confirm_token: first.token,
    };
    let mut extras: Vec<Extra> = Vec::new();
    for p in plans {
        for w in &p.warnings {
            if !extras.iter().any(|e| e.text == w.as_str()) {
                extras.push(Extra {
                    word: "Note".to_owned(),
                    text: w.as_str().to_owned(),
                    needs_ack: false,
                    acked: false,
                });
            }
        }
    }
    if plans.iter().any(|p| !p.required_acks.is_empty()) {
        extras.push(Extra {
            word: "Warnings".to_owned(),
            text: "Review the warnings above. Each one needs your acknowledgement before the plan is applied."
                .to_owned(),
            needs_ack: true,
            acked: false,
        });
    }
    if plans.iter().any(|p| p.needs_package_confirmation) {
        extras.push(Extra {
            word: "Large package".to_owned(),
            text: "This package passes the review size (many files or many bytes). Confirm that you expect it."
                .to_owned(),
            needs_ack: true,
            acked: false,
        });
    }
    if plans.iter().any(|p| p.needs_hook_confirmation) {
        extras.push(Extra {
            word: "Script hook".to_owned(),
            text: "The package declares a hook. AgentMindStudio shows it and never runs it, but the client may run it later. Confirm it on its own."
                .to_owned(),
            needs_ack: true,
            acked: false,
        });
    }
    (review, extras)
}

/// The review of a skill plan: the apply sheet shows it, this runs the confirm and apply of each folder.
struct SkillReview {
    ctl: ArcWeak<SkillsController>,
    skills: Arc<dyn SkillsService>,
    plans: Vec<SkillPlanView>,
    verb: Verb,
    ack_extra: Option<usize>,
    package_extra: Option<usize>,
    hook_extra: Option<usize>,
    open: Mutex<Vec<bool>>,
}

impl SkillReview {
    fn new(
        ctl: Arc<SkillsController>,
        skills: Arc<dyn SkillsService>,
        plans: Vec<SkillPlanView>,
        verb: Verb,
        extras: &[Extra],
    ) -> Self {
        let find = |w: &str| extras.iter().position(|e| e.word == w);
        let n = plans.len();
        SkillReview {
            ctl: Arc::downgrade(&ctl),
            skills,
            plans,
            verb,
            ack_extra: find("Warnings"),
            package_extra: find("Large package"),
            hook_extra: find("Script hook"),
            open: Mutex::new(vec![true; n]),
        }
    }
}

impl ExternalReview for SkillReview {
    fn confirm_and_apply(
        &self,
        extras: &[bool],
        cancel: &CancelToken,
        progress: &mut dyn FnMut(ApplyEvent),
    ) -> Result<ApplyOutcome, ServiceError> {
        let on = |i: Option<usize>| i.is_some_and(|i| extras.get(i).copied().unwrap_or(false));
        let (warnings_ok, package_ok, hook_ok) = (
            on(self.ack_extra),
            on(self.package_extra),
            on(self.hook_extra),
        );
        // Apply is inert until each confirmation is given; refuse what the sheet could not have offered (INV-3)
        let wanted = |has: Option<usize>, ok: bool| has.is_none() || ok;
        if !(wanted(self.ack_extra, warnings_ok)
            && wanted(self.package_extra, package_ok)
            && wanted(self.hook_extra, hook_ok))
        {
            return Err(ams_service_api::not_available());
        }
        let first = self.plans[0].plan;
        for st in [
            StageView::Recheck,
            StageView::Snapshot,
            StageView::AtomicWrite,
        ] {
            progress(ApplyEvent::Stage {
                plan: first,
                stage: st,
            });
        }
        let mut paths = Vec::new();
        let mut reload: Option<SafeText> = None;
        let total = u32::try_from(self.plans.len()).unwrap_or(u32::MAX);
        for (i, plan) in self.plans.iter().enumerate() {
            let acks: Vec<WarningKind> = plan.required_acks.clone();
            let done = self
                .skills
                .confirm_skill_plan(
                    plan.plan,
                    plan.token,
                    &acks,
                    plan.needs_package_confirmation && package_ok,
                    plan.needs_hook_confirmation && hook_ok,
                )
                .and_then(|()| self.skills.apply_skill_plan(plan.plan, cancel));
            match done {
                Ok(applied) => {
                    self.open.lock().unwrap_or_else(|p| p.into_inner())[i] = false;
                    if reload.is_none() {
                        reload.clone_from(&applied.reload_note);
                    }
                    let p = SafeText::compose(&[
                        SafePart::Text(&plan.folder_display),
                        SafePart::Words(" ("),
                        SafePart::Number(applied.files),
                        SafePart::Words(" files)"),
                    ]);
                    progress(ApplyEvent::Path {
                        plan: plan.plan,
                        index: u32::try_from(i).unwrap_or(u32::MAX),
                        total,
                        path: p.clone(),
                        progress: PathProgressView::Verified,
                    });
                    paths.push(PathOutcome {
                        path: p,
                        progress: PathProgressView::Verified,
                    });
                }
                Err(mut e) => {
                    self.open.lock().unwrap_or_else(|p| p.into_inner())[i] = false;
                    if i > 0 && e.cause.is_none() {
                        e.cause = Some(SafeText::from_catalogue(
                            "The folders listed before this one were already written and verified; this one was rolled back.",
                        ));
                    }
                    return Err(e);
                }
            }
        }
        progress(ApplyEvent::Stage {
            plan: first,
            stage: StageView::Reparse,
        });
        progress(ApplyEvent::Stage {
            plan: first,
            stage: StageView::Audit,
        });
        Ok(ApplyOutcome {
            operation: OpId(0),
            result: ApplyResultView::Applied,
            paths,
            verification: SafeText::from_catalogue(
                "Each skill folder was written next to the old one, swapped in and read back, and every file was checked.",
            ),
            reload: reload.unwrap_or_else(|| {
                SafeText::from_catalogue("Restart the client if it does not show the change.")
            }),
        })
    }

    fn cancel(&self) {
        let open: Vec<bool> = self.open.lock().unwrap_or_else(|p| p.into_inner()).clone();
        for (plan, open) in self.plans.iter().zip(open) {
            if open {
                // a refusal here changes nothing: the plan was dropped already or never existed
                let _ = self.skills.cancel_skill_plan(plan.plan);
            }
        }
        self.open
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .fill(false);
    }

    fn finished(&self, applied: bool) {
        if let Some(ctl) = self.ctl.upgrade() {
            ctl.after_apply(applied, self.verb, self.plans.len());
        }
    }
}
