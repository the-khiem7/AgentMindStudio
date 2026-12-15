//! logproc <dir> <mode>
//!   clean: log 1000 numbered events, drop the guard (flush), exit normally
//!   kill:  log numbered events forever; prints `emitted:<n>` every 50 events
use std::io::Write;
use secrets_logging::logging::*;
use tracing_appender::rolling::Rotation;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let dir = std::path::PathBuf::from(&a[1]);
    let h = build(&LogConfig { dir: &dir, rotation: Rotation::DAILY, prefix: "ams", suffix: "log", max_files: 8, lossy: true, buffered_lines_limit: None });
    tracing::dispatcher::with_default(&h.dispatch, || {
        if a[2] == "clean" {
            for i in 0..1000 {
                tracing::info!(code = "tick", seq = i);
            }
            println!("emitted:1000");
        } else {
            let mut i = 0u64;
            loop {
                tracing::info!(code = "tick", seq = i);
                i += 1;
                if i % 20000 == 0 {
                    println!("emitted:{i}");
                    std::io::stdout().flush().unwrap();
                }
            }
        }
    });
    drop(h.guard);
}

