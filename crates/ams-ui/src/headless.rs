//! Headless driver of the whole window for integration tests (feature `headless`). It builds the
//! real `AppWindow` and the real controller on the Slint testing backend with the software
//! renderer, runs every service call inline and reads the screens back through the accessibility
//! tree. No window is created, no operating-system input is sent and nothing takes the foreground.
//!
//! It exists so a test in another crate can run the real service against the real screens and
//! look at every string a screen reader or a pixel could show.
#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)] // test support

use std::cell::Cell;
use std::ops::ControlFlow;
use std::sync::Arc;
use std::time::Duration;

use crate::controller::{Controller, Reply, Runner};
use crate::generated::{
    Actions, Nav, Route, SetupActions, SetupStore, SheetKind, SkillsActions, SkillsStore, Store,
};
use crate::setupctl::SetupController;
use crate::skillsctl::SkillsController;
use crate::writectl::WriteController;
use crate::{AppWindow, Appearance, apply_appearance};
use ams_service_api::{Service, SetupService, SkillsService, WriteService};
use ams_view::ArtifactKind;
use i_slint_backend_testing::{ElementHandle, ElementRoot, TestingBackend, TestingBackendOptions};
use slint::ComponentHandle;
use slint::platform::WindowEvent;

thread_local! { static INIT: Cell<bool> = const { Cell::new(false) }; }

fn init() {
    INIT.with(|done| {
        if !done.get() {
            done.set(true);
            let platform = TestingBackend::new(TestingBackendOptions {
                mock_time: true,
                threading: false,
                renderer_name: Some("software".into()),
            });
            slint::platform::set_platform(Box::new(platform))
                .expect("the testing platform is installed once per thread");
        }
    });
}

fn settle() {
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(600));
    slint::platform::update_timers_and_animations();
}

/// Runs a service call on the calling thread, so one `settle` completes a load.
struct InlineRunner;

impl Runner for InlineRunner {
    fn submit(&self, work: Box<dyn FnOnce() -> Reply + Send>, done: Box<dyn FnOnce(Reply) + Send>) {
        done(work());
    }
}

/// The screens a test can open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Overview,
    Clients,
    Inventory,
    Coverage,
    Compare,
    Plan,
    Activity,
    Skills,
    Settings,
}

/// The real window on the testing backend.
pub struct Headless {
    ui: AppWindow,
    _controller: Arc<Controller>,
    _writes: Option<Arc<WriteController>>,
    _skills: Option<Arc<SkillsController>>,
    _setup: Option<Arc<SetupController>>,
}

impl Drop for Headless {
    /// Hides the window and lets the pending timers run, so the testing backend lets go of the
    /// window and every service the screens hold is released with it.
    fn drop(&mut self) {
        let _ = self.ui.hide();
        settle();
    }
}

impl std::fmt::Debug for Headless {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Headless")
    }
}

impl Headless {
    /// Opens the window with the service and the appearance of the host and runs the first loads.
    pub fn open(service: Arc<dyn Service>, appearance: Appearance) -> Self {
        Self::open_inner(service, None, None, None, appearance)
    }

    /// [Headless::open] with the write side: Compare, Plan, Activity and the apply review call write.
    pub fn open_with_writes(
        service: Arc<dyn Service>,
        write: Arc<dyn WriteService>,
        appearance: Appearance,
    ) -> Self {
        Self::open_inner(service, Some(write), None, None, appearance)
    }

    /// [Headless::open_with_writes] with the skills command center: the Skills page calls `skills`, and a
    /// skill plan is applied through the apply review of `write`.
    pub fn open_with_skills(
        service: Arc<dyn Service>,
        write: Arc<dyn WriteService>,
        skills: Arc<dyn SkillsService>,
        appearance: Appearance,
    ) -> Self {
        Self::open_inner(service, Some(write), Some(skills), None, appearance)
    }

    /// [Headless::open_with_skills] with the setup file sheets: Export and Import call `setup`, an import plan
    /// is applied through the apply flow of `write`, and `picker` is the file chooser (a fake in tests).
    pub fn open_with_setup(
        service: Arc<dyn Service>,
        write: Arc<dyn WriteService>,
        skills: Arc<dyn SkillsService>,
        setup: Arc<dyn SetupService>,
        picker: Option<Arc<dyn crate::FilePicker>>,
        appearance: Appearance,
    ) -> Self {
        Self::open_inner(
            service,
            Some(write),
            Some(skills),
            Some((setup, picker)),
            appearance,
        )
    }

    fn open_inner(
        service: Arc<dyn Service>,
        write: Option<Arc<dyn WriteService>>,
        skills: Option<Arc<dyn SkillsService>>,
        setup: Option<(Arc<dyn SetupService>, Option<Arc<dyn crate::FilePicker>>)>,
        appearance: Appearance,
    ) -> Self {
        init();
        let ui = AppWindow::new().expect("create the window");
        apply_appearance(&ui, appearance);
        let controller = Controller::install(&ui, service, Arc::new(InlineRunner));
        let write_port = write.clone();
        let writes = write.map(|w| WriteController::install(&ui, Arc::clone(&controller), w));
        let setup = setup.map(|(s, p)| {
            SetupController::install(
                &ui,
                Arc::clone(&controller),
                s,
                write_port,
                writes.clone(),
                p,
            )
        });
        let skills = skills
            .map(|s| SkillsController::install(&ui, Arc::clone(&controller), s, writes.clone()));
        ui.show().expect("show on the testing backend");
        let w = ui.window();
        w.dispatch_event(WindowEvent::WindowActiveChanged(true));
        w.set_size(slint::LogicalSize::new(1280.0, 800.0));
        settle();
        Headless {
            ui,
            _controller: controller,
            _writes: writes,
            _skills: skills,
            _setup: setup,
        }
    }

    /// Navigates to a screen and lets its load finish.
    pub fn go(&self, page: Page) {
        let route = match page {
            Page::Overview => Route::Overview,
            Page::Clients => Route::Clients,
            Page::Inventory => Route::Inventory,
            Page::Coverage => Route::Coverage,
            Page::Compare => Route::Compare,
            Page::Plan => Route::Plan,
            Page::Activity => Route::Activity,
            Page::Skills => Route::Skills,
            Page::Settings => Route::Settings,
        };
        self.ui.global::<Nav>().set_route(route);
        settle();
    }

    /// Resizes the window. The accessibility tree holds only what lies inside the scrolled view, so a
    /// test that reads a whole page makes the window as tall as the page.
    pub fn resize(&self, width: f32, height: f32) {
        self.ui
            .window()
            .set_size(slint::LogicalSize::new(width, height));
        settle();
    }

    /// Picks the client shown on the Clients screen (0 to 7, in matrix order) and its first layer.
    pub fn select_client(&self, index: i32) {
        let s = self.ui.global::<Store>();
        s.set_client_idx(index);
        s.set_layer_idx(0);
        settle();
    }

    /// Picks the layer of the shown client whose name is `name`, as a click on its card does.
    pub fn select_layer_named(&self, name: &str) {
        use slint::Model;
        let s = self.ui.global::<Store>();
        let clients = s.get_clients();
        let Some(c) = usize::try_from(s.get_client_idx())
            .ok()
            .and_then(|i| clients.row_data(i))
        else {
            return;
        };
        if let Some(i) = c.layers.iter().position(|l| l.name == name) {
            s.set_layer_idx(i32::try_from(i).unwrap_or(0));
        }
        settle();
    }

    /// The window as it is now, encoded as PNG bytes (software renderer, no window on screen), with
    /// its width and height. The UI has no filesystem authority: the caller writes the evidence file.
    pub fn snapshot_png(&self) -> (Vec<u8>, u32, u32) {
        let buf = self.snapshot();
        (
            png_bytes(buf.width(), buf.height(), buf.as_bytes()),
            buf.width(),
            buf.height(),
        )
    }

    /// Sets the Windows text size factor the screens lay out for (1.0 to 2.25).
    pub fn set_text_scale(&self, scale: f32) {
        self.ui
            .global::<crate::generated::Tokens>()
            .set_text_scale(scale.clamp(1.0, 2.25));
        settle();
    }

    /// Switches the light or dark colour set, as the Settings theme choice does.
    pub fn set_dark(&self, dark: bool) {
        self.ui
            .global::<crate::generated::Tokens>()
            .set_scheme_override(if dark { 2 } else { 1 });
        self.ui.invoke_apply_scheme();
        settle();
    }

    /// Presses "Scan now" (or "Rescan") through the action the button invokes.
    pub fn scan(&self) {
        self.ui.global::<Actions>().invoke_scan();
        settle();
    }

    /// Selects the artifact family on the Inventory and on the Coverage screen.
    pub fn select_kind(&self, kind: ArtifactKind) {
        let n = match kind {
            ArtifactKind::Mcp => 0,
            ArtifactKind::Skill => 1,
            ArtifactKind::Instruction => 2,
        };
        let s = self.ui.global::<Store>();
        s.set_inv_kind(n);
        s.set_coverage_kind(n);
        let a = self.ui.global::<Actions>();
        a.invoke_inventory_kind_changed(n);
        a.invoke_coverage_kind_changed(n);
        settle();
    }

    /// Opens the structured detail of the visible Inventory row `index`.
    pub fn open_inventory_row(&self, index: i32) {
        self.ui.global::<Actions>().invoke_open_node(index);
        settle();
    }

    /// Opens the structured detail of the item with this key, as a click on its row does.
    pub fn open_item(&self, key: ams_view::ItemKey) {
        self._controller.open_detail(key);
        settle();
    }

    /// Opens the redacted raw view of the item whose detail is open.
    pub fn open_raw(&self) {
        self.ui.global::<Actions>().invoke_open_raw();
        settle();
    }

    /// Opens the About dialog.
    pub fn about(&self) {
        self.ui.global::<Nav>().set_sheet(SheetKind::About);
        settle();
    }

    /// Invokes the default action of the first element with this accessible label.
    pub fn press(&self, label: &str) -> bool {
        match ElementHandle::find_by_accessible_label(&self.ui, label).next() {
            Some(e) => {
                e.invoke_accessible_default_action();
                settle();
                true
            }
            None => false,
        }
    }

    /// Invokes the default action of the first element whose accessible label starts with `prefix`.
    pub fn press_prefix(&self, prefix: &str) -> bool {
        let mut found: Option<ElementHandle> = None;
        self.ui
            .root_element()
            .visit_descendants(|e: ElementHandle| {
                if e.accessible_label().is_some_and(|l| l.starts_with(prefix)) {
                    found = Some(e);
                    return ControlFlow::Break(());
                }
                ControlFlow::Continue(())
            });
        match found {
            Some(e) => {
                e.invoke_accessible_default_action();
                settle();
                true
            }
            None => false,
        }
    }

    /// The Settings action: 0 is read-only, 1 is Standard mode.
    pub fn set_mode(&self, index: i32) {
        self.ui.global::<Actions>().invoke_set_mode(index);
        settle();
    }

    /// "Plan a change" on the item whose detail is open.
    pub fn plan_from_detail(&self) {
        self.ui.global::<Actions>().invoke_plan_from_detail();
        settle();
    }

    /// "Build plan": operation 0 add, 1 enable, 2 disable, 3 remove here, 4 remove everywhere;
    /// `client` is the target column and `conflict` the choice for a name that exists.
    pub fn build_plan(&self, operation: i32, client: i32, conflict: i32) {
        self.ui
            .global::<Actions>()
            .invoke_build_plan(operation, client, conflict);
        settle();
    }

    /// "Continue to final review": opens the apply review sheet.
    pub fn open_review(&self) {
        self.ui.global::<Actions>().invoke_open_review();
        settle();
    }

    /// The Apply button of the review sheet (inert until every acknowledgement is given).
    pub fn apply(&self) {
        self.ui.global::<Actions>().invoke_apply();
        settle();
    }

    /// The Export setup file button of Inventory.
    pub fn setup_open_export(&self) {
        self.ui.global::<SetupActions>().invoke_open_export();
        settle();
    }

    /// The Import setup file button: -1 from Inventory, the client index from the Clients page.
    pub fn setup_open_import(&self, client: i32) {
        self.ui.global::<SetupActions>().invoke_open_import(client);
        settle();
    }

    /// Types the output path of the Export sheet.
    pub fn setup_export_path(&self, path: &str) {
        self.ui.global::<SetupStore>().set_ex_path(path.into());
        self.ui
            .global::<SetupActions>()
            .invoke_export_path_edited(path.into());
        settle();
    }

    /// Ticks or unticks the server `index` of the Export sheet.
    pub fn setup_export_toggle(&self, index: i32) {
        self.ui.global::<SetupActions>().invoke_export_toggle(index);
        settle();
    }

    /// Confirms the replacement of an existing output file.
    pub fn setup_export_overwrite(&self, on: bool) {
        self.ui.global::<SetupStore>().set_ex_overwrite(on);
        settle();
    }

    /// The Export button.
    pub fn setup_export_run(&self) {
        self.ui.global::<SetupActions>().invoke_export_run();
        settle();
    }

    /// Unticks every server of the Export sheet whose name is not in `keep`.
    pub fn setup_export_only(&self, keep: &[&str]) {
        use slint::Model;
        let rows = self.ui.global::<SetupStore>().get_ex_rows();
        for i in 0..rows.row_count() {
            if let Some(r) = rows.row_data(i)
                && r.checked
                && !keep.contains(&r.name.as_str())
            {
                self.ui
                    .global::<SetupActions>()
                    .invoke_export_toggle(i32::try_from(i).unwrap_or(0));
            }
        }
        settle();
    }
    /// Types the setup file path of the Import sheet and presses Read file.
    pub fn setup_import_read(&self, path: &str) {
        self.ui.global::<SetupStore>().set_im_path(path.into());
        self.ui
            .global::<SetupActions>()
            .invoke_import_path_edited(path.into());
        self.ui.global::<SetupActions>().invoke_import_read();
        settle();
    }

    /// Next on the Import sheet.
    pub fn setup_import_next(&self) {
        self.ui.global::<SetupActions>().invoke_import_next();
        settle();
    }

    /// Back on the Import sheet.
    pub fn setup_import_back(&self) {
        self.ui.global::<SetupActions>().invoke_import_back();
        settle();
    }

    /// Ticks or unticks a server of the Servers step.
    pub fn setup_toggle_server(&self, index: i32) {
        self.ui
            .global::<SetupActions>()
            .invoke_import_toggle_server(index);
        settle();
    }

    /// Picks a target client of the Targets step for the server in focus.
    pub fn setup_pick_target(&self, index: i32) {
        self.ui
            .global::<SetupActions>()
            .invoke_import_pick_target(index);
        settle();
    }

    /// Acknowledges every warning and the file list of the plan on screen.
    pub fn setup_acknowledge_all(&self) {
        use slint::Model;
        let rows = self.ui.global::<SetupStore>().get_im_rv_warnings();
        for i in 0..rows.row_count() {
            if let Some(r) = rows.row_data(i)
                && r.needs_ack
                && !r.acked
            {
                self.ui
                    .global::<SetupActions>()
                    .invoke_import_ack_toggle(i32::try_from(i).unwrap_or(0));
            }
        }
        self.ui.global::<SetupStore>().set_im_ack_files(true);
        settle();
    }

    /// The Apply button of the plan on screen.
    pub fn setup_import_apply(&self) {
        self.ui.global::<SetupActions>().invoke_import_apply();
        settle();
    }
    /// Skills page: chooses the view, 0 Discover, 1 Installed, 2 Initialize.
    pub fn skills_view(&self, index: i32) {
        self.ui.global::<SkillsActions>().invoke_set_view(index);
        settle();
    }

    /// Skills page: ticks the target whose label starts with `prefix` when it is not ticked yet.
    pub fn skills_pick(&self, prefix: &str) {
        use slint::Model;
        let rows = self.ui.global::<SkillsStore>().get_targets();
        for i in 0..rows.row_count() {
            if let Some(r) = rows.row_data(i)
                && r.label.starts_with(prefix)
                && !r.selected
            {
                self.ui
                    .global::<SkillsActions>()
                    .invoke_toggle_target(i32::try_from(i).unwrap_or(0));
            }
        }
        settle();
    }

    /// Skills page: asks for a search; the confirmation of the exact command opens.
    pub fn skills_ask_search(&self, query: &str) {
        self.ui
            .global::<SkillsActions>()
            .invoke_ask_search(query.into());
        settle();
    }

    /// Skills page: asks to preview a source (`confirm_run` then fetches it).
    pub fn skills_ask_preview(&self, source: &str, insecure: bool) {
        self.ui.global::<SkillsStore>().set_allow_insecure(insecure);
        self.ui
            .global::<SkillsActions>()
            .invoke_ask_preview(source.into(), "".into());
        settle();
    }

    /// Skills page: asks to create a new skill with this name in the Initialize view; the confirmation of
    /// the exact command opens.
    pub fn skills_ask_init(&self, name: &str) {
        self.ui
            .global::<SkillsActions>()
            .invoke_ask_init(name.into());
        settle();
    }

    /// Skills page: asks for the update of the installed row `index`.
    pub fn skills_ask_update(&self, index: i32) {
        self.ui.global::<SkillsActions>().invoke_ask_update(index);
        settle();
    }

    /// Skills page: asks for the removal of the installed row `index`.
    pub fn skills_ask_remove(&self, index: i32) {
        self.ui.global::<SkillsActions>().invoke_ask_remove(index);
        settle();
    }

    /// Skills page: confirms the command that the page shows (telemetry off unless chosen otherwise).
    pub fn skills_confirm_run(&self) {
        self.ui.global::<SkillsActions>().invoke_confirm_run();
        settle();
    }

    /// Skills page: opens the review of the staged package.
    pub fn skills_review(&self) {
        self.ui.global::<SkillsActions>().invoke_review_plan();
        settle();
    }

    /// Skills page: the confirmation that is open (0 none, 1 runner install, 2 runner run).
    pub fn skills_confirm_kind(&self) -> i32 {
        self.ui.global::<SkillsStore>().get_confirm_kind()
    }

    /// Skills page: true while a runner run is in progress.
    pub fn skills_busy(&self) -> bool {
        self.ui.global::<SkillsStore>().get_busy()
    }

    /// Skills page: the number of search hits and installed rows shown.
    pub fn skills_counts(&self) -> (usize, usize) {
        use slint::Model;
        let s = self.ui.global::<SkillsStore>();
        (s.get_hits().row_count(), s.get_installed().row_count())
    }

    /// Every string a screen reader or a pixel could show: the accessible label, description,
    /// value, id and placeholder of every element, and every testable property.
    pub fn strings(&self) -> Vec<String> {
        let mut elements = Vec::new();
        self.ui
            .root_element()
            .visit_descendants(|e: ElementHandle| {
                elements.push(e);
                ControlFlow::<()>::Continue(())
            });
        let mut out = Vec::new();
        for e in elements {
            for s in [
                e.accessible_label(),
                e.accessible_description(),
                e.accessible_value(),
                e.accessible_id(),
                e.accessible_placeholder_text(),
            ]
            .into_iter()
            .flatten()
            {
                if !s.is_empty() {
                    out.push(s.to_string());
                }
            }
            if let Some(props) = e.testable_properties() {
                for (_, v) in props {
                    if !v.is_empty() {
                        out.push(v.to_string());
                    }
                }
            }
        }
        out
    }

    /// The state of the Overview page, for failure messages.
    pub fn overview_state(&self) -> String {
        format!("{:?}", self.ui.global::<Store>().get_overview_state())
    }

    /// Renders the window to an RGBA buffer (software renderer): evidence for screenshots.
    pub fn snapshot(&self) -> slint::SharedPixelBuffer<slint::Rgba8Pixel> {
        self.ui.window().take_snapshot().expect("snapshot")
    }
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (i, slot) in table.iter_mut().enumerate() {
        let mut c = u32::try_from(i).unwrap_or(0);
        for _ in 0..8 {
            c = if c & 1 == 1 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
        }
        *slot = c;
    }
    !bytes.iter().fold(!0u32, |c, b| {
        table[((c ^ u32::from(*b)) & 0xFF) as usize] ^ (c >> 8)
    })
}

fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for x in bytes {
        a = (a + u32::from(*x)) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&u32::try_from(data.len()).unwrap_or(u32::MAX).to_be_bytes());
    let mut body = kind.to_vec();
    body.extend_from_slice(data);
    out.extend_from_slice(&body);
    out.extend_from_slice(&crc32(&body).to_be_bytes());
}

/// RGBA8 pixels as a PNG with stored (uncompressed) deflate blocks. Test evidence only.
fn png_bytes(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let stride = width as usize * 4;
    let mut raw = Vec::with_capacity((stride + 1) * height as usize);
    for row in rgba.chunks(stride.max(1)) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let mut z = vec![0x78, 0x01];
    let mut blocks = raw.chunks(65535).peekable();
    while let Some(b) = blocks.next() {
        z.push(u8::from(blocks.peek().is_none()));
        let n = u16::try_from(b.len()).unwrap_or(u16::MAX);
        z.extend_from_slice(&n.to_le_bytes());
        z.extend_from_slice(&(!n).to_le_bytes());
        z.extend_from_slice(b);
    }
    z.extend_from_slice(&adler32(&raw).to_be_bytes());
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}
