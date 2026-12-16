//! echo-args: prints each argument after the mode on its own line.
//! Modes (argv[1]): exit:N | sleep:MS | flood:BYTES
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic
)] // helper program of the platform tests
use std::io::Write;
fn main() {
    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    let mode = args
        .get(1)
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let out = std::io::stdout();
    let mut o = out.lock();
    for a in args.iter().skip(2) {
        writeln!(o, "ARG:{}", a.to_string_lossy()).unwrap();
    }
    match std::env::var("AMS_SENTINEL") {
        Ok(v) => writeln!(o, "ENV:AMS_SENTINEL={v}").unwrap(),
        Err(_) => writeln!(o, "ENV:AMS_SENTINEL=ABSENT").unwrap(),
    }
    writeln!(o, "PID:{}", std::process::id()).unwrap();
    o.flush().unwrap();
    drop(o);
    eprintln!("ERR-MARKER");
    if let Some(ms) = mode.strip_prefix("sleep:") {
        std::thread::sleep(std::time::Duration::from_millis(ms.parse().unwrap()));
    } else if let Some(n) = mode.strip_prefix("flood:") {
        let n: usize = n.parse().unwrap();
        let chunk = vec![b'x'; 65536];
        let mut left = n;
        let mut o = std::io::stdout().lock();
        while left > 0 {
            let k = left.min(chunk.len());
            if o.write_all(&chunk[..k]).is_err() {
                break;
            }
            left -= k;
        }
        let _ = o.flush();
        // linger so that the runner has to kill a live process
        std::thread::sleep(std::time::Duration::from_secs(30));
    } else if let Some(c) = mode.strip_prefix("exit:") {
        std::process::exit(c.parse().unwrap());
    }
}
