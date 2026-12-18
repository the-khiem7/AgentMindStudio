//! The controller of the setup file sheets (Phase 7, AMS-D132 to AMS-D141). It turns the `SetupActions` of
//! the Export sheet and the Import sheet into `SetupService` and `WriteService` calls that run through the
//! shared runner (a worker thread in the product, inline in tests) and writes each reply into `SetupStore`
//! on the UI thread. It holds redacted view data only.
//!
//! An import is a queue of one-server Add plans (AMS-D139). The controller plans the first pick, shows its
//! review, and only after the user acknowledged it confirms and applies it; then it plans the next pick, and
//! it stops at the first refusal. A step of the stepper is entered through `import_next` only, which checks
//! what the step needs, so a step cannot be skipped. Nothing is applied in Read-only mode and nothing is
//! applied without the acknowledgements the sheet shows (INV-2, INV-3, INV-16).
//!
//! The file chooser is a port: the UI crate has no operating-system authority, so the host lends a
//! [`FilePicker`] or none (then the sheets have the path field only).

use crate::controller::{Controller, Reply};
use crate::convert as cv;
use crate::convert_setup as cs;
use crate::convert_write as cw;
use crate::generated::{
    AppWindow, ExportPhase, ImportPhase, Nav, QueuePhase, SetupActions, SetupStore, SheetKind,
};
use crate::writectl::WriteController;
use ams_service_api::{CancelToken, ServiceError, SetupService, WriteService};
use ams_view::{
    ApplyResultView, ClientId, ConflictChoice, ItemKey, OpId, PlanReview, SafeText,
    SetupExportError, SetupExportPreview, SetupExportRequest, SetupExportResult, SetupImportView,
    SetupPick, UserFacingError, WarningKind, WritePlanRequest,
};
use slint::{ComponentHandle, SharedString};
use std::sync::{Arc, Mutex, MutexGuard};

/// The file chooser of the host. A native dialog needs the operating system, which this crate does not
/// have; the shell passes one, tests pass a fake, and without one the sheets show no Browse button.
pub trait FilePicker: Send + Sync + 'static {
    /// A setup file to read, or `None` when the user cancelled.
    fn pick_open(&self) -> Option<String>;
    /// An output file; `default_name` is the suggested file name. `None` when the user cancelled.
    fn pick_save(&self, default_name: &str) -> Option<String>;
}

#[derive(Default)]
struct Ex {
    seq: u64,
    items: Vec<ItemKey>,
    checked: Vec<bool>,
    default_name: String,
    rows: Option<SetupExportPreview>,
}

#[derive(Default)]
struct Im {
    seq: u64,
    view: Option<SetupImportView>,
    picked: Vec<bool>,
    target: Vec<Option<usize>>,
    conflict: Vec<i32>,
    /// The server the Targets step shows.
    focus: usize,
    preferred: Option<ClientId>,
    queue: Vec<usize>,
    pos: usize,
    review: Option<PlanReview>,
    acked: Vec<bool>,
    done: Vec<(OpId, String, bool)>,
    applying: bool,
}

#[derive(Default)]
struct SState {
    ex: Ex,
    im: Im,
}

pub(crate) struct SetupController {
    ui: slint::Weak<AppWindow>,
    controller: Arc<Controller>,
    setup: Arc<dyn SetupService>,
    write: Option<Arc<dyn WriteService>>,
    writes: Option<Arc<WriteController>>,
    picker: Option<Arc<dyn FilePicker>>,
    state: Mutex<SState>,
}

fn err(
    code: &'static str,
    what: &'static str,
    protected: &'static str,
    next: &'static str,
) -> UserFacingError {
    UserFacingError {
        code,
        what_failed: SafeText::from_catalogue(what),
        what_was_protected: SafeText::from_catalogue(protected),
        cause: None,
        next_action: SafeText::from_catalogue(next),
    }
}

fn conflict_choice(code: i32, name: &str) -> ConflictChoice {
    match code {
        1 => ConflictChoice::OverwriteTarget,
        2 => ConflictChoice::CreateRenamedCopy {
            new_name: format!("{name}-copy"),
        },
        _ => ConflictChoice::KeepTarget,
    }
}

impl SetupController {
    /// Wires every `SetupActions` callback of `ui` to a new controller.
    pub(crate) fn install(
        ui: &AppWindow,
        controller: Arc<Controller>,
        setup: Arc<dyn SetupService>,
        write: Option<Arc<dyn WriteService>>,
        writes: Option<Arc<WriteController>>,
        picker: Option<Arc<dyn FilePicker>>,
    ) -> Arc<SetupController> {
        let c = Arc::new(SetupController {
            ui: ui.as_weak(),
            controller,
            setup,
            write,
            writes,
            picker,
            state: Mutex::new(SState::default()),
        });
        ui.global::<SetupStore>()
            .set_can_browse(c.picker.is_some());
        let a = ui.global::<SetupActions>();
        let k = || Arc::clone(&c);
        a.on_open_export({
            let c = k();
            move || c.open_export()
        });
        a.on_open_import({
            let c = k();
            move |i| c.open_import(i)
        });
        a.on_export_closed({
            let c = k();
            move || c.export_closed()
        });
        a.on_import_closed({
            let c = k();
            move || c.import_closed()
        });
        a.on_export_toggle({
            let c = k();
            move |i| c.export_toggle(i)
        });
        a.on_export_path_edited({
            let c = k();
            move |_| c.export_edited()
        });
        a.on_export_browse({
            let c = k();
            move || c.export_browse()
        });
        a.on_export_run({
            let c = k();
            move || c.export_run()
        });
        a.on_import_path_edited({
            let c = k();
            move |_| c.import_edited()
        });
        a.on_import_browse({
            let c = k();
            move || c.import_browse()
        });
        a.on_import_read({
            let c = k();
            move || c.import_read()
        });
        a.on_import_next({
            let c = k();
            move || c.import_next()
        });
        a.on_import_back({
            let c = k();
            move || c.import_back()
        });
        a.on_import_toggle_server({
            let c = k();
            move |i| c.toggle_server(i)
        });
        a.on_import_focus_server({
            let c = k();
            move |i| c.focus_server(i)
        });
        a.on_import_pick_target({
            let c = k();
            move |i| c.pick_target(i)
        });
        a.on_import_conflict({
            let c = k();
            move |i| c.set_conflict(i)
        });
        a.on_import_ack_toggle({
            let c = k();
            move |i| c.toggle_ack(i)
        });
        a.on_import_apply({
            let c = k();
            move || c.apply()
        });
        a.on_import_restore({
            let c = k();
            move |i| c.restore(i)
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

    /// Applying is offered only in Standard mode (FR-SAFE-5); the sheet already shows it off in Read-only mode.
    fn writable(&self) -> bool {
        self.read_ui(|ui| !ui.global::<Nav>().get_read_only())
    }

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

    // ---- Export -----------------------------------------------------------------------------------

    fn open_export(self: &Arc<Self>) {
        let seq = {
            let mut st = self.lock();
            st.ex = Ex {
                seq: st.ex.seq + 1,
                ..Ex::default()
            };
            st.ex.seq
        };
        self.with_ui(|ui| {
            let s = ui.global::<SetupStore>();
            s.set_ex_phase(ExportPhase::Loading);
            s.set_ex_rows(cs::export_rows(&[], &[]));
            s.set_ex_checked(0);
            s.set_ex_path(SharedString::default());
            s.set_ex_overwrite_needed(false);
            s.set_ex_overwrite(false);
            s.set_ex_findings(cs::findings(&[]));
            ui.global::<Nav>().set_sheet(SheetKind::ExportSetup);
        });
        let svc = Arc::clone(&self.setup);
        self.spawn(
            move || svc.export_preview(),
            move |me, r| me.on_preview(seq, r),
        );
    }

    fn on_preview(self: &Arc<Self>, seq: u64, r: Result<SetupExportPreview, ServiceError>) {
        if self.lock().ex.seq != seq {
            return;
        }
        match r {
            Ok(p) => {
                let n = p.servers.len();
                {
                    let mut st = self.lock();
                    st.ex.items = p.servers.iter().map(|r| r.item).collect();
                    st.ex.checked = vec![true; n];
                    st.ex.default_name = p.default_name.as_str().to_owned();
                    st.ex.rows = Some(p.clone());
                }
                self.with_ui(|ui| {
                    let s = ui.global::<SetupStore>();
                    s.set_ex_rows(cs::export_rows(&p.servers, &vec![true; n]));
                    s.set_ex_checked(i32::try_from(n).unwrap_or(i32::MAX));
                    s.set_ex_phase(if n == 0 {
                        ExportPhase::Empty
                    } else {
                        ExportPhase::Ready
                    });
                });
            }
            Err(e) => self.with_ui(|ui| {
                let s = ui.global::<SetupStore>();
                s.set_ex_error(cv::error_info(&e));
                s.set_ex_phase(ExportPhase::Error);
            }),
        }
    }

    fn redraw_export_rows(&self) {
        let (rows, checked) = {
            let st = self.lock();
            (
                st.ex.rows.as_ref().map(|p| p.servers.clone()),
                st.ex.checked.clone(),
            )
        };
        let Some(rows) = rows else { return };
        let n = checked.iter().filter(|c| **c).count();
        self.with_ui(|ui| {
            let s = ui.global::<SetupStore>();
            s.set_ex_rows(cs::merge(s.get_ex_rows(), cs::export_rows(&rows, &checked)));
            s.set_ex_checked(i32::try_from(n).unwrap_or(i32::MAX));
        });
    }

    /// A change of the selection or of the path clears what the last attempt said.
    fn export_edited(self: &Arc<Self>) {
        self.with_ui(|ui| {
            let s = ui.global::<SetupStore>();
            if matches!(
                s.get_ex_phase(),
                ExportPhase::Blocked | ExportPhase::Error
            ) {
                s.set_ex_phase(ExportPhase::Ready);
                s.set_ex_findings(cs::findings(&[]));
            }
            s.set_ex_overwrite_needed(false);
            s.set_ex_overwrite(false);
        });
    }

    fn export_toggle(self: &Arc<Self>, i: i32) {
        let Ok(i) = usize::try_from(i) else { return };
        {
            let mut st = self.lock();
            let Some(c) = st.ex.checked.get_mut(i) else {
                return;
            };
            *c = !*c;
        }
        self.redraw_export_rows();
        self.export_edited();
    }

    fn export_browse(self: &Arc<Self>) {
        let Some(p) = self.picker.clone() else { return };
        let name = self.lock().ex.default_name.clone();
        if let Some(path) = p.pick_save(&name) {
            self.with_ui(|ui| ui.global::<SetupStore>().set_ex_path(path.into()));
            self.export_edited();
        }
    }

    fn export_run(self: &Arc<Self>) {
        let (request, seq) = {
            let st = self.lock();
            let items: Vec<ItemKey> = st
                .ex
                .items
                .iter()
                .zip(&st.ex.checked)
                .filter(|(_, c)| **c)
                .map(|(k, _)| *k)
                .collect();
            let (path, overwrite, needed, phase) = self.read_ui(|ui| {
                let s = ui.global::<SetupStore>();
                (
                    s.get_ex_path().to_string(),
                    s.get_ex_overwrite(),
                    s.get_ex_overwrite_needed(),
                    s.get_ex_phase(),
                )
            });
            let busy = matches!(
                phase,
                ExportPhase::Loading
                    | ExportPhase::Writing
                    | ExportPhase::Empty
                    | ExportPhase::Done
            );
            // refuse what the sheet could not have offered
            if busy || items.is_empty() || path.is_empty() || (needed && !overwrite) {
                return;
            }
            (
                SetupExportRequest {
                    items,
                    path,
                    overwrite,
                },
                st.ex.seq,
            )
        };
        self.with_ui(|ui| ui.global::<SetupStore>().set_ex_phase(ExportPhase::Writing));
        let svc = Arc::clone(&self.setup);
        self.spawn(
            move || svc.export(&request),
            move |me, r| me.on_exported(seq, r),
        );
    }

    fn on_exported(
        self: &Arc<Self>,
        seq: u64,
        r: Result<SetupExportResult, Box<SetupExportError>>,
    ) {
        if self.lock().ex.seq != seq {
            return;
        }
        self.with_ui(|ui| {
            let s = ui.global::<SetupStore>();
            match r {
                Ok(res) => {
                    s.set_ex_res_name(res.file_name.as_str().into());
                    s.set_ex_res_size(cs::size_words(res.bytes).into());
                    s.set_ex_res_sha(res.sha256.as_str().into());
                    s.set_ex_res_servers(res.servers.to_string().into());
                    s.set_ex_res_secrets(cs::secrets_words(res.secret_names).into());
                    s.set_ex_res_note(res.note.as_str().into());
                    s.set_ex_res_warnings(cs::names(
                        &res.warnings
                            .iter()
                            .map(|w| w.as_str().to_owned())
                            .collect::<Vec<_>>(),
                    ));
                    s.set_ex_phase(ExportPhase::Done);
                }
                Err(e) => {
                    s.set_ex_error(cv::error_info(&e.error));
                    s.set_ex_overwrite_needed(e.error.code == "AMS-SET-007");
                    s.set_ex_overwrite(false);
                    s.set_ex_findings(cs::findings(&e.findings));
                    s.set_ex_phase(if e.findings.is_empty() {
                        ExportPhase::Error
                    } else {
                        ExportPhase::Blocked
                    });
                }
            }
        });
    }

    fn export_closed(self: &Arc<Self>) {
        {
            let mut st = self.lock();
            st.ex = Ex {
                seq: st.ex.seq + 1,
                ..Ex::default()
            };
        }
        self.with_ui(|ui| {
            let s = ui.global::<SetupStore>();
            s.set_ex_phase(ExportPhase::Empty);
            s.set_ex_rows(cs::export_rows(&[], &[]));
            s.set_ex_findings(cs::findings(&[]));
            s.set_ex_path(SharedString::default());
            s.set_ex_overwrite(false);
            s.set_ex_overwrite_needed(false);
        });
    }

    // ---- Import -----------------------------------------------------------------------------------

    fn open_import(self: &Arc<Self>, client: i32) {
        self.reset_import();
        let preferred = usize::try_from(client)
            .ok()
            .and_then(|i| ClientId::ALL.get(i).copied());
        self.lock().im.preferred = preferred;
        self.with_ui(|ui| ui.global::<Nav>().set_sheet(SheetKind::ImportSetup));
    }

    /// Back to a fresh File step. A review that was held is dropped first.
    fn reset_import(self: &Arc<Self>) {
        self.drop_review();
        {
            let mut st = self.lock();
            let seq = st.im.seq + 1;
            st.im = Im {
                seq,
                ..Im::default()
            };
        }
        self.with_ui(|ui| {
            let s = ui.global::<SetupStore>();
            s.set_im_step(0);
            s.set_im_phase(ImportPhase::Idle);
            s.set_im_path(SharedString::default());
            s.set_im_servers(cs::server_rows(&empty_view(), &[], &[], &[]));
            s.set_im_targets(cs::target_rows(&[], None));
            s.set_im_picked_names(cs::names(&[]));
            s.set_im_picked(0);
            s.set_im_with_target(0);
            s.set_im_focus(0);
            s.set_im_focus_pick(0);
            s.set_im_conflict(0);
            s.set_im_queue(QueuePhase::Idle);
            s.set_im_n(0);
            s.set_im_m(0);
            s.set_im_done(cs::done_rows(&[]));
            s.set_im_secrets_needed(cs::names(&[]));
            s.set_im_ack_files(false);
            s.set_im_ack_pending(0);
            s.set_im_live(SharedString::default());
        });
    }

    fn import_closed(self: &Arc<Self>) {
        self.reset_import();
    }

    /// A held plan that was not applied is dropped; nothing was written.
    fn drop_review(self: &Arc<Self>) {
        let plan = {
            let mut st = self.lock();
            st.im.acked.clear();
            st.im.review.take().map(|r| r.plan)
        };
        if let (Some(plan), Some(w)) = (plan, self.write.clone()) {
            self.spawn(move || w.cancel_plan(plan), |_, _| {});
        }
    }

    /// The path was typed: what an earlier read said no longer holds.
    fn import_edited(self: &Arc<Self>) {
        let had = self.lock().im.view.is_some();
        if had || self.read_ui(|ui| ui.global::<SetupStore>().get_im_phase()) == ImportPhase::Error
        {
            {
                let mut st = self.lock();
                st.im.seq += 1;
                st.im.view = None;
            }
            self.with_ui(|ui| ui.global::<SetupStore>().set_im_phase(ImportPhase::Idle));
        }
    }

    fn import_browse(self: &Arc<Self>) {
        let Some(p) = self.picker.clone() else { return };
        if let Some(path) = p.pick_open() {
            self.with_ui(|ui| ui.global::<SetupStore>().set_im_path(path.into()));
            self.import_edited();
        }
    }

    fn import_read(self: &Arc<Self>) {
        let (path, seq) = {
            let mut st = self.lock();
            st.im.seq += 1;
            (
                self.read_ui(|ui| ui.global::<SetupStore>().get_im_path().to_string()),
                st.im.seq,
            )
        };
        if path.is_empty() {
            return;
        }
        self.with_ui(|ui| ui.global::<SetupStore>().set_im_phase(ImportPhase::Reading));
        let svc = Arc::clone(&self.setup);
        self.spawn(
            move || svc.import_read(&path),
            move |me, r| me.on_read(seq, r),
        );
    }

    fn on_read(self: &Arc<Self>, seq: u64, r: Result<SetupImportView, ServiceError>) {
        if self.lock().im.seq != seq {
            return;
        }
        match r {
            Ok(view) => {
                let n = view.servers.len();
                {
                    let mut st = self.lock();
                    let preferred = st.im.preferred;
                    let pre = preferred.and_then(|c| {
                        view.targets
                            .iter()
                            .position(|t| t.client == c && t.pickable)
                    });
                    st.im.picked = vec![true; n];
                    st.im.target = vec![pre; n];
                    st.im.conflict = vec![0; n];
                    st.im.focus = 0;
                    st.im.view = Some(view.clone());
                }
                self.with_ui(|ui| {
                    let s = ui.global::<SetupStore>();
                    s.set_im_format(format!("Format {}", view.format).into());
                    s.set_im_version(view.tool_version.as_str().into());
                    s.set_im_sha(view.sha256.as_str().into());
                    s.set_im_checksum(
                        "The checksum matches and the format is supported. Nothing was written."
                            .into(),
                    );
                    s.set_im_phase(ImportPhase::Ready);
                });
                self.redraw_import();
            }
            Err(e) => self.with_ui(|ui| {
                let s = ui.global::<SetupStore>();
                s.set_im_error(cv::error_info(&e));
                s.set_im_phase(ImportPhase::Error);
            }),
        }
    }

    /// Writes the servers, the picks, the targets and the conflict of the server in focus into the store.
    fn redraw_import(&self) {
        let snap = {
            let mut st = self.lock();
            let Some(view) = st.im.view.clone() else {
                return;
            };
            let picked_idx: Vec<usize> = st
                .im
                .picked
                .iter()
                .enumerate()
                .filter(|(_, p)| **p)
                .map(|(i, _)| i)
                .collect();
            if !picked_idx.contains(&st.im.focus) {
                st.im.focus = picked_idx.first().copied().unwrap_or(0);
            }
            let with_target = picked_idx
                .iter()
                .filter(|i| st.im.target.get(**i).copied().flatten().is_some())
                .count();
            (
                view,
                st.im.picked.clone(),
                st.im.target.clone(),
                st.im.conflict.clone(),
                st.im.focus,
                picked_idx,
                with_target,
            )
        };
        let (view, picked, target, conflict, focus, picked_idx, with_target) = snap;
        let names: Vec<String> = picked_idx
            .iter()
            .filter_map(|i| view.servers.get(*i))
            .map(|s| s.name.as_str().to_owned())
            .collect();
        let pos = picked_idx.iter().position(|i| *i == focus).unwrap_or(0);
        self.with_ui(|ui| {
            let s = ui.global::<SetupStore>();
            s.set_im_servers(cs::merge(
                s.get_im_servers(),
                cs::server_rows(&view, &picked, &target, &conflict),
            ));
            s.set_im_picked(i32::try_from(picked_idx.len()).unwrap_or(i32::MAX));
            s.set_im_with_target(i32::try_from(with_target).unwrap_or(i32::MAX));
            s.set_im_picked_names(cs::names(&names));
            s.set_im_focus(i32::try_from(focus).unwrap_or(0));
            s.set_im_focus_pick(i32::try_from(pos).unwrap_or(0));
            s.set_im_targets(cs::merge(
                s.get_im_targets(),
                cs::target_rows(&view.targets, target.get(focus).copied().flatten()),
            ));
            s.set_im_conflict(conflict.get(focus).copied().unwrap_or(0));
        });
    }

    fn toggle_server(self: &Arc<Self>, i: i32) {
        let Ok(i) = usize::try_from(i) else { return };
        {
            let mut st = self.lock();
            let Some(p) = st.im.picked.get_mut(i) else {
                return;
            };
            *p = !*p;
        }
        self.redraw_import();
    }

    fn focus_server(self: &Arc<Self>, pos: i32) {
        let Ok(pos) = usize::try_from(pos) else { return };
        {
            let mut st = self.lock();
            let idx = st
                .im
                .picked
                .iter()
                .enumerate()
                .filter(|(_, p)| **p)
                .map(|(i, _)| i)
                .nth(pos);
            let Some(idx) = idx else { return };
            st.im.focus = idx;
        }
        self.redraw_import();
    }

    fn pick_target(self: &Arc<Self>, t: i32) {
        let Ok(t) = usize::try_from(t) else { return };
        {
            let mut st = self.lock();
            let pickable = st
                .im
                .view
                .as_ref()
                .and_then(|v| v.targets.get(t))
                .is_some_and(|x| x.pickable);
            if !pickable {
                return;
            }
            let f = st.im.focus;
            let Some(slot) = st.im.target.get_mut(f) else {
                return;
            };
            *slot = if *slot == Some(t) { None } else { Some(t) };
        }
        self.redraw_import();
    }

    fn set_conflict(self: &Arc<Self>, c: i32) {
        {
            let mut st = self.lock();
            let f = st.im.focus;
            let Some(slot) = st.im.conflict.get_mut(f) else {
                return;
            };
            *slot = c.clamp(0, 2);
        }
        self.redraw_import();
    }

    fn step(&self) -> i32 {
        self.read_ui(|ui| ui.global::<SetupStore>().get_im_step())
    }

    fn set_step(&self, n: i32) {
        self.with_ui(|ui| ui.global::<SetupStore>().set_im_step(n));
    }

    /// What the current step needs before the next one opens.
    fn step_ready(&self) -> bool {
        let phase = self.read_ui(|ui| ui.global::<SetupStore>().get_im_phase());
        let st = self.lock();
        match self.step() {
            0 => phase == ImportPhase::Ready && st.im.view.is_some(),
            1 => st.im.picked.iter().any(|p| *p),
            2 => {
                let mut any = false;
                for (i, p) in st.im.picked.iter().enumerate() {
                    if *p {
                        any = true;
                        if st.im.target.get(i).copied().flatten().is_none() {
                            return false;
                        }
                    }
                }
                any
            }
            _ => false,
        }
    }

    fn import_next(self: &Arc<Self>) {
        if !self.step_ready() {
            return;
        }
        let next = self.step() + 1;
        self.set_step(next);
        if next == 3 {
            self.begin_queue();
        } else {
            self.redraw_import();
        }
    }

    fn import_back(self: &Arc<Self>) {
        let step = self.step();
        let blocked = {
            let st = self.lock();
            step == 0 || !st.im.done.is_empty() || st.im.applying
        };
        if blocked {
            return;
        }
        if step == 3 {
            self.drop_review();
            {
                let mut st = self.lock();
                st.im.seq += 1;
                st.im.queue.clear();
                st.im.pos = 0;
            }
            self.with_ui(|ui| {
                let s = ui.global::<SetupStore>();
                s.set_im_queue(QueuePhase::Idle);
                s.set_im_m(0);
                s.set_im_n(0);
                s.set_im_ack_files(false);
            });
        }
        self.set_step(step - 1);
        self.redraw_import();
    }

    // ---- the queue of plans -----------------------------------------------------------------------

    fn begin_queue(self: &Arc<Self>) {
        let m = {
            let mut st = self.lock();
            let queue: Vec<usize> = (0..st.im.picked.len())
                .filter(|i| {
                    st.im.picked[*i] && st.im.target.get(*i).copied().flatten().is_some()
                })
                .collect();
            st.im.queue = queue;
            st.im.pos = 0;
            st.im.done.clear();
            st.im.queue.len()
        };
        self.with_ui(|ui| {
            let s = ui.global::<SetupStore>();
            s.set_im_m(i32::try_from(m).unwrap_or(i32::MAX));
            s.set_im_n(1);
            s.set_im_queue(QueuePhase::Idle);
            s.set_im_done(cs::done_rows(&[]));
            s.set_im_ack_files(false);
        });
        if self.writable() {
            self.plan_current();
        }
    }

    fn plan_current(self: &Arc<Self>) {
        let Some(write) = self.write.clone() else {
            self.refuse(&err(
                "AMS-SVC-010",
                "This information is not available.",
                "No file was read or changed.",
                "Nothing to do. The rest of the page still works.",
            ));
            return;
        };
        let (request, seq, n, m, title) = {
            let mut st = self.lock();
            st.im.seq += 1;
            let seq = st.im.seq;
            let Some(&si) = st.im.queue.get(st.im.pos) else {
                return;
            };
            let Some(view) = st.im.view.as_ref() else {
                return;
            };
            let Some(sv) = view.servers.get(si) else {
                return;
            };
            let Some(tgt) = st
                .im
                .target
                .get(si)
                .copied()
                .flatten()
                .and_then(|t| view.targets.get(t))
            else {
                return;
            };
            let choice = conflict_choice(
                st.im.conflict.get(si).copied().unwrap_or(0),
                sv.name.as_str(),
            );
            let title = format!("{} to {}", sv.name.as_str(), tgt.name.as_str());
            (
                WritePlanRequest::AddFromSetup {
                    read: view.read,
                    servers: vec![SetupPick {
                        index: sv.index,
                        on_conflict: choice,
                    }],
                    to: tgt.client,
                },
                seq,
                st.im.pos + 1,
                st.im.queue.len(),
                title,
            )
        };
        self.with_ui(|ui| {
            let s = ui.global::<SetupStore>();
            s.set_im_n(i32::try_from(n).unwrap_or(i32::MAX));
            s.set_im_m(i32::try_from(m).unwrap_or(i32::MAX));
            s.set_im_plan_title(title.clone().into());
            s.set_im_queue(QueuePhase::Planning);
            s.set_im_ack_files(false);
            s.set_im_live(format!("Building plan {n} of {m}. Nothing is written.").into());
        });
        self.spawn(
            move || write.create_plan(request),
            move |me, r| me.on_plan(seq, r),
        );
    }

    fn on_plan(self: &Arc<Self>, seq: u64, r: Result<PlanReview, ServiceError>) {
        if self.lock().im.seq != seq {
            // the sheet moved on: a plan that nobody will review is dropped
            if let (Ok(rv), Some(w)) = (&r, self.write.clone()) {
                let plan = rv.plan;
                self.spawn(move || w.cancel_plan(plan), |_, _| {});
            }
            return;
        }
        match r {
            Ok(review) => {
                let acked = vec![false; review.warnings.len()];
                let pending = review
                    .warnings
                    .iter()
                    .filter(|w| cw::needs_ack(w))
                    .count();
                let summary = format!(
                    "{} field change(s) in {} file(s).",
                    review.changes.len(),
                    review.targets.len()
                );
                {
                    let mut st = self.lock();
                    st.im.acked = acked.clone();
                    st.im.review = Some(review.clone());
                }
                self.with_ui(|ui| {
                    let s = ui.global::<SetupStore>();
                    s.set_im_rv_operation(review.operation.as_str().into());
                    s.set_im_rv_compat(cw::compat_word(review.compat).into());
                    s.set_im_rv_summary(summary.into());
                    s.set_im_rv_warnings(cw::warn_rows(&review.warnings, &acked));
                    s.set_im_rv_targets(cw::target_rows(&review.targets));
                    s.set_im_rv_changes(cw::change_rows(&review.changes));
                    s.set_im_rv_snapshot(
                        format!(
                            "{} {} About {} of {} allowed in all.",
                            review.snapshot.location.as_str(),
                            review.snapshot.wording.as_str(),
                            cw::human_bytes(review.snapshot.bytes),
                            cw::human_bytes(review.snapshot.cap_bytes)
                        )
                        .into(),
                    );
                    s.set_im_rv_rollback(review.rollback.as_str().into());
                    s.set_im_rv_reload(review.reload.as_str().into());
                    s.set_im_ack_pending(i32::try_from(pending).unwrap_or(i32::MAX));
                    s.set_im_ack_files(false);
                    s.set_im_queue(QueuePhase::Review);
                });
            }
            Err(e) => self.refuse(&e),
        }
    }

    /// The queue stops here: the plans before stay applied, the rest is not planned.
    fn refuse(self: &Arc<Self>, e: &UserFacingError) {
        {
            let mut st = self.lock();
            st.im.review = None;
            st.im.applying = false;
        }
        self.with_ui(|ui| {
            let s = ui.global::<SetupStore>();
            s.set_im_plan_error(cv::error_info(e));
            s.set_im_queue(QueuePhase::Refused);
            s.set_im_live(
                format!("Plan refused ({}). Nothing was written for it.", e.code).into(),
            );
        });
    }

    fn toggle_ack(self: &Arc<Self>, i: i32) {
        let Ok(i) = usize::try_from(i) else { return };
        let (review, acked) = {
            let mut st = self.lock();
            let Some(a) = st.im.acked.get_mut(i) else {
                return;
            };
            *a = !*a;
            (st.im.review.clone(), st.im.acked.clone())
        };
        let Some(review) = review else { return };
        let pending = review
            .warnings
            .iter()
            .zip(&acked)
            .filter(|(w, a)| cw::needs_ack(w) && !**a)
            .count();
        self.with_ui(|ui| {
            let s = ui.global::<SetupStore>();
            s.set_im_rv_warnings(cw::warn_rows(&review.warnings, &acked));
            s.set_im_ack_pending(i32::try_from(pending).unwrap_or(i32::MAX));
        });
    }

    fn apply(self: &Arc<Self>) {
        if !self.writable() {
            return;
        }
        let ready = self.read_ui(|ui| {
            let s = ui.global::<SetupStore>();
            s.get_im_queue() == QueuePhase::Review
                && s.get_im_ack_pending() == 0
                && s.get_im_ack_files()
        });
        if !ready {
            return;
        }
        let Some(write) = self.write.clone() else { return };
        let (plan, token, kinds, seq) = {
            let mut st = self.lock();
            if st.im.applying {
                return;
            }
            let Some(review) = st.im.review.as_ref() else {
                return;
            };
            let kinds: Vec<WarningKind> = review
                .warnings
                .iter()
                .zip(&st.im.acked)
                .filter(|(_, a)| **a)
                .map(|(w, _)| w.kind)
                .collect();
            let (plan, token) = (review.plan, review.confirm_token);
            st.im.applying = true;
            st.im.seq += 1;
            (plan, token, kinds, st.im.seq)
        };
        self.with_ui(|ui| {
            let s = ui.global::<SetupStore>();
            s.set_im_queue(QueuePhase::Applying);
            s.set_im_live("Applying the plan. Do not close the app.".into());
        });
        let cancel = CancelToken::default();
        self.spawn(
            move || {
                write.confirm(plan, token, &kinds)?;
                write.apply(plan, &cancel, &mut |_| {})
            },
            move |me, r| me.on_applied(seq, r),
        );
    }

    fn on_applied(
        self: &Arc<Self>,
        seq: u64,
        r: Result<ams_view::ApplyOutcome, ServiceError>,
    ) {
        if self.lock().im.seq != seq {
            return;
        }
        let o = match r {
            Ok(o) => o,
            Err(e) => {
                self.refuse(&e);
                return;
            }
        };
        let applied = matches!(
            o.result,
            ApplyResultView::Applied | ApplyResultView::NoChange
        );
        if !applied {
            self.refuse(&err(
                "AMS-ENG-016",
                "The write did not complete",
                "The snapshot was put back. Nothing was left half written.",
                "Review the Activity list, then plan this server again.",
            ));
            return;
        }
        let (finished, secrets, done) = {
            let mut st = self.lock();
            st.im.applying = false;
            st.im.review = None;
            let si = st.im.queue.get(st.im.pos).copied();
            let (name, to) = match (&st.im.view, si) {
                (Some(v), Some(si)) => {
                    let n = v
                        .servers
                        .get(si)
                        .map(|s| s.name.as_str().to_owned())
                        .unwrap_or_default();
                    let t = st
                        .im
                        .target
                        .get(si)
                        .copied()
                        .flatten()
                        .and_then(|t| v.targets.get(t))
                        .map(|t| t.name.as_str().to_owned())
                        .unwrap_or_default();
                    (n, t)
                }
                _ => (String::new(), String::new()),
            };
            let no_change = o.result == ApplyResultView::NoChange;
            let text = if no_change {
                format!("{name} on {to}, no change (nothing to write)")
            } else {
                format!("{name} added to {to}")
            };
            st.im.done.push((o.operation, text, !no_change));
            st.im.pos += 1;
            let finished = st.im.pos >= st.im.queue.len();
            let mut secrets: Vec<String> = Vec::new();
            if finished && let Some(v) = &st.im.view {
                for si in &st.im.queue {
                    if let Some(sv) = v.servers.get(*si) {
                        for n in &sv.secret_names {
                            let n = n.as_str().to_owned();
                            if !secrets.contains(&n) {
                                secrets.push(n);
                            }
                        }
                    }
                }
            }
            (finished, secrets, st.im.done.clone())
        };
        self.with_ui(|ui| {
            let s = ui.global::<SetupStore>();
            s.set_im_done(cs::done_rows(&done));
            s.set_im_live(format!("Plan {} applied and verified.", done.len()).into());
            if finished {
                s.set_im_secrets_needed(cs::names(&secrets));
                s.set_im_queue(QueuePhase::Done);
            }
        });
        if !finished {
            self.plan_current();
        }
    }

    fn restore(self: &Arc<Self>, i: i32) {
        let Ok(i) = usize::try_from(i) else { return };
        let Some((op, text, can)) = self.lock().im.done.get(i).cloned() else {
            return;
        };
        if !can || !self.writable() {
            return;
        }
        let Some(writes) = self.writes.clone() else { return };
        self.import_closed();
        self.with_ui(|ui| ui.global::<Nav>().invoke_close_sheet());
        writes.restore_operation(op, text);
    }
}

/// A read with no server, to draw the empty lists.
fn empty_view() -> SetupImportView {
    SetupImportView {
        read: ams_view::SetupReadId(0),
        format: 0,
        tool_version: SafeText::from_catalogue(""),
        sha256: SafeText::from_catalogue(""),
        servers: Vec::new(),
        targets: Vec::new(),
    }
}
