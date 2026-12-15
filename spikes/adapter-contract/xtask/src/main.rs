//! Task entry point sketch. The real task runner is decided in SPK-2 (AMS-Q43).
mod purity;

fn main() -> anyhow::Result<()> {
    match std::env::args().nth(1).as_deref() {
        Some("purity") => purity::run(),
        _ => anyhow::bail!("usage: xtask purity"),
    }
}
