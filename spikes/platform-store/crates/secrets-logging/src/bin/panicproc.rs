//! panicproc <dir> <mode>   modes: worker | main | secret   (secret value in env AMS_TEST_SENTINEL)
use secrets_logging::logging::*;
use tracing_appender::rolling::Rotation;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let dir = std::path::PathBuf::from(&a[1]);
    let h = build(&LogConfig { dir: &dir, rotation: Rotation::DAILY, prefix: "ams", suffix: "log", max_files: 8, lossy: true, buffered_lines_limit: None });
    let _guard = h.guard; // named binding: flushed when main unwinds or returns
    tracing::dispatcher::set_global_default(h.dispatch.clone()).unwrap();
    secrets_logging::panic::install();
    let sentinel = std::env::var("AMS_TEST_SENTINEL").unwrap_or_default();
    match a[2].as_str() {
        "worker" => {
            let r = std::thread::Builder::new().name("worker-1".into()).spawn(move || {
                panic!("worker failed with {sentinel}");
            }).unwrap().join();
            println!("UI-ALIVE join_is_err={} incident={:?}", r.is_err(), secrets_logging::panic::last_incident());
        }
        "main" => {
            tracing::info!(code = "before_panic");
            panic!("main failed");
        }
        "secret" => {
            panic!("contains {sentinel}");
        }
        _ => unreachable!(),
    }
}
