// Renders the Compare screen with the raw diff focused (focus ring visible) in each colour set, headless: software
// renderer into a buffer, keys through the window event entry point. Usage: raw_focus_shots <output-dir>
use ams_design_studio::gallery::{ColorSet, Config};
use ams_design_studio::headless as h;
use ams_design_studio::Route;
use slint::platform::Key;

fn main() {
    let out = std::path::PathBuf::from(std::env::args().nth(1).expect("output directory"));
    for set in [ColorSet::Dark, ColorSet::Light, ColorSet::HighContrast] {
        let ui = h::open(&Config { route: Route::Compare, set, ..Config::default() });
        assert!(h::tab_to(&ui, "Semantic", 12).is_some());
        h::key(&ui, Key::RightArrow);
        assert!(h::tab_to(&ui, "Raw diff", 6).is_some());
        h::key(&ui, Key::DownArrow);
        h::key(&ui, Key::DownArrow);
        let (w, hh, bytes) = h::save_png(&ui, &out.join(format!("{}-compare-raw-focus.png", set.name())));
        println!("{} {w}x{hh} {bytes} bytes, focus: {}", set.name(), h::focus_label(&ui));
    }
}
