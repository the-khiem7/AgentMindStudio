//! Single-instance proof program (SPK-1 P1.9, AMS-Q4). Never shows a window: the primary runs
//! its app logic on the Slint testing backend (event loop with system time, no window shown).
//!
//!   single-instance-app --key <k> [--expect <n>] [--no-serve] [--max-ms <ms>] [-- <args to forward>]
//!
//! Primary: prints `PRIMARY ready pid=<pid>`, then one `PRIMARY got #<i> <args>` per forwarded
//! start, and exits 0 after `--expect` messages (default 1; 0 waits for `--max-ms`).
//! Secondary: forwards its arguments, prints `SECONDARY forwarded in <ms> ms` and exits 0;
//! exit 3 when no pipe appears, 4 when no `OK` comes back, 5 for any other error.
//! `--no-serve` makes a primary that holds the mutex but never creates the pipe (a hung primary).
use std::io::Write;
use std::time::Duration;

use platform_primitives::single_instance::{acquire, forward, serve, ForwardError, InstanceNames, Role};

slint::include_modules!();

fn say(line: &str) {
    println!("{line}");
    let _ = std::io::stdout().flush();
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let mut key = "proof".to_string();
    let mut expect = 1u32;
    let mut no_serve = false;
    let mut max_ms = 20_000u64;
    let mut forward_args: Vec<String> = Vec::new();
    let mut i = 0;
    while i < argv.len() {
        match argv[i].as_str() {
            "--key" => { key = argv[i + 1].clone(); i += 2; }
            "--expect" => { expect = argv[i + 1].parse().unwrap(); i += 2; }
            "--max-ms" => { max_ms = argv[i + 1].parse().unwrap(); i += 2; }
            "--no-serve" => { no_serve = true; i += 1; }
            "--" => { forward_args = argv[i + 1..].to_vec(); break; }
            other => { eprintln!("unknown argument {other}"); std::process::exit(2); }
        }
    }
    let names = InstanceNames::for_current_user(&key).expect("names");
    match acquire(&names).expect("acquire") {
        Role::Secondary => {
            let mut a = vec![std::env::current_dir().map(|p| p.display().to_string()).unwrap_or_default()];
            a.extend(forward_args);
            match forward(&names, &a, Duration::from_secs(3)) {
                Ok(d) => {
                    say(&format!("SECONDARY forwarded in {} ms", d.as_millis()));
                    std::process::exit(0);
                }
                Err(ForwardError::NoPipe(d)) => { say(&format!("SECONDARY no pipe after {} ms", d.as_millis())); std::process::exit(3); }
                Err(ForwardError::NoAck) => { say("SECONDARY no ack"); std::process::exit(4); }
                Err(e) => { say(&format!("SECONDARY error {e:?}")); std::process::exit(5); }
            }
        }
        Role::Primary(_primary) => {
            i_slint_backend_testing::init_integration_test_with_system_time();
            let ui = AppWindow::new().expect("window object");
            let weak = ui.as_weak();
            ui.on_args_received(move |s| {
                if let Some(u) = weak.upgrade() {
                    let n = u.get_forwarded_count() + 1;
                    u.set_forwarded_count(n);
                    u.set_last_args(s.clone());
                    say(&format!("PRIMARY got #{n} {}", s.replace('\0', " | ")));
                    if expect > 0 && n as u32 >= expect {
                        let _ = slint::quit_event_loop();
                    }
                }
            });
            let _server = if no_serve {
                None
            } else {
                let w2 = ui.as_weak();
                Some(serve(&names, move |args| {
                    let joined = args.join("\0");
                    let w3 = w2.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(u) = w3.upgrade() {
                            u.invoke_args_received(joined.into());
                        }
                    });
                }).expect("serve"))
            };
            slint::Timer::single_shot(Duration::from_millis(max_ms), || {
                say("PRIMARY max time reached");
                let _ = slint::quit_event_loop();
            });
            say(&format!("PRIMARY ready pid={} window_visible={}", std::process::id(), ui.window().is_visible()));
            slint::run_event_loop_until_quit().expect("event loop");
            say(&format!("PRIMARY done count={} window_visible={}", ui.get_forwarded_count(), ui.window().is_visible()));
        }
    }
}
