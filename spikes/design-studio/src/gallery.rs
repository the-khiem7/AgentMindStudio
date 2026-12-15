// Gallery configuration: which route, state, colour set and sheet the window shows.
// The host binary fills it from `AMS_GALLERY_*` environment variables (see main.rs); the headless
// proofs fill it directly, so both draw the same screens.
use crate::{AppWindow, Nav, PageState, Route, SheetKind, Tokens};
use slint::ComponentHandle;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorSet {
    Dark,
    Light,
    HighContrast,
}

impl ColorSet {
    pub fn name(self) -> &'static str {
        match self {
            ColorSet::Dark => "dark",
            ColorSet::Light => "light",
            ColorSet::HighContrast => "hc",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    pub route: Route,
    pub state: PageState,
    pub set: ColorSet,
    pub sheet: SheetKind,
    pub phase: i32,
    pub standard_mode: bool,
    pub size: (f32, f32),
    pub text_scale: f32,
    /// Display scale factor of the window (1.0 in headless runs unless a proof sets another).
    pub scale_factor: f32,
    pub diff_lines: Option<usize>,
    /// Text spacing of proof 7.4: letter spacing in px, line-height factor, spacing scale. Design values: 0, 1.0, 1.0.
    pub spacing: (f32, f32, f32),
    /// Show the design-review bar at the bottom of the page (off for product-like measurements).
    pub gallery_bar: bool,
}

/// WCAG 1.4.12 values used by proof 7.4 (letter 0.12 x the 20 px title size, line height 1.5, spacing scale 2).
pub const WCAG_SPACING: (f32, f32, f32) = (2.4, 1.5, 2.0);

impl Default for Config {
    fn default() -> Self {
        Config {
            route: Route::Overview,
            state: PageState::Ready,
            set: ColorSet::Dark,
            sheet: SheetKind::None,
            phase: 0,
            standard_mode: false,
            size: (1280.0, 800.0),
            text_scale: 1.0,
            scale_factor: 1.0,
            diff_lines: None,
            spacing: (0.0, 1.0, 1.0),
            gallery_bar: true,
        }
    }
}

pub fn route_from(name: &str) -> Route {
    match name {
        "clients" => Route::Clients,
        "inventory" => Route::Inventory,
        "coverage" => Route::Coverage,
        "compare" => Route::Compare,
        "plan" => Route::Plan,
        "skills" => Route::Skills,
        "activity" => Route::Activity,
        "settings" => Route::Settings,
        "raw" => Route::Raw,
        "instructions" => Route::Instructions,
        _ => Route::Overview,
    }
}

pub fn state_from(name: &str) -> PageState {
    match name {
        "loading" => PageState::Loading,
        "empty" => PageState::Empty,
        "error" => PageState::Error,
        "busy" => PageState::Busy,
        "conflict" => PageState::Conflict,
        "stale" => PageState::Stale,
        _ => PageState::Ready,
    }
}

pub fn sheet_from(name: &str) -> SheetKind {
    match name {
        "apply" => SheetKind::Apply,
        "restore" => SheetKind::Restore,
        "confirm-link" => SheetKind::ConfirmLink,
        "confirm-remove" => SheetKind::ConfirmRemove,
        "about" => SheetKind::About,
        _ => SheetKind::None,
    }
}

impl Config {
    /// Applies the configuration to a freshly created window. Does not show it.
    pub fn apply(&self, ui: &AppWindow) {
        let nav = ui.global::<Nav>();
        let tokens = ui.global::<Tokens>();
        match self.set {
            ColorSet::Light => tokens.set_scheme_override(1),
            ColorSet::Dark | ColorSet::HighContrast => tokens.set_scheme_override(2),
        }
        tokens.set_high_contrast(self.set == ColorSet::HighContrast);
        tokens.set_text_scale(self.text_scale);
        tokens.set_letter(self.spacing.0);
        tokens.set_line_factor(self.spacing.1);
        tokens.set_space_scale(self.spacing.2);
        tokens.set_gallery(self.gallery_bar);
        if let Some(n) = self.diff_lines {
            ui.global::<crate::Sample>().set_raw_lines(crate::host::synthetic_diff(n));
        }
        nav.set_route(self.route);
        nav.set_page_state(self.state);
        nav.set_read_only(!self.standard_mode);
        nav.set_phase(self.phase);
        nav.set_sheet(self.sheet);
        ui.invoke_apply_scheme();
        ui.window().set_size(slint::LogicalSize::new(self.size.0, self.size.1));
    }
}

