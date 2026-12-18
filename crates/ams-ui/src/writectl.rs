//! The write-flow controller. It turns the `Actions` of Compare, Plan, the apply sheet, Restore,
//! Activity and Raw Config into `WriteService` calls that run through the shared runner (a worker
//! thread in the product, inline in tests) and writes each reply into `Store` on the UI thread. It
//! holds only redacted view data, never reads a file, and never calls `apply` without the
//! acknowledgements: the sheet keeps Apply inert, and this controller refuses an apply that the sheet
//! could not have offered (INV-2, INV-3, INV-4).
//!
//! Progress of a running apply is collected from the worker in a mailbox and drawn by a repeating
//! one-shot timer on the UI thread, at 20 Hz at most (AMS-D36), so a burst of events is one redraw.

use crate::controller::{Controller, Reply};
use crate::convert as cv;
use crate::convert_p3 as c3;
use crate::convert_write as cw;
use crate::generated::{Actions, AppWindow, ApplyPhase, Nav, PageState, Route, SheetKind, Store};
use ams_service_api::{CancelToken, ServiceError, WriteService};
use ams_view::{
    ApplyEvent, ApplyOutcome, ApplyResultView, ArtifactKind, BindingEdit, ClientId, CompareView,
    ConflictChoice, CoverageActionsView, DiffKind, HistoryView, ItemKey, OpId, PathProgressView,
    PlanReview, ReloadGuidanceView, ReviewKind, RowOp, SafeText, StageView, WarningKind,
    WritePlanRequest,
};
use slint::{ComponentHandle, Model, SharedString, Weak};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

/// How often a running apply is drawn: 20 Hz at most.
const POLL: Duration = Duration::from_millis(50);

/// Which page asked for the review that is open, so its page states follow the result.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum Origin {
    #[default]
    Plan,
    Restore,
    Raw,
    /// A skill plan from the Skills page (the review is owned by `skillsctl`).
    Skills,
}

/// A review that the Skills page owns: the apply sheet shows it and this trait confirms and applies the
/// plans behind it. Only the Skills page implements it.
pub(crate) trait ExternalReview: Send + Sync {
    /// `acked[i]` is whether the user acknowledged `review.warnings[i]`; `extras[i]` the same for the extra
    /// confirmations of the review.
    fn confirm_and_apply(
        &self,
        extras: &[bool],
        cancel: &CancelToken,
        progress: &mut dyn FnMut(ApplyEvent),
    ) -> Result<ApplyOutcome, ServiceError>;
    /// The review was dropped without being applied.
    fn cancel(&self);
    /// The apply ended; `applied` is false when it failed. Runs on the UI thread.
    fn finished(&self, applied: bool);
}

/// An extra confirmation of a review that is not an engine warning (a hook, a large package, the
/// warnings of a skill plan).
#[derive(Clone, Debug)]
pub(crate) struct Extra {
    pub word: String,
    pub text: String,
    pub needs_ack: bool,
    pub acked: bool,
}

#[derive(Default)]
struct WState {
    external: Option<Arc<dyn ExternalReview>>,
    extras: Vec<Extra>,
    review: Option<PlanReview>,
    origin: Origin,
    acked: Vec<bool>,
    plan_item: Option<ItemKey>,
    raw_item: Option<ItemKey>,
    plan_seq: u64,
    pending: Option<WritePlanRequest>,
    history_ids: Vec<OpId>,
    history_names: Vec<String>,
    /// Per Activity row: the operation changed a skill folder, so its restore is a reviewed skill plan.
    history_skill: Vec<bool>,
    /// Starts the reviewed skill restore of the Skills page (set when the Skills page is installed).
    skill_restore: Option<SkillRestore>,
    history_seq: u64,
    act_targets: Vec<c3::ActTarget>,
    act_seq: u64,
    compare_seq: u64,
    reload_seq: u64,
    recover_op: Option<OpId>,
    cancel: Option<CancelToken>,
    applying: bool,
    steps: Vec<i32>,
    paths: Vec<(SafeText, PathProgressView)>,
}

/// Opens the review of a skill folder restore for an Activity row (AMS-D108).
pub(crate) type SkillRestore = Arc<dyn Fn(OpId) + Send + Sync>;

pub(crate) struct WriteController {
    ui: Weak<AppWindow>,
    controller: Arc<Controller>,
    write: Arc<dyn WriteService>,
    state: Mutex<WState>,
    mailbox: Arc<Mutex<Vec<ApplyEvent>>>,
}

fn default_steps() -> Vec<SafeText> {
    [
        "Recheck that every file is unchanged since this plan was made.",
        "Create and verify the snapshot.",
        "Write each file through a temporary file and an atomic replace.",
        "Read each file back through the adapter and check the change.",
        "Record the operation in the audit history.",
    ]
    .into_iter()
    .map(SafeText::from_catalogue)
    .collect()
}

impl WriteController {
    /// Wires every write `Actions` callback of `ui` to a new controller.
    pub(crate) fn install(
        ui: &AppWindow,
        controller: Arc<Controller>,
        write: Arc<dyn WriteService>,
    ) -> Arc<WriteController> {
        let c = Arc::new(WriteController {
            ui: ui.as_weak(),
            controller,
            write,
            state: Mutex::new(WState::default()),
            mailbox: Arc::new(Mutex::new(Vec::new())),
        });
        let a = ui.global::<Actions>();
        let k = || Arc::clone(&c);
        a.on_plan_from_detail({
            let c = k();
            move || c.plan_from_detail()
        });
        a.on_build_plan({
            let c = k();
            move |op, client, conflict| c.build_plan(op, client, conflict)
        });
        a.on_accept_plan_request({
            let c = k();
            move || c.accept_plan_request()
        });
        a.on_decline_plan_request({
            let c = k();
            move || c.decline_plan_request()
        });
        a.on_reload_plan({
            let c = k();
            move || c.reload_plan()
        });
        a.on_pick_diff_target({
            let c = k();
            move |i| c.pick_diff_target(i)
        });
        a.on_open_review({
            let c = k();
            move || c.open_review()
        });
        a.on_toggle_ack({
            let c = k();
            move |i| c.toggle_ack(i)
        });
        a.on_toggle_extra_ack({
            let c = k();
            move |i| c.toggle_extra_ack(i)
        });
        a.on_apply({
            let c = k();
            move || c.apply()
        });
        a.on_cancel_apply({
            let c = k();
            move || c.cancel_apply()
        });
        a.on_close_review({
            let c = k();
            move || c.close_review()
        });
        a.on_rescan_after_conflict({
            let c = k();
            move || c.rescan_after_conflict()
        });
        a.on_reload_activity({
            let c = k();
            move || c.load_history()
        });
        a.on_restore_preview({
            let c = k();
            move |i| c.restore_preview(i)
        });
        a.on_ask_recover({
            let c = k();
            move |i| c.ask_recover(i)
        });
        a.on_accept_recover({
            let c = k();
            move || c.accept_recover()
        });
        a.on_decline_recover({
            let c = k();
            move || c.decline_recover()
        });
        a.on_open_raw_config({
            let c = k();
            move || c.open_raw_config()
        });
        a.on_build_raw_plan({
            let c = k();
            move |text| c.build_raw_plan(text.as_str())
        });
        a.on_reload_rawedit({
            let c = k();
            move || c.reload_rawedit()
        });
        a.on_reload_restore({
            let c = k();
            move || c.reload_restore()
        });
        a.on_coverage_act({
            let c = k();
            move |i, op| c.coverage_act(i, op)
        });
        a.on_write_navigated({
            let c = k();
            move |route| c.navigated(route)
        });
        c
    }

    fn lock(&self) -> MutexGuard<'_, WState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn with_ui(&self, f: impl FnOnce(&AppWindow)) {
        if let Some(ui) = self.ui.upgrade() {
            f(&ui);
        }
    }

    fn read_ui<T: Default>(&self, f: impl FnOnce(&AppWindow) -> T) -> T {
        self.ui.upgrade().map(|ui| f(&ui)).unwrap_or_default()
    }

    /// Writes are offered only in Standard mode (FR-SAFE-5). The sheet and the pages already show the
    /// actions off in read-only mode; this is the second check.
    fn writable(&self) -> bool {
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
        match route {
            Route::Activity => self.load_history(),
            Route::Coverage => self.load_coverage_actions(),
            _ => {}
        }
    }

    // ---- Coverage actions ------------------------------------------------------------------------

    /// Asks the service what the MCP matrix may offer. A service without the answer (the default
    /// `AMS-SVC-010`) leaves the panel hidden: the matrix itself needs nothing from it.
    fn load_coverage_actions(self: &Arc<Self>) {
        let seq = {
            let mut st = self.lock();
            st.act_seq += 1;
            st.act_seq
        };
        let svc = Arc::clone(&self.write);
        self.spawn(
            move || svc.coverage_actions(ArtifactKind::Mcp),
            move |me, r| me.on_coverage_actions(seq, r),
        );
    }

    fn on_coverage_actions(
        self: &Arc<Self>,
        seq: u64,
        r: Result<CoverageActionsView, ServiceError>,
    ) {
        if self.lock().act_seq != seq {
            return;
        }
        let (rows, targets) = match &r {
            Ok(view) => c3::act_rows(view),
            Err(_) => (Vec::new(), Vec::new()),
        };
        self.lock().act_targets = targets;
        let shown = r.is_ok();
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            store.set_cov_actions(cw::model(rows));
            store.set_cov_actions_shown(shown);
        });
    }

    /// A button of the Coverage actions: builds the plan for that cell and opens Plan. The row says
    /// what it offered, and the operation is checked against it again here (INV-7).
    fn coverage_act(self: &Arc<Self>, index: i32, op: i32) {
        let target = usize::try_from(index)
            .ok()
            .and_then(|i| self.lock().act_targets.get(i).cloned());
        let Some(target) = target else { return };
        let offered = self.read_ui(|ui| {
            usize::try_from(index)
                .ok()
                .and_then(|i| ui.global::<Store>().get_cov_actions().row_data(i))
        });
        let Some(offered) = offered else { return };
        let (row_op, allowed) = match op {
            0 => (RowOp::Add, offered.can_add),
            1 => (RowOp::Enable, offered.can_enable),
            2 => (RowOp::Disable, offered.can_disable),
            _ => (RowOp::Remove, offered.can_remove),
        };
        if !allowed || !self.writable() {
            return;
        }
        let acts_on = match row_op {
            RowOp::Add => Some(target.item),
            _ => target.binding,
        };
        let Some(acts_on) = acts_on else { return };
        let request = match row_op {
            RowOp::Add => WritePlanRequest::AddBinding {
                from: target.item,
                to: target.client,
                on_conflict: ConflictChoice::MergeSupportedFields,
            },
            RowOp::Enable => WritePlanRequest::UpdateBinding {
                item: acts_on,
                edit: BindingEdit {
                    enabled: Some(true),
                    endpoint: None,
                },
            },
            RowOp::Disable => WritePlanRequest::DisableBinding { item: acts_on },
            RowOp::Remove => WritePlanRequest::RemoveBinding { item: acts_on },
        };
        self.drop_review();
        self.lock().plan_item = Some(acts_on);
        let plan_op = match row_op {
            RowOp::Add => 0,
            RowOp::Enable => 1,
            RowOp::Disable => 2,
            RowOp::Remove => 3,
        };
        let client_index = i32::try_from(target.client.index()).unwrap_or(0);
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            store.set_plan_subject(target.label.clone().into());
            store.set_plan_op(plan_op);
            store.set_plan_client(client_index);
            store.set_compare_state(PageState::Empty);
            ui.global::<Nav>().set_route(Route::Plan);
        });
        if row_op == RowOp::Remove {
            // a removal is confirmed first, with what it will list (AMS-D5)
            self.lock().pending = Some(request);
            self.with_ui(|ui| {
                let store = ui.global::<Store>();
                store.set_plan_confirm_text(
                    "This builds a plan that removes the item from this client only. Nothing is written until you review the plan and apply it."
                        .into(),
                );
                store.set_plan_state(PageState::Confirm);
            });
        } else {
            self.run_plan(request, Origin::Plan);
        }
    }

    // ---- structure, compatibility and reload guidance ---------------------------------------------

    /// Loads the portable structure and the compatibility of the item the plan is about. A service
    /// without the answer leaves the panel hidden.
    fn load_compare(self: &Arc<Self>) {
        let Some(item) = self.lock().plan_item else {
            return;
        };
        let seq = {
            let mut st = self.lock();
            st.compare_seq += 1;
            st.compare_seq
        };
        let svc = Arc::clone(&self.write);
        self.spawn(
            move || svc.compare_view(item),
            move |me, r| me.on_compare(seq, r),
        );
    }

    fn on_compare(self: &Arc<Self>, seq: u64, r: Result<CompareView, ServiceError>) {
        if self.lock().compare_seq != seq {
            return;
        }
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            match &r {
                Ok(view) => {
                    store.set_cmp_title(view.title.as_str().into());
                    store.set_cmp_portable(c3::kv_rows(&view.portable));
                    store.set_cmp_overrides(c3::override_rows(&view.overrides));
                    store.set_cmp_compat(c3::compat_rows(&view.compat));
                    store.set_cmp_shown(true);
                }
                Err(_) => store.set_cmp_shown(false),
            }
        });
    }

    fn clear_compare(&self) {
        self.lock().compare_seq += 1;
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            store.set_cmp_shown(false);
            store.set_cmp_portable(cw::model(Vec::new()));
            store.set_cmp_overrides(cw::model(Vec::new()));
            store.set_cmp_compat(cw::model(Vec::new()));
        });
    }

    fn load_reload(self: &Arc<Self>, operation: OpId) {
        let seq = {
            let mut st = self.lock();
            st.reload_seq += 1;
            st.reload_seq
        };
        let svc = Arc::clone(&self.write);
        self.spawn(
            move || svc.reload_guidance(operation),
            move |me, r| me.on_reload(seq, r),
        );
    }

    fn on_reload(self: &Arc<Self>, seq: u64, r: Result<ReloadGuidanceView, ServiceError>) {
        if self.lock().reload_seq != seq {
            return;
        }
        let rows = r
            .map(|g| c3::reload_rows(&g.clients))
            .unwrap_or_else(|_| cw::model(Vec::new()));
        self.with_ui(|ui| ui.global::<Store>().set_apply_reload(rows));
    }

    // ---- Plan ------------------------------------------------------------------------------------

    fn plan_from_detail(self: &Arc<Self>) {
        let Some(key) = self.controller.detail_key() else {
            return;
        };
        self.drop_review();
        self.lock().plan_item = Some(key);
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            store.set_plan_subject(store.get_detail_title());
            store.set_plan_op(0);
            store.set_plan_state(PageState::Ready);
            store.set_compare_state(PageState::Empty);
            ui.global::<Nav>().set_route(Route::Plan);
        });
    }

    fn build_plan(self: &Arc<Self>, op: i32, client: i32, conflict: i32) {
        let (item, subject) = {
            let item = self.lock().plan_item;
            let subject = self.read_ui(|ui| ui.global::<Store>().get_plan_subject().to_string());
            (item, subject)
        };
        let Some(item) = item else { return };
        let request = match op {
            0 => {
                let Some(to) = usize::try_from(client)
                    .ok()
                    .and_then(|i| ClientId::ALL.get(i).copied())
                else {
                    return;
                };
                WritePlanRequest::AddBinding {
                    from: item,
                    to,
                    on_conflict: match conflict {
                        0 => ConflictChoice::KeepTarget,
                        1 => ConflictChoice::OverwriteTarget,
                        2 => ConflictChoice::CreateRenamedCopy {
                            new_name: format!("{subject} copy"),
                        },
                        4 => ConflictChoice::Skip,
                        _ => ConflictChoice::MergeSupportedFields,
                    },
                }
            }
            1 => WritePlanRequest::UpdateBinding {
                item,
                edit: BindingEdit {
                    enabled: Some(true),
                    endpoint: None,
                },
            },
            2 => WritePlanRequest::DisableBinding { item },
            3 => WritePlanRequest::RemoveBinding { item },
            _ => WritePlanRequest::RemoveEverywhere { items: vec![item] },
        };
        // removals are confirmed first, with what they will list (AMS-D5)
        let ask = match op {
            3 => Some(
                "This builds a plan that removes the item from this client only. Nothing is written until you review the plan and apply it.",
            ),
            4 => Some(
                "This builds a plan that removes the item from every client that has it. The review lists every file before anything is written.",
            ),
            _ => None,
        };
        if let Some(text) = ask {
            self.lock().pending = Some(request);
            self.with_ui(|ui| {
                let store = ui.global::<Store>();
                store.set_plan_confirm_text(text.into());
                store.set_plan_state(PageState::Confirm);
            });
        } else {
            self.run_plan(request, Origin::Plan);
        }
    }

    fn accept_plan_request(self: &Arc<Self>) {
        let pending = self.lock().pending.take();
        match pending {
            Some(request) => self.run_plan(request, Origin::Plan),
            None => self.with_ui(|ui| ui.global::<Store>().set_plan_state(PageState::Ready)),
        }
    }

    fn decline_plan_request(self: &Arc<Self>) {
        self.lock().pending = None;
        self.with_ui(|ui| ui.global::<Store>().set_plan_state(PageState::Ready));
    }

    fn run_plan(self: &Arc<Self>, request: WritePlanRequest, origin: Origin) {
        if !self.writable() {
            return;
        }
        self.drop_review();
        let seq = {
            let mut st = self.lock();
            st.plan_seq += 1;
            st.origin = origin;
            st.plan_seq
        };
        self.set_origin_states(origin, PageState::Busy);
        let svc = Arc::clone(&self.write);
        self.spawn(
            move || svc.create_plan(request),
            move |me, r| me.on_plan(seq, origin, r),
        );
    }

    fn on_plan(self: &Arc<Self>, seq: u64, origin: Origin, r: Result<PlanReview, ServiceError>) {
        if self.lock().plan_seq != seq {
            return;
        }
        match r {
            Ok(review) => {
                self.show_review(review, origin);
                if origin == Origin::Plan {
                    self.load_compare();
                }
            }
            Err(e) => self.on_plan_error(origin, &e),
        }
    }

    fn on_plan_error(&self, origin: Origin, e: &ServiceError) {
        let conflict = e.code == cw::CODE_EXTERNAL_CHANGE;
        let st = if conflict {
            PageState::Conflict
        } else {
            PageState::Error
        };
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            let info = cv::error_info(e);
            match origin {
                Origin::Plan => {
                    store.set_plan_error(info.clone());
                    store.set_plan_state(st);
                    store.set_compare_error(info);
                    store.set_compare_state(st);
                }
                Origin::Restore => {
                    store.set_restore_error(info);
                    store.set_restore_state(st);
                }
                Origin::Raw => {
                    store.set_rawedit_error(info);
                    store.set_rawedit_state(st);
                }
                Origin::Skills => {}
            }
        });
    }

    fn set_origin_states(&self, origin: Origin, st: PageState) {
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            match origin {
                Origin::Plan => {
                    store.set_plan_state(st);
                    store.set_compare_state(st);
                }
                Origin::Restore => store.set_restore_state(st),
                Origin::Raw => store.set_rawedit_state(st),
                Origin::Skills => {}
            }
        });
    }

    fn reload_plan(self: &Arc<Self>) {
        let has_item = self.lock().plan_item.is_some();
        let has_review = self.lock().review.is_some();
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            store.set_plan_state(if has_item || has_review {
                PageState::Ready
            } else {
                PageState::Empty
            });
            store.set_compare_state(if has_review {
                PageState::Ready
            } else {
                PageState::Empty
            });
        });
    }

    // ---- the review -------------------------------------------------------------------------------

    /// Puts the review on every page that shows it. UI thread.
    fn show_review(self: &Arc<Self>, review: PlanReview, origin: Origin) {
        let acked = vec![false; review.warnings.len()];
        let extras: Vec<Extra> = self.lock().extras.clone();
        let pending = review.warnings.iter().filter(|w| cw::needs_ack(w)).count()
            + extras.iter().filter(|e| e.needs_ack).count();
        let steps_text = if review.steps.is_empty() {
            default_steps()
        } else {
            review.steps.clone()
        };
        let kept = review
            .targets
            .iter()
            .flat_map(|t| &t.diff)
            .filter(|r| r.comment_kept)
            .count();
        let redacted = review
            .targets
            .iter()
            .flat_map(|t| &t.diff)
            .filter(|r| r.kind == DiffKind::Redacted)
            .count();
        let summary = if origin == Origin::Skills {
            format!(
                "{} file change(s) in {} skill folder(s).",
                review.changes.len(),
                review.targets.len()
            )
        } else {
            format!(
                "{} field change(s) in {} file(s), {kept} comment(s) kept, {redacted} value(s) differ and are redacted.",
                review.changes.len(),
                review.targets.len()
            )
        };
        let kind = if origin == Origin::Skills {
            3
        } else {
            match review.kind {
                ReviewKind::Operation => 0,
                ReviewKind::RawEdit => 1,
                ReviewKind::Restore => 2,
            }
        };
        {
            let mut st = self.lock();
            st.steps = vec![0; steps_text.len()];
            st.paths.clear();
            st.acked = acked.clone();
            st.origin = origin;
            st.review = Some(review.clone());
        }
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            store.set_has_review(true);
            store.set_review_kind(kind);
            store.set_review_operation(review.operation.as_str().into());
            store.set_review_compat(cw::compat_word(review.compat).into());
            store.set_review_reload(review.reload.as_str().into());
            store.set_review_summary(summary.clone().into());
            store.set_review_drift(
                review
                    .drift
                    .iter()
                    .map(|d| d.label())
                    .collect::<Vec<_>>()
                    .join(", ")
                    .into(),
            );
            store.set_review_targets(cw::target_rows(&review.targets));
            store.set_review_target_names(cw::target_names(&review.targets));
            store.set_review_changes(cw::change_rows(&review.changes));
            store.set_review_preserved(cw::preserved_rows(&review.preserved));
            store.set_review_warnings(cw::warn_rows(&review.warnings, &acked));
            store.set_review_extras(extra_rows(&extras));
            store.set_review_steps(cw::step_rows(&steps_text, &[]));
            store.set_snapshot_location(review.snapshot.location.as_str().into());
            store.set_snapshot_wording(review.snapshot.wording.as_str().into());
            store.set_snapshot_size(
                format!(
                    "About {} of {} allowed in all.",
                    cw::human_bytes(review.snapshot.bytes),
                    cw::human_bytes(review.snapshot.cap_bytes)
                )
                .into(),
            );
            store.set_cap_warning(cw::cap_warning(&review.snapshot).into());
            store.set_rollback_text(review.rollback.as_str().into());
            store.set_diff_target(0);
            store.set_diff_summary(summary.into());
            store.set_diff_tab(0);
            store.set_ack_targets(false);
            store.set_ack_pending(i32::try_from(pending).unwrap_or(i32::MAX));
            store.set_apply_phase(ApplyPhase::Review);
            store.set_apply_progress(-1.0);
            store.set_apply_paths(cw::path_rows(&[]));
            store.set_apply_live(SharedString::default());
            self.show_diff(&store, &review, 0);
            match origin {
                Origin::Plan => {
                    store.set_plan_state(PageState::Ready);
                    store.set_compare_state(PageState::Ready);
                }
                Origin::Restore => store.set_restore_state(PageState::Ready),
                Origin::Raw => {
                    store.set_rawedit_state(PageState::Ready);
                    store.set_compare_state(PageState::Ready);
                    ui.global::<Nav>().set_sheet(SheetKind::Apply);
                }
                Origin::Skills => ui.global::<Nav>().set_sheet(SheetKind::Apply),
            }
        });
    }

    /// Puts a review that the Skills page owns on the apply sheet and opens it.
    pub(crate) fn show_external(
        self: &Arc<Self>,
        review: PlanReview,
        extras: Vec<Extra>,
        ext: Arc<dyn ExternalReview>,
    ) {
        self.drop_review();
        {
            let mut st = self.lock();
            st.external = Some(ext);
            st.extras = extras;
        }
        self.show_review(review, Origin::Skills);
    }

    /// Lets the Activity list restore a skill folder through the Skills page.
    pub(crate) fn set_skill_restore(&self, start: SkillRestore) {
        self.lock().skill_restore = Some(start);
    }

    /// True while a review of the Skills page is held.
    pub(crate) fn has_external(&self) -> bool {
        self.lock().external.is_some()
    }

    /// Drops the review of the Skills page, if one is held.
    pub(crate) fn drop_external(self: &Arc<Self>) {
        if self.has_external() {
            self.drop_review();
        }
    }

    fn show_diff(&self, store: &Store<'_>, review: &PlanReview, target: usize) {
        match review.targets.get(target) {
            Some(t) => {
                store.set_diff_lines(cw::diff_rows(&t.diff));
                store.set_diff_truncated(t.diff_truncated);
            }
            None => {
                store.set_diff_lines(cw::diff_rows(&[]));
                store.set_diff_truncated(false);
            }
        }
    }

    fn pick_diff_target(self: &Arc<Self>, i: i32) {
        let Ok(i) = usize::try_from(i) else { return };
        let review = self.lock().review.clone();
        let Some(review) = review else { return };
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            store.set_diff_target(i32::try_from(i).unwrap_or(0));
            self.show_diff(&store, &review, i);
        });
    }

    /// Opens the apply sheet on the review that is on screen, with nothing acknowledged.
    fn open_review(self: &Arc<Self>) {
        let review = self.lock().review.clone();
        let Some(review) = review else { return };
        if !self.writable() || self.lock().applying {
            return;
        }
        let acked = vec![false; review.warnings.len()];
        let extras: Vec<Extra> = {
            let mut st = self.lock();
            for e in &mut st.extras {
                e.acked = false;
            }
            st.extras.clone()
        };
        let pending = review.warnings.iter().filter(|w| cw::needs_ack(w)).count()
            + extras.iter().filter(|e| e.needs_ack).count();
        self.lock().acked = acked.clone();
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            store.set_review_warnings(cw::warn_rows(&review.warnings, &acked));
            store.set_review_extras(extra_rows(&extras));
            store.set_ack_targets(false);
            store.set_ack_pending(i32::try_from(pending).unwrap_or(i32::MAX));
            store.set_apply_phase(ApplyPhase::Review);
            ui.global::<Nav>().set_sheet(SheetKind::Apply);
        });
    }

    fn toggle_ack(self: &Arc<Self>, i: i32) {
        let Ok(i) = usize::try_from(i) else { return };
        let (warning, now, pending) = {
            let mut st = self.lock();
            let Some(w) = st.review.as_ref().and_then(|r| r.warnings.get(i)).cloned() else {
                return;
            };
            if !cw::needs_ack(&w) {
                return;
            }
            let Some(flag) = st.acked.get_mut(i) else {
                return;
            };
            *flag = !*flag;
            let now = *flag;
            let review = st.review.as_ref();
            let pending = review.map_or(0, |r| {
                r.warnings
                    .iter()
                    .enumerate()
                    .filter(|(j, w)| {
                        cw::needs_ack(w) && !st.acked.get(*j).copied().unwrap_or(false)
                    })
                    .count()
            }) + st.extras.iter().filter(|e| e.needs_ack && !e.acked).count();
            (w, now, pending)
        };
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            store
                .get_review_warnings()
                .set_row_data(i, cw::warn_row(&warning, now));
            store.set_ack_pending(i32::try_from(pending).unwrap_or(i32::MAX));
        });
    }

    /// An extra confirmation of a review the Skills page owns.
    fn toggle_extra_ack(self: &Arc<Self>, i: i32) {
        let Ok(i) = usize::try_from(i) else { return };
        let (rows, pending) = {
            let mut st = self.lock();
            let warn_pending = st.review.as_ref().map_or(0, |r| {
                r.warnings
                    .iter()
                    .enumerate()
                    .filter(|(j, w)| {
                        cw::needs_ack(w) && !st.acked.get(*j).copied().unwrap_or(false)
                    })
                    .count()
            });
            let Some(e) = st.extras.get_mut(i) else {
                return;
            };
            if !e.needs_ack {
                return;
            }
            e.acked = !e.acked;
            let pending =
                warn_pending + st.extras.iter().filter(|e| e.needs_ack && !e.acked).count();
            (st.extras.clone(), pending)
        };
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            store.set_review_extras(extra_rows(&rows));
            store.set_ack_pending(i32::try_from(pending).unwrap_or(i32::MAX));
        });
    }

    // ---- apply and restore --------------------------------------------------------------------------

    fn apply(self: &Arc<Self>) {
        if !self.writable() {
            return;
        }
        // Apply is inert until the warnings and the files are acknowledged: refuse what the sheet could
        // not have offered (INV-3)
        let ready = self.read_ui(|ui| {
            let store = ui.global::<Store>();
            store.get_apply_phase() == ApplyPhase::Review
                && store.get_ack_pending() == 0
                && store.get_ack_targets()
        });
        if !ready {
            return;
        }
        let (plan, token, kinds, kind, cancel, n_steps, external, extra_flags) = {
            let mut st = self.lock();
            if st.applying {
                return;
            }
            let Some(review) = st.review.as_ref() else {
                return;
            };
            let kinds: Vec<WarningKind> = review
                .warnings
                .iter()
                .zip(&st.acked)
                .filter(|(_, a)| **a)
                .map(|(w, _)| w.kind)
                .collect();
            let plan = review.plan;
            let token = review.confirm_token;
            let kind = review.kind;
            let cancel = CancelToken::default();
            st.cancel = Some(cancel.clone());
            st.applying = true;
            st.paths.clear();
            let n = st.steps.len();
            st.steps = vec![0; n];
            let external = st.external.clone();
            let extra_flags: Vec<bool> = st.extras.iter().map(|e| e.acked).collect();
            (plan, token, kinds, kind, cancel, n, external, extra_flags)
        };
        self.mailbox
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clear();
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            store.set_apply_phase(ApplyPhase::Running);
            store.set_apply_progress(0.0);
            store.set_apply_live("Starting".into());
            store.set_apply_paths(cw::path_rows(&[]));
        });
        let me = Arc::clone(self);
        slint::Timer::single_shot(POLL, move || me.tick());
        let svc = Arc::clone(&self.write);
        let mailbox = Arc::clone(&self.mailbox);
        self.spawn(
            move || {
                let mut push = |e: ApplyEvent| {
                    mailbox.lock().unwrap_or_else(|p| p.into_inner()).push(e);
                };
                if let Some(ext) = external {
                    return ext.confirm_and_apply(&extra_flags, &cancel, &mut push);
                }
                svc.confirm(plan, token, &kinds)?;
                if kind == ReviewKind::Restore {
                    svc.restore(plan, &cancel, &mut push)
                } else {
                    svc.apply(plan, &cancel, &mut push)
                }
            },
            move |me, r| me.on_applied(n_steps, r),
        );
    }

    /// The 20 Hz redraw of a running apply. It reschedules itself while the apply runs.
    fn tick(self: Arc<Self>) {
        self.draw_events();
        if self.lock().applying {
            let me = Arc::clone(&self);
            slint::Timer::single_shot(POLL, move || me.tick());
        }
    }

    fn draw_events(&self) {
        let events: Vec<ApplyEvent> =
            std::mem::take(&mut *self.mailbox.lock().unwrap_or_else(|p| p.into_inner()));
        if events.is_empty() {
            return;
        }
        let (steps_text, steps, paths, total_paths, live) = {
            let mut st = self.lock();
            let texts = st
                .review
                .as_ref()
                .map(|r| {
                    if r.steps.is_empty() {
                        default_steps()
                    } else {
                        r.steps.clone()
                    }
                })
                .unwrap_or_default();
            let mut live = None;
            let mut total = 0u32;
            for e in &events {
                match e {
                    ApplyEvent::Stage { stage, .. } => {
                        if let Some(i) = cw::step_of(*stage) {
                            for (j, s) in st.steps.iter_mut().enumerate() {
                                if j < i {
                                    *s = 2;
                                } else if j == i {
                                    *s = 1;
                                }
                            }
                            live = Some(format!(
                                "Step {} of {}: {}",
                                i + 1,
                                texts.len(),
                                texts.get(i).map(SafeText::as_str).unwrap_or_default()
                            ));
                        } else if *stage == StageView::Recover {
                            live = Some(
                                "Something failed. Every written file is being restored from the snapshot."
                                    .to_owned(),
                            );
                        }
                    }
                    ApplyEvent::Path {
                        path,
                        progress,
                        total: t,
                        ..
                    } => {
                        total = total.max(*t);
                        match st.paths.iter_mut().find(|(p, _)| p == path) {
                            Some(slot) => slot.1 = *progress,
                            None => st.paths.push((path.clone(), *progress)),
                        }
                    }
                }
            }
            (texts, st.steps.clone(), st.paths.clone(), total, live)
        };
        let done_paths = paths
            .iter()
            .filter(|(_, p)| matches!(p, PathProgressView::Written | PathProgressView::Verified))
            .count();
        let active = steps.iter().position(|s| *s == 1);
        let n = steps_text.len().max(1);
        // the write step is the third of five: its paths fill that share of the bar
        let within = if total_paths > 0 {
            f32_of(done_paths) / f32_of(usize::try_from(total_paths).unwrap_or(1)).max(1.0)
        } else {
            0.0
        };
        let progress = active.map_or(0.0, |a| (f32_of(a) + within) / f32_of(n));
        let rows: Vec<ams_view::PathOutcome> = paths
            .iter()
            .map(|(p, s)| ams_view::PathOutcome {
                path: p.clone(),
                progress: *s,
            })
            .collect();
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            store.set_review_steps(cw::step_rows(&steps_text, &steps));
            store.set_apply_paths(cw::path_rows(&rows));
            store.set_apply_progress(progress.clamp(0.0, 1.0));
            if let Some(l) = live {
                store.set_apply_live(l.into());
            }
        });
    }

    fn on_applied(self: &Arc<Self>, n_steps: usize, r: Result<ApplyOutcome, ServiceError>) {
        {
            let mut st = self.lock();
            st.applying = false;
            st.cancel = None;
        }
        self.draw_events();
        let (restore, origin) = {
            let st = self.lock();
            (
                st.review
                    .as_ref()
                    .is_some_and(|r| r.kind == ReviewKind::Restore),
                st.origin,
            )
        };
        let external = self.lock().external.clone();
        match r {
            Ok(outcome) => {
                self.on_outcome(&outcome, restore, n_steps);
                if let Some(ext) = &external {
                    ext.finished(matches!(
                        outcome.result,
                        ApplyResultView::Applied | ApplyResultView::NoChange
                    ));
                } else if matches!(
                    outcome.result,
                    ApplyResultView::Applied | ApplyResultView::NoChange
                ) {
                    self.load_reload(outcome.operation);
                    self.load_coverage_actions();
                }
            }
            Err(e) => {
                if let Some(ext) = &external {
                    ext.finished(false);
                }
                let conflict = e.code == cw::CODE_EXTERNAL_CHANGE;
                self.with_ui(|ui| {
                    let store = ui.global::<Store>();
                    if conflict {
                        store.set_apply_phase(ApplyPhase::Conflict);
                    } else {
                        store.set_apply_error(cv::error_info(&e));
                        store.set_apply_phase(ApplyPhase::Failed);
                    }
                    store.set_apply_live(SharedString::default());
                });
                if conflict {
                    self.set_origin_states(origin, PageState::Conflict);
                }
            }
        }
        self.load_history();
    }

    fn on_outcome(&self, o: &ApplyOutcome, restore: bool, n_steps: usize) {
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            store.set_apply_paths(cw::path_rows(&o.paths));
            store.set_apply_live(SharedString::default());
            match o.result {
                ApplyResultView::Applied | ApplyResultView::NoChange => {
                    let verified = o
                        .paths
                        .iter()
                        .filter(|p| p.progress == PathProgressView::Verified)
                        .count();
                    let title = if o.result == ApplyResultView::NoChange {
                        "Nothing changed".to_owned()
                    } else {
                        let unit = if self.lock().origin == Origin::Skills {
                            "skill folder(s)"
                        } else {
                            "file(s)"
                        };
                        format!("{verified} of {} {unit} verified", o.paths.len())
                    };
                    let tail = if restore {
                        "The record this snapshot came from stays in Activity."
                    } else {
                        "The snapshot stays available in Activity, and restoring it is itself reviewed and recorded."
                    };
                    store.set_apply_title(title.into());
                    store.set_apply_body(
                        format!("{} {} {tail}", o.verification.as_str(), o.reload.as_str())
                            .trim()
                            .to_owned()
                            .into(),
                    );
                    let done = vec![2; n_steps];
                    let texts: Vec<SafeText> = self
                        .lock()
                        .review
                        .as_ref()
                        .map(|r| r.steps.clone())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(default_steps);
                    store.set_review_steps(cw::step_rows(&texts, &done));
                    store.set_apply_progress(1.0);
                    store.set_apply_phase(ApplyPhase::Done);
                }
                ApplyResultView::Recovered | ApplyResultView::PartialRecovery => {
                    let partial = o.result == ApplyResultView::PartialRecovery;
                    store.set_apply_error(crate::generated::ErrorInfo {
                        code: SharedString::default(),
                        title: if partial {
                            "The change did not complete and some files could not be restored".into()
                        } else {
                            "The change did not complete and every file was restored".into()
                        },
                        protection: o.verification.as_str().into(),
                        cause: SharedString::default(),
                        next: if partial {
                            "Open Activity and choose Recover on this operation. The files that could not be restored are listed in the review.".into()
                        } else {
                            "Nothing was changed. Review a new plan when you are ready.".into()
                        },
                    });
                    store.set_apply_phase(ApplyPhase::Failed);
                }
            }
        });
    }

    fn cancel_apply(self: &Arc<Self>) {
        if let Some(t) = self.lock().cancel.as_ref() {
            t.cancel();
        }
    }

    /// The sheet closed (Cancel, Escape or Close): a finished or failed review is dropped.
    fn close_review(self: &Arc<Self>) {
        if self.lock().applying {
            return;
        }
        let phase = self.read_ui(|ui| ui.global::<Store>().get_apply_phase());
        let origin_now = self.lock().origin;
        if phase == ApplyPhase::Review && origin_now != Origin::Skills {
            return; // the plan stays on its page; Review plan opens it again
        }
        let (restore, origin) = {
            let st = self.lock();
            (
                st.review
                    .as_ref()
                    .is_some_and(|r| r.kind == ReviewKind::Restore),
                st.origin,
            )
        };
        self.drop_review();
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            store.set_apply_phase(ApplyPhase::Review);
            match origin {
                Origin::Plan => {
                    store.set_plan_state(PageState::Ready);
                    store.set_compare_state(PageState::Empty);
                }
                Origin::Restore => store.set_restore_state(PageState::Empty),
                Origin::Raw => store.set_rawedit_state(PageState::Ready),
                Origin::Skills => {}
            }
            if restore && phase == ApplyPhase::Done {
                ui.global::<Nav>().set_route(Route::Activity);
            }
        });
    }

    /// Forgets the review that is open and asks the service to drop its plan (nothing was written by it).
    fn drop_review(self: &Arc<Self>) {
        let (old, external) = {
            let mut st = self.lock();
            st.acked.clear();
            st.extras.clear();
            (st.review.take(), st.external.take())
        };
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            store.set_has_review(false);
            store.set_review_warnings(cw::warn_rows(&[], &[]));
            store.set_review_extras(extra_rows(&[]));
            store.set_review_changes(cw::change_rows(&[]));
            store.set_review_targets(cw::target_rows(&[]));
            store.set_review_target_names(cw::target_names(&[]));
            store.set_review_preserved(cw::preserved_rows(&[]));
            store.set_review_steps(cw::step_rows(&[], &[]));
            store.set_diff_lines(cw::diff_rows(&[]));
            store.set_cap_warning(SharedString::default());
            store.set_apply_reload(cw::model(Vec::new()));
        });
        self.clear_compare();
        if let Some(ext) = external {
            // a skill plan that was applied is gone already; the call then changes nothing
            self.spawn(
                move || {
                    ext.cancel();
                },
                |_, ()| {},
            );
        } else if let Some(r) = old {
            // a plan that was applied is gone already; a refusal here changes nothing
            let svc = Arc::clone(&self.write);
            let plan = r.plan;
            self.spawn(move || svc.cancel_plan(plan).is_ok(), |_, _| {});
        }
    }

    /// A plan or a restore was refused because a file changed: forget it and scan again (FLOW-15).
    fn rescan_after_conflict(self: &Arc<Self>) {
        self.drop_review();
        let has_item = self.lock().plan_item.is_some();
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            store.set_plan_state(if has_item {
                PageState::Ready
            } else {
                PageState::Empty
            });
            store.set_compare_state(PageState::Empty);
            store.set_restore_state(PageState::Empty);
            if store.get_rawedit_state() == PageState::Conflict {
                store.set_rawedit_state(if store.get_rawedit_text().is_empty() {
                    PageState::Empty
                } else {
                    PageState::Ready
                });
            }
            ui.global::<Actions>().invoke_scan();
        });
    }

    // ---- Activity and Restore --------------------------------------------------------------------------

    fn load_history(self: &Arc<Self>) {
        let seq = {
            let mut st = self.lock();
            st.history_seq += 1;
            st.history_seq
        };
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            if store.get_activity_state() == PageState::Empty
                || store.get_activity_state() == PageState::Error
            {
                store.set_activity_state(PageState::Loading);
            }
        });
        let svc = Arc::clone(&self.write);
        self.spawn(move || svc.history(), move |me, r| me.on_history(seq, r));
    }

    fn on_history(self: &Arc<Self>, seq: u64, r: Result<HistoryView, ServiceError>) {
        if self.lock().history_seq != seq {
            return;
        }
        match r {
            Ok(view) => {
                {
                    let mut st = self.lock();
                    st.history_ids = view.rows.iter().map(|r| r.operation).collect();
                    st.history_names = view
                        .rows
                        .iter()
                        .map(|r| r.what.as_str().to_owned())
                        .collect();
                    st.history_skill = view.rows.iter().map(|r| r.skill).collect();
                }
                self.with_ui(|ui| {
                    let store = ui.global::<Store>();
                    store.set_history(cw::op_rows(&view.rows));
                    store.set_recovery_count(
                        i32::try_from(view.recovery_required).unwrap_or(i32::MAX),
                    );
                    // a confirmation or a running recovery keeps its state
                    if !matches!(
                        store.get_activity_state(),
                        PageState::Confirm | PageState::Busy
                    ) {
                        store.set_activity_state(if view.rows.is_empty() {
                            PageState::Empty
                        } else {
                            PageState::Ready
                        });
                    }
                });
            }
            Err(e) => self.with_ui(|ui| {
                let store = ui.global::<Store>();
                store.set_activity_error(cv::error_info(&e));
                store.set_activity_state(PageState::Error);
            }),
        }
    }

    fn row_op(&self, i: i32) -> Option<(OpId, String)> {
        let st = self.lock();
        let i = usize::try_from(i).ok()?;
        Some((*st.history_ids.get(i)?, st.history_names.get(i)?.clone()))
    }

    fn ask_recover(self: &Arc<Self>, i: i32) {
        let Some((op, name)) = self.row_op(i) else {
            return;
        };
        if !self.writable() {
            return;
        }
        self.lock().recover_op = Some(op);
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            store.set_activity_confirm_text(
                format!(
                    "AMS restores the files this operation touched from its snapshot, checks them and records the recovery. Operation: {name}."
                )
                .into(),
            );
            store.set_activity_note(SharedString::default());
            store.set_activity_state(PageState::Confirm);
        });
    }

    fn accept_recover(self: &Arc<Self>) {
        let op = self.lock().recover_op.take();
        let Some(op) = op else {
            self.with_ui(|ui| ui.global::<Store>().set_activity_state(PageState::Ready));
            return;
        };
        if !self.writable() {
            return;
        }
        self.with_ui(|ui| ui.global::<Store>().set_activity_state(PageState::Busy));
        let svc = Arc::clone(&self.write);
        self.spawn(move || svc.recover(op), move |me, r| me.on_recovered(r));
    }

    fn on_recovered(self: &Arc<Self>, r: Result<ApplyOutcome, ServiceError>) {
        match r {
            Ok(o) => {
                let text = format!("{} {}", o.verification.as_str(), o.reload.as_str());
                self.with_ui(|ui| {
                    let store = ui.global::<Store>();
                    store.set_activity_note(text.trim().to_owned().into());
                    store.set_activity_state(PageState::Ready);
                });
                self.load_history();
            }
            Err(e) => self.with_ui(|ui| {
                let store = ui.global::<Store>();
                store.set_activity_error(cv::error_info(&e));
                store.set_activity_state(PageState::Error);
            }),
        }
    }

    fn decline_recover(self: &Arc<Self>) {
        self.lock().recover_op = None;
        self.with_ui(|ui| ui.global::<Store>().set_activity_state(PageState::Ready));
    }

    fn restore_preview(self: &Arc<Self>, i: i32) {
        let Some((op, name)) = self.row_op(i) else {
            return;
        };
        let skill_restore = {
            let st = self.lock();
            let skill = usize::try_from(i)
                .ok()
                .and_then(|i| st.history_skill.get(i).copied())
                .unwrap_or(false);
            if skill {
                st.skill_restore.clone()
            } else {
                None
            }
        };
        if let Some(start) = skill_restore {
            // a skill folder is restored through the reviewed skill plan of the Skills page (AMS-D108)
            self.drop_review();
            start(op);
            return;
        }
        self.restore_operation(op, name);
    }

    /// Opens the restore review of one operation (an Activity row, or an applied plan of a setup file import).
    pub(crate) fn restore_operation(self: &Arc<Self>, op: OpId, name: String) {
        self.drop_review();
        let seq = {
            let mut st = self.lock();
            st.plan_seq += 1;
            st.origin = Origin::Restore;
            st.plan_seq
        };
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            store.set_restore_title(name.into());
            store.set_restore_state(PageState::Loading);
            ui.global::<Nav>().set_route(Route::Restore);
        });
        let svc = Arc::clone(&self.write);
        self.spawn(
            move || svc.restore_preview(op),
            move |me, r| me.on_plan(seq, Origin::Restore, r),
        );
    }

    fn reload_restore(self: &Arc<Self>) {
        let has = self.lock().review.is_some();
        self.with_ui(|ui| {
            ui.global::<Store>().set_restore_state(if has {
                PageState::Ready
            } else {
                PageState::Empty
            });
        });
    }

    // ---- Raw Config ----------------------------------------------------------------------------------------

    fn open_raw_config(self: &Arc<Self>) {
        let Some(key) = self.controller.detail_key() else {
            return;
        };
        if !self.writable() {
            return;
        }
        self.drop_review();
        self.lock().raw_item = Some(key);
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            store.set_rawedit_state(PageState::Loading);
            ui.global::<Nav>().set_route(Route::RawConfig);
        });
        let svc = self.controller.service();
        self.spawn(move || svc.raw(key), move |me, r| me.on_raw_text(r));
    }

    fn on_raw_text(self: &Arc<Self>, r: Result<ams_view::RawView, ServiceError>) {
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            match r {
                Ok(raw) => {
                    store.set_rawedit_title(raw.title.as_str().into());
                    store.set_rawedit_source(raw.source_path.as_str().into());
                    store.set_rawedit_text(raw.text.as_str().into());
                    store.set_rawedit_state(PageState::Ready);
                }
                Err(e) => {
                    store.set_rawedit_error(cv::error_info(&e));
                    store.set_rawedit_state(PageState::Error);
                }
            }
        });
    }

    fn build_raw_plan(self: &Arc<Self>, text: &str) {
        let Some(item) = self.lock().raw_item else {
            return;
        };
        self.run_plan(
            WritePlanRequest::RawEdit {
                item,
                text: text.to_owned(),
            },
            Origin::Raw,
        );
    }

    /// Retry on the Raw Config page: the editor comes back with the text as it was typed.
    fn reload_rawedit(self: &Arc<Self>) {
        let has_text = self.read_ui(|ui| !ui.global::<Store>().get_rawedit_text().is_empty());
        if has_text {
            self.with_ui(|ui| ui.global::<Store>().set_rawedit_state(PageState::Ready));
        } else {
            self.open_raw_config();
        }
    }
}

/// The extra confirmations of a review as rows of the apply sheet.
fn extra_rows(extras: &[Extra]) -> slint::ModelRc<crate::generated::WarnRow> {
    cw::model(
        extras
            .iter()
            .map(|e| crate::generated::WarnRow {
                word: e.word.clone().into(),
                text: e.text.clone().into(),
                needs_ack: e.needs_ack,
                acked: e.acked,
                kept: !e.needs_ack,
            })
            .collect(),
    )
}

/// A count as a fraction base. Counts here are a handful of files, so no precision is lost.
#[allow(clippy::cast_precision_loss)]
fn f32_of(n: usize) -> f32 {
    n as f32
}
