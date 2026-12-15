// Minimal host that only opens the gallery window. No product logic lives here.
// Environment switches used by the proof procedure (docs/spikes/spk-10-slint-design/proofs.md):
//   AMS_GALLERY_HC    = 1                          high-contrast token set
//   AMS_GALLERY_ROUTE = overview | clients | inventory | coverage | compare | plan | skills |
//                       activity | settings | raw | instructions
//   AMS_GALLERY_STATE = ready | loading | empty | error | busy | conflict | stale
//   AMS_GALLERY_SCHEME = dark | light            force the colour set (default: follow the system)
slint::include_modules!();

fn main() -> Result<(), slint::PlatformError> {
    let ui = AppWindow::new()?;
    let nav = ui.global::<Nav>();
    let tokens = ui.global::<Tokens>();

    match std::env::var("AMS_GALLERY_SCHEME").as_deref() {
        Ok("light") => tokens.set_scheme_override(1),
        Ok("dark") => tokens.set_scheme_override(2),
        _ => {}
    }
    if std::env::var("AMS_GALLERY_HC").as_deref() == Ok("1") {
        tokens.set_high_contrast(true);
    }
    nav.set_route(match std::env::var("AMS_GALLERY_ROUTE").as_deref() {
        Ok("clients") => Route::Clients,
        Ok("inventory") => Route::Inventory,
        Ok("coverage") => Route::Coverage,
        Ok("compare") => Route::Compare,
        Ok("plan") => Route::Plan,
        Ok("skills") => Route::Skills,
        Ok("activity") => Route::Activity,
        Ok("settings") => Route::Settings,
        Ok("raw") => Route::Raw,
        Ok("instructions") => Route::Instructions,
        _ => Route::Overview,
    });
    nav.set_page_state(match std::env::var("AMS_GALLERY_STATE").as_deref() {
        Ok("loading") => PageState::Loading,
        Ok("empty") => PageState::Empty,
        Ok("error") => PageState::Error,
        Ok("busy") => PageState::Busy,
        Ok("conflict") => PageState::Conflict,
        Ok("stale") => PageState::Stale,
        _ => PageState::Ready,
    });
    // Real application: also set tokens.set_reduce_motion(..) from the Windows animation setting and
    // tokens.set_text_scale(..) from the Windows text size, and tokens.set_high_contrast(..) from
    // SystemParametersInfo (see docs/spikes/spk-01-slint-foundation/accessibility.md, A11Y-7).
    ui.run()
}
