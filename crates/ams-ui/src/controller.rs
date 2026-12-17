//! The controller connects the screens to the service. It turns `Actions` callbacks into service
//! calls that run through a [`Runner`] (a worker thread in the product, inline in tests), and writes
//! each reply into `Store` on the UI thread. It never blocks the UI thread and holds no data that is
//! not already redacted view data.

use crate::convert as cv;
use crate::generated::{Actions, AppWindow, Nav, PageState, Route, Store, Tokens};
use ams_service_api::{CancelToken, Service, ServiceError};
use ams_view::{
    AboutView, ArtifactKind, ClientId, ClientsView, CoverageView, Freshness, InventoryNode,
    InventoryQuery, InventoryTree, ItemDetail, ItemKey, Mode, NodeKind, RawView, SettingsView,
    Theme, UpdateCheck,
};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel, Weak};
use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard};

/// The result of one service call, carried from the worker back to the UI thread.
pub(crate) enum Reply {
    Clients(Result<ClientsView, ServiceError>),
    Scan(u64, Result<ClientsView, ServiceError>),
    Inventory(u64, Result<InventoryTree, ServiceError>),
    Detail(Result<ItemDetail, ServiceError>),
    Raw(Result<RawView, ServiceError>),
    Coverage(u64, Result<CoverageView, ServiceError>),
    Settings(Result<SettingsView, ServiceError>),
    FolderAdded(Result<SettingsView, ServiceError>),
    About(AboutView),
    Update(u64, Result<UpdateCheck, ServiceError>),
    ReleaseOpened(Result<(), ServiceError>),
    /// A step of the write flow that runs on the UI thread once its service call is done (see `writectl`).
    Ui(Box<dyn FnOnce() + Send>),
}

type Work = Box<dyn FnOnce() -> Reply + Send>;
type Done = Box<dyn FnOnce(Reply) + Send>;

/// Runs `work` away from the UI thread and hands its reply to `done` on the UI thread.
pub(crate) trait Runner: Send + Sync {
    fn submit(&self, work: Work, done: Done);
}

/// The product runner: one short-lived thread per call, the reply returns through the event loop.
pub(crate) struct ThreadRunner;

impl Runner for ThreadRunner {
    fn submit(&self, work: Work, done: Done) {
        let spawned = std::thread::Builder::new()
            .name("ams-service-call".into())
            .spawn(move || {
                let reply = work();
                // The loop is gone when the window closed first; the reply is then not needed.
                let _ = slint::invoke_from_event_loop(move || done(reply));
            });
        drop(spawned);
    }
}

#[derive(Default)]
struct State {
    scan_epoch: u64,
    scan_cancel: Option<CancelToken>,
    last_clients: Option<ClientsView>,
    inv_seq: u64,
    nodes: Vec<InventoryNode>,
    expanded: HashSet<ItemKey>,
    seen: HashSet<ItemKey>,
    visible: Vec<usize>,
    detail_key: Option<ItemKey>,
    pending_detail: Option<ItemKey>,
    cov_seq: u64,
    cov_keys: Vec<ItemKey>,
    folder_ids: Vec<ItemKey>,
    update_epoch: u64,
    update_cancel: Option<CancelToken>,
    /// The scan that is running was asked for by a change of the files (a skill apply): the inventory
    /// is read again when it ends, so it agrees with the Installed list.
    reload_inventory: bool,
}

pub(crate) struct Controller {
    ui: Weak<AppWindow>,
    service: Arc<dyn Service>,
    runner: Arc<dyn Runner>,
    state: Mutex<State>,
}

fn kind_of(i: i32) -> ArtifactKind {
    match i {
        1 => ArtifactKind::Skill,
        2 => ArtifactKind::Instruction,
        _ => ArtifactKind::Mcp,
    }
}

fn client_of(i: i32) -> Option<ClientId> {
    usize::try_from(i)
        .ok()
        .and_then(|n| n.checked_sub(1))
        .and_then(|n| ClientId::ALL.get(n).copied())
}

impl Controller {
    /// Wires every `Actions` callback of `ui` to a new controller and starts the first loads.
    pub(crate) fn install(
        ui: &AppWindow,
        service: Arc<dyn Service>,
        runner: Arc<dyn Runner>,
    ) -> Arc<Controller> {
        let c = Arc::new(Controller {
            ui: ui.as_weak(),
            service,
            runner,
            state: Mutex::new(State::default()),
        });
        let a = ui.global::<Actions>();
        let k = || Arc::clone(&c);
        a.on_scan({
            let c = k();
            move || c.scan()
        });
        a.on_cancel_scan({
            let c = k();
            move || c.cancel_scan()
        });
        a.on_reload_overview({
            let c = k();
            move || c.load_overview()
        });
        a.on_reload_inventory({
            let c = k();
            move || c.load_inventory()
        });
        a.on_reload_coverage({
            let c = k();
            move || c.load_coverage()
        });
        a.on_reload_settings({
            let c = k();
            move || c.load_settings()
        });
        a.on_inventory_kind_changed({
            let c = k();
            move |_kind| c.load_inventory()
        });
        a.on_inventory_filter_changed({
            let c = k();
            move |_text, _client| c.load_inventory()
        });
        a.on_toggle_node({
            let c = k();
            move |i| c.toggle_node(i)
        });
        a.on_open_node({
            let c = k();
            move |i| c.open_node(i)
        });
        a.on_open_raw({
            let c = k();
            move || c.open_raw()
        });
        a.on_coverage_kind_changed({
            let c = k();
            move |_kind| c.load_coverage()
        });
        a.on_open_cell({
            let c = k();
            move |row, _col| c.open_cell(row)
        });
        a.on_set_mode({
            let c = k();
            move |i| c.set_mode(i)
        });
        a.on_set_theme({
            let c = k();
            move |i| c.set_theme(i)
        });
        a.on_add_folder({
            let c = k();
            move |path| c.add_folder(path.as_str())
        });
        a.on_remove_folder({
            let c = k();
            move |i| c.remove_folder(i)
        });
        a.on_check_updates({
            let c = k();
            move || c.check_updates()
        });
        a.on_cancel_update({
            let c = k();
            move || c.cancel_update()
        });
        a.on_open_release_page({
            let c = k();
            move || c.open_release_page()
        });
        a.on_navigated({
            let c = k();
            move |route| c.navigated(route)
        });
        c.load_overview();
        c.load_settings();
        c.submit(Box::new({
            let svc = Arc::clone(&c.service);
            move || Reply::About(svc.about())
        }));
        c
    }

    /// The item whose detail is open, if any (the write flow plans changes for it).
    pub(crate) fn detail_key(&self) -> Option<ItemKey> {
        self.lock().detail_key
    }

    /// The read service, for the one read the write flow needs (the raw text of a source).
    pub(crate) fn service(&self) -> Arc<dyn Service> {
        Arc::clone(&self.service)
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(crate) fn submit(self: &Arc<Self>, work: Work) {
        let me = Arc::clone(self);
        self.runner
            .submit(work, Box::new(move |reply| me.apply(reply)));
    }

    fn with_ui(&self, f: impl FnOnce(&AppWindow)) {
        if let Some(ui) = self.ui.upgrade() {
            f(&ui);
        }
    }

    // ---- requests ---------------------------------------------------------------------------

    fn load_overview(self: &Arc<Self>) {
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            if store.get_overview_state() != PageState::Ready {
                store.set_overview_state(PageState::Loading);
            }
        });
        let svc = Arc::clone(&self.service);
        self.submit(Box::new(move || Reply::Clients(svc.clients())));
    }

    /// Scans again after a change that AMS made to a client folder, and reads the inventory again when
    /// the scan ends.
    pub(crate) fn rescan_after_change(self: &Arc<Self>) {
        self.lock().reload_inventory = true;
        self.scan();
    }

    fn scan(self: &Arc<Self>) {
        let (epoch, token) = {
            let mut st = self.lock();
            if st.scan_cancel.is_some() {
                return;
            }
            st.scan_epoch += 1;
            let token = CancelToken::default();
            st.scan_cancel = Some(token.clone());
            (st.scan_epoch, token)
        };
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            store.set_scan_progress(-1.0);
            store.set_busy_text("Scanning the known global locations".into());
            store.set_overview_state(PageState::Busy);
        });
        let svc = Arc::clone(&self.service);
        self.submit(Box::new(move || Reply::Scan(epoch, svc.scan(&token))));
    }

    fn cancel_scan(self: &Arc<Self>) {
        let last = {
            let mut st = self.lock();
            if let Some(t) = st.scan_cancel.take() {
                t.cancel();
            }
            st.scan_epoch += 1; // a late reply of the cancelled scan is ignored
            st.last_clients.clone()
        };
        match last {
            Some(view) => self.show_clients(&view),
            None => self.with_ui(|ui| ui.global::<Store>().set_overview_state(PageState::Ready)),
        }
    }

    fn load_inventory(self: &Arc<Self>) {
        let (seq, kind, query) = {
            let mut st = self.lock();
            st.inv_seq += 1;
            let seq = st.inv_seq;
            drop(st);
            let (kind, query) = self.read_ui(|ui| {
                let store = ui.global::<Store>();
                if store.get_inventory_state() != PageState::Ready {
                    store.set_inventory_state(PageState::Loading);
                }
                (
                    kind_of(store.get_inv_kind()),
                    InventoryQuery {
                        text: store.get_inv_filter().to_string(),
                        client: client_of(store.get_inv_client()),
                    },
                )
            });
            (seq, kind, query)
        };
        let svc = Arc::clone(&self.service);
        self.submit(Box::new(move || {
            Reply::Inventory(seq, svc.inventory(kind, &query))
        }));
    }

    fn read_ui<T: Default>(&self, f: impl FnOnce(&AppWindow) -> T) -> T {
        self.ui.upgrade().map(|ui| f(&ui)).unwrap_or_default()
    }

    fn load_coverage(self: &Arc<Self>) {
        let seq = {
            let mut st = self.lock();
            st.cov_seq += 1;
            st.cov_seq
        };
        let kind = self.read_ui(|ui| {
            let store = ui.global::<Store>();
            if store.get_coverage_state() != PageState::Ready {
                store.set_coverage_state(PageState::Loading);
            }
            store.get_coverage_kind()
        });
        let svc = Arc::clone(&self.service);
        self.submit(Box::new(move || {
            Reply::Coverage(seq, svc.coverage(kind_of(kind)))
        }));
    }

    fn load_settings(self: &Arc<Self>) {
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            if store.get_settings_state() != PageState::Ready {
                store.set_settings_state(PageState::Loading);
            }
        });
        let svc = Arc::clone(&self.service);
        self.submit(Box::new(move || Reply::Settings(svc.settings())));
    }

    fn navigated(self: &Arc<Self>, route: Route) {
        match route {
            Route::Inventory => self.load_inventory(),
            Route::Coverage => self.load_coverage(),
            Route::Settings => self.load_settings(),
            // the write routes load through `writectl` and Skills through `skillsctl`, which read the same navigation
            Route::Overview
            | Route::Clients
            | Route::Raw
            | Route::Compare
            | Route::Plan
            | Route::Activity
            | Route::Restore
            | Route::RawConfig
            | Route::Skills => {}
        }
    }

    fn toggle_node(self: &Arc<Self>, visible_index: i32) {
        {
            let mut st = self.lock();
            let Some(&node_ix) = usize::try_from(visible_index)
                .ok()
                .and_then(|i| st.visible.get(i))
            else {
                return;
            };
            let key = st.nodes[node_ix].key;
            if !st.expanded.remove(&key) {
                st.expanded.insert(key);
            }
        }
        self.show_inventory();
    }

    fn open_node(self: &Arc<Self>, visible_index: i32) {
        let target = {
            let st = self.lock();
            usize::try_from(visible_index)
                .ok()
                .and_then(|i| st.visible.get(i))
                .map(|&ix| (st.nodes[ix].key, st.nodes[ix].kind))
        };
        match target {
            Some((_, NodeKind::Group)) => self.toggle_node(visible_index),
            Some((key, _)) => self.request_detail(key),
            None => {}
        }
    }

    /// Opens the detail of one item by its key, as a click on its inventory row does.
    #[cfg(any(test, feature = "headless"))]
    pub(crate) fn open_detail(self: &Arc<Self>, key: ItemKey) {
        self.request_detail(key);
    }

    fn request_detail(self: &Arc<Self>, key: ItemKey) {
        self.lock().detail_key = Some(key);
        let svc = Arc::clone(&self.service);
        self.submit(Box::new(move || Reply::Detail(svc.detail(key))));
    }

    fn open_raw(self: &Arc<Self>) {
        let Some(key) = self.lock().detail_key else {
            return;
        };
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            store.set_raw_state(PageState::Loading);
            ui.global::<Nav>().set_route(Route::Raw);
        });
        let svc = Arc::clone(&self.service);
        self.submit(Box::new(move || Reply::Raw(svc.raw(key))));
    }

    /// A coverage cell opens the structured detail of its row (read only; Coverage never changes a file).
    fn open_cell(self: &Arc<Self>, row: i32) {
        let key = {
            let st = self.lock();
            usize::try_from(row)
                .ok()
                .and_then(|r| st.cov_keys.get(r).copied())
        };
        let Some(key) = key else { return };
        self.lock().pending_detail = Some(key);
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            store.set_inv_kind(store.get_coverage_kind());
            store.set_inv_filter(SharedString::default());
            store.set_inv_client(0);
            ui.global::<Nav>().set_route(Route::Inventory);
        });
        self.load_inventory();
    }

    fn set_mode(self: &Arc<Self>, idx: i32) {
        let mode = if idx == 1 {
            Mode::Standard
        } else {
            Mode::ReadOnly
        };
        let svc = Arc::clone(&self.service);
        self.submit(Box::new(move || Reply::Settings(svc.set_mode(mode))));
    }

    fn set_theme(self: &Arc<Self>, idx: i32) {
        let theme = match idx {
            1 => Theme::Light,
            2 => Theme::Dark,
            _ => Theme::System,
        };
        let svc = Arc::clone(&self.service);
        self.submit(Box::new(move || Reply::Settings(svc.set_theme(theme))));
    }

    fn add_folder(self: &Arc<Self>, input: &str) {
        let input = input.to_owned();
        let svc = Arc::clone(&self.service);
        self.submit(Box::new(move || {
            Reply::FolderAdded(svc.add_custom_folder(&input))
        }));
    }

    fn remove_folder(self: &Arc<Self>, idx: i32) {
        let id = usize::try_from(idx)
            .ok()
            .and_then(|i| self.lock().folder_ids.get(i).copied());
        let Some(id) = id else { return };
        let svc = Arc::clone(&self.service);
        self.submit(Box::new(move || {
            Reply::Settings(svc.remove_custom_folder(id))
        }));
    }

    fn check_updates(self: &Arc<Self>) {
        let (epoch, token) = {
            let mut st = self.lock();
            if st.update_cancel.is_some() {
                return;
            }
            st.update_epoch += 1;
            let token = CancelToken::default();
            st.update_cancel = Some(token.clone());
            (st.update_epoch, token)
        };
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            store.set_update_state(1);
            store.set_update_text("Checking for a newer version...".into());
        });
        let svc = Arc::clone(&self.service);
        self.submit(Box::new(move || {
            Reply::Update(epoch, svc.check_for_updates(&token))
        }));
    }

    fn cancel_update(self: &Arc<Self>) {
        {
            let mut st = self.lock();
            if let Some(t) = st.update_cancel.take() {
                t.cancel();
            }
            st.update_epoch += 1;
        }
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            store.set_update_state(0);
            store.set_update_text("Check cancelled. Nothing was changed.".into());
        });
    }

    fn open_release_page(self: &Arc<Self>) {
        let svc = Arc::clone(&self.service);
        self.submit(Box::new(move || {
            Reply::ReleaseOpened(svc.open_release_page())
        }));
    }

    // ---- replies (UI thread) --------------------------------------------------------------------

    fn apply(self: &Arc<Self>, reply: Reply) {
        match reply {
            Reply::Clients(r) => self.on_clients(r),
            Reply::Scan(epoch, r) => {
                {
                    let mut st = self.lock();
                    if st.scan_epoch != epoch {
                        return;
                    }
                    st.scan_cancel = None;
                }
                self.on_clients(r);
                let reload = std::mem::take(&mut self.lock().reload_inventory);
                if reload {
                    self.load_inventory();
                }
            }
            Reply::Inventory(seq, r) => {
                if self.lock().inv_seq == seq {
                    self.on_inventory(r);
                }
            }
            Reply::Detail(r) => self.on_detail(r),
            Reply::Raw(r) => self.on_raw(r),
            Reply::Coverage(seq, r) => {
                if self.lock().cov_seq == seq {
                    self.on_coverage(r);
                }
            }
            Reply::Settings(r) => match r {
                Ok(view) => self.show_settings(&view, None),
                Err(e) => self.with_ui(|ui| {
                    let store = ui.global::<Store>();
                    store.set_settings_error(cv::error_info(&e));
                    store.set_settings_state(PageState::Error);
                }),
            },
            Reply::FolderAdded(r) => match r {
                Ok(view) => self.show_settings(&view, Some("Folder added.".into())),
                Err(e) => self.with_ui(|ui| {
                    let msg = format!("{} {}", e.what_failed.as_str(), e.next_action.as_str());
                    ui.global::<Store>().set_folder_message(msg.into());
                }),
            },
            Reply::About(a) => self.show_about(&a),
            Reply::Update(epoch, r) => {
                {
                    let mut st = self.lock();
                    if st.update_epoch != epoch {
                        return;
                    }
                    st.update_cancel = None;
                }
                self.on_update(r);
            }
            Reply::ReleaseOpened(r) => {
                if let Err(e) = r {
                    self.show_update_error(&e);
                }
            }
            Reply::Ui(step) => step(),
        }
    }

    fn on_clients(self: &Arc<Self>, r: Result<ClientsView, ServiceError>) {
        match r {
            Ok(view) => {
                self.show_clients(&view);
                self.lock().last_clients = Some(view);
            }
            Err(e) => self.with_ui(|ui| {
                let store = ui.global::<Store>();
                store.set_overview_error(cv::error_info(&e));
                store.set_overview_state(PageState::Error);
            }),
        }
    }

    fn show_clients(&self, view: &ClientsView) {
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            store.set_clients(cv::client_rows(view));
            store.set_locations(cv::text_model(&view.locations));
            store.set_diagnostics(cv::diagnostics_of(view));
            store.set_scanned(view.scanned);
            let (ready, warning, none) = view.health_counts();
            store.set_scan_summary(
                format!("{ready} surfaces readable, {warning} with a warning, {none} not detected. Diagnostics carry no file content.").into(),
            );
            store.set_health_text(cv::health_text(view).into());
            let nothing = view.scanned && view.clients.iter().all(|c| c.detection == ams_view::Detection::NotDetected);
            store.set_overview_state(if view.freshness == Freshness::Stale {
                PageState::Stale
            } else if nothing {
                PageState::Empty
            } else {
                PageState::Ready
            });
        });
    }

    fn on_inventory(self: &Arc<Self>, r: Result<InventoryTree, ServiceError>) {
        match r {
            Ok(tree) => {
                {
                    let mut st = self.lock();
                    for n in &tree.nodes {
                        if st.seen.insert(n.key) && n.expanded {
                            st.expanded.insert(n.key);
                        }
                    }
                    st.nodes = tree.nodes.clone();
                }
                self.show_inventory();
                self.with_ui(|ui| {
                    let store = ui.global::<Store>();
                    let state = if tree.nodes.is_empty() {
                        PageState::Empty
                    } else if tree.freshness == Freshness::Stale {
                        PageState::Stale
                    } else {
                        PageState::Ready
                    };
                    store.set_inventory_state(state);
                });
                let pending = self.lock().pending_detail.take();
                if let Some(key) = pending {
                    let position = {
                        let st = self.lock();
                        st.visible.iter().position(|&ix| st.nodes[ix].key == key)
                    };
                    if let Some(p) = position {
                        self.with_ui(|ui| {
                            ui.global::<Store>()
                                .set_inv_cur(i32::try_from(p).unwrap_or(0))
                        });
                    }
                    self.request_detail(key);
                }
            }
            Err(e) => self.with_ui(|ui| {
                let store = ui.global::<Store>();
                store.set_inventory_error(cv::error_info(&e));
                store.set_inventory_state(PageState::Error);
            }),
        }
    }

    /// Rebuilds the visible rows from all nodes and the expanded set.
    fn show_inventory(&self) {
        let rows = {
            let mut st = self.lock();
            let mut visible = Vec::new();
            let mut hide_below: Option<u8> = None;
            for (i, n) in st.nodes.iter().enumerate() {
                if let Some(d) = hide_below {
                    if n.depth > d {
                        continue;
                    }
                    hide_below = None;
                }
                visible.push(i);
                if n.expandable && !st.expanded.contains(&n.key) {
                    hide_below = Some(n.depth);
                }
            }
            let rows: Vec<_> = visible
                .iter()
                .map(|&i| cv::inv_node(&st.nodes[i], st.expanded.contains(&st.nodes[i].key)))
                .collect();
            st.visible = visible;
            rows
        };
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            let cur = store.get_inv_cur();
            store.set_inv_nodes(ModelRc::new(VecModel::from(rows)));
            let n = i32::try_from(store.get_inv_nodes().row_count()).unwrap_or(0);
            if cur >= n {
                store.set_inv_cur(0.max(n - 1));
            }
        });
    }

    fn on_detail(&self, r: Result<ItemDetail, ServiceError>) {
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            match r {
                Ok(d) => {
                    store.set_detail_title(d.title.as_str().into());
                    store.set_detail_has_state(d.state.is_some());
                    if let Some(s) = d.state {
                        store.set_detail_state(cv::cell_state(s));
                    }
                    store.set_detail_fields(cv::detail_fields(&d));
                    store.set_detail_creds(cv::credential_rows(&d));
                    store.set_detail_diagnostics(cv::detail_diagnostics(&d));
                    store.set_detail_notices(cv::detail_notices(&d));
                    store.set_detail_has_raw(d.has_raw);
                    store.set_detail_shown(true);
                }
                Err(e) => {
                    store.set_inventory_error(cv::error_info(&e));
                    store.set_inventory_state(PageState::Error);
                }
            }
        });
    }

    fn on_raw(&self, r: Result<RawView, ServiceError>) {
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            match r {
                Ok(raw) => {
                    store.set_raw_title(raw.title.as_str().into());
                    store.set_raw_source(raw.source_path.as_str().into());
                    store.set_raw_text(raw.text.as_str().into());
                    store.set_raw_count(
                        format!(
                            "{} lines, adapter confidence {}",
                            raw.line_count,
                            raw.confidence.label()
                        )
                        .into(),
                    );
                    store.set_raw_note(if raw.truncated {
                        "The source is longer than the read limit, so only its start is shown."
                            .into()
                    } else {
                        SharedString::default()
                    });
                    store.set_raw_state(PageState::Ready);
                }
                Err(e) => {
                    store.set_raw_error(cv::error_info(&e));
                    store.set_raw_state(PageState::Error);
                }
            }
        });
    }

    fn on_coverage(&self, r: Result<CoverageView, ServiceError>) {
        match r {
            Ok(view) => {
                self.lock().cov_keys = view.rows.iter().map(|r| r.key).collect();
                self.with_ui(|ui| {
                    let store = ui.global::<Store>();
                    store.set_columns(slint::ModelRc::new(slint::VecModel::from(
                        cv::column_names(&view),
                    )));
                    store.set_col_states(slint::ModelRc::new(slint::VecModel::from(
                        cv::column_states(&view),
                    )));
                    store.set_cov_footnote(view.footnote.as_str().into());
                    store.set_coverage_rows(cv::coverage_rows(&view));
                    store.set_coverage_state(if view.rows.is_empty() {
                        PageState::Empty
                    } else if view.freshness == Freshness::Stale {
                        PageState::Stale
                    } else {
                        PageState::Ready
                    });
                });
            }
            Err(e) => self.with_ui(|ui| {
                let store = ui.global::<Store>();
                store.set_coverage_error(cv::error_info(&e));
                store.set_coverage_state(PageState::Error);
            }),
        }
    }

    fn show_settings(&self, view: &SettingsView, message: Option<SharedString>) {
        self.lock().folder_ids = view.custom_folders.iter().map(|f| f.id).collect();
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            store.set_mode_idx(if view.mode == Mode::Standard { 1 } else { 0 });
            ui.global::<Nav>()
                .set_read_only(view.mode == Mode::ReadOnly);
            let (theme_idx, scheme) = match view.theme {
                Theme::System => (0, 0),
                Theme::Light => (1, 1),
                Theme::Dark => (2, 2),
            };
            store.set_theme_idx(theme_idx);
            ui.global::<Tokens>().set_scheme_override(scheme);
            ui.invoke_apply_scheme();
            store.set_folders(cv::folder_rows(view));
            store.set_folder_message(message.unwrap_or_default());
            store.set_settings_state(PageState::Ready);
        });
    }

    fn show_about(&self, a: &AboutView) {
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            store.set_about_version(a.version.as_str().into());
            store.set_about_licence(a.licence.as_str().into());
            store.set_about_notices(cv::text_model(&a.notices));
        });
    }

    fn on_update(&self, r: Result<UpdateCheck, ServiceError>) {
        match r {
            Ok(result) => self.with_ui(|ui| {
                let store = ui.global::<Store>();
                let (state, text) = match &result {
                    UpdateCheck::UpToDate { running } => (
                        2,
                        format!("AMS is up to date. Running version {}.", running.as_str()),
                    ),
                    UpdateCheck::Available {
                        latest,
                        release_url,
                    } => {
                        store.set_update_url(release_url.as_str().into());
                        (3, format!("Version {} is available.", latest.as_str()))
                    }
                    UpdateCheck::NewerBuild { running, latest } => (
                        4,
                        format!(
                            "This build ({}) is newer than the latest release ({}).",
                            running.as_str(),
                            latest.as_str()
                        ),
                    ),
                    UpdateCheck::NoRelease => (5, "No release found.".to_owned()),
                };
                store.set_update_state(state);
                store.set_update_text(text.into());
            }),
            Err(e) => self.show_update_error(&e),
        }
    }

    fn show_update_error(&self, e: &ServiceError) {
        self.with_ui(|ui| {
            let store = ui.global::<Store>();
            store.set_update_error(cv::error_info(e));
            store.set_update_state(6);
        });
    }
}
