//! Task entry point. The real task runner is decided in SPK-2 (AMS-Q43).
mod purity;
mod ui_deps;

fn main() -> anyhow::Result<()> {
    match std::env::args().nth(1).as_deref() {
        Some("purity") => purity::run(),
        Some("ui-deps") => ui_deps::run(),
        Some("clippy-copies") => purity::clippy_copies(),
        _ => anyhow::bail!("usage: xtask purity | ui-deps | clippy-copies"),
    }
}
