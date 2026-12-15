// Proof 4 (tree part): read the UIA 3 properties a screen reader uses (landmark type, live setting,
// heading level, dialog flag) from the running gallery window. Read only.
// Usage: start the gallery, then `cargo run --release --example uia_tree -- [name filter]`.
use uiautomation::types::{TreeScope, UIProperty};
use uiautomation::UIAutomation;

fn main() -> uiautomation::Result<()> {
    let filter = std::env::args().nth(1).unwrap_or_default();
    let ua = UIAutomation::new()?;
    let top = ua.get_root_element()?.find_all(TreeScope::Children, &ua.create_true_condition()?)?;
    let win = top
        .into_iter()
        .find(|w| w.get_name().map(|n| n == "AgentMindStudio").unwrap_or(false))
        .expect("gallery window not found");
    let all = win.find_all(TreeScope::Descendants, &ua.create_true_condition()?)?;
    let mut landmarks = 0;
    for e in &all {
        let name = e.get_name().unwrap_or_default();
        let landmark = e.get_property_value(UIProperty::LandmarkType).map(|v| v.to_string()).unwrap_or_default();
        let loc_landmark = e.get_property_value(UIProperty::LocalizedLandmarkType).map(|v| v.to_string()).unwrap_or_default();
        let live = e.get_property_value(UIProperty::LiveSetting).map(|v| v.to_string()).unwrap_or_default();
        let heading = e.get_property_value(UIProperty::HeadingLevel).map(|v| v.to_string()).unwrap_or_default();
        let dialog = e.is_dialog().unwrap_or(false);
        // values print as I4(n): landmark 0 = none, live 0 = off, heading 80050 = HeadingLevel_None
        let set = |v: &str, none: &str| !v.is_empty() && v != none;
        let interesting = set(&landmark, "I4(0)") || set(&live, "I4(0)") || set(&heading, "I4(80050)") || dialog;
        if set(&landmark, "I4(0)") {
            landmarks += 1;
        }
        if interesting || (!filter.is_empty() && name.contains(&filter)) {
            println!(
                "{} '{}' landmark={} ({}) live={} heading={} dialog={}",
                e.get_localized_control_type().unwrap_or_default(),
                name,
                landmark,
                loc_landmark,
                live,
                heading,
                dialog
            );
        }
    }
    println!("elements={} landmarks={}", all.len(), landmarks);
    Ok(())
}
