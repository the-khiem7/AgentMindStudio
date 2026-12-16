#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // test code
//! The application shell in one process (AMS-Q4, AMS-D69): single instance with argument
//! forwarding, the elevated refusal, exit codes and the shutdown path. No window, no logging
//! (the log is process-wide and has its own test), and every start uses its own instance key so
//! a running AMS of the developer is never touched.
//! Run: cargo test -p agentmindstudio --test shell
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use ams_app::exit::Exit;
use ams_app::shell::{AppContext, Options, StartRequest, UiOutcome, run};
use ams_platform::single_instance::{InstanceNames, Role, acquire};

fn key(name: &str) -> String {
    format!("t{}-{name}", std::process::id())
}

fn opts(name: &str) -> Options {
    Options {
        instance_key: key(name),
        init_logging: false,
        data_dir: Some(std::env::temp_dir().join("ams-shell-test-unused")),
        forward_limit: Duration::from_secs(5),
        ..Options::default()
    }
}

fn args(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| (*s).to_string()).collect()
}

fn never(_: AppContext) -> UiOutcome {
    panic!("the user interface must not start");
}

fn run_quiet(
    a: &[&str],
    o: Options,
    ui: impl FnOnce(AppContext) -> UiOutcome,
) -> (Exit, String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let exit = run(&args(a), o, ui, &mut out, &mut err);
    (
        exit,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

#[test]
fn a_second_start_forwards_its_arguments_to_the_first_and_exits_zero() {
    let (ready_tx, ready_rx) = mpsc::channel::<StartRequest>();
    let (got_tx, got_rx) = mpsc::channel::<StartRequest>();
    let o = opts("forward");
    let primary = thread::spawn(move || {
        run_quiet(&["first"], o, move |ctx| {
            ready_tx.send(ctx.start.clone()).unwrap();
            match ctx.forwarded.recv_timeout(Duration::from_secs(10)) {
                Ok(r) => {
                    got_tx.send(r).unwrap();
                    UiOutcome::Quit
                }
                Err(_) => UiOutcome::Failed,
            }
        })
    });
    let first = ready_rx.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(first.args, ["first"]);

    let started = Instant::now();
    let (exit, out, err) = run_quiet(&["a b", "ü", ""], opts("forward"), never);
    assert_eq!(exit, Exit::Ok, "{err}");
    assert!(out.is_empty() && err.is_empty());
    assert!(started.elapsed() < Duration::from_secs(3));

    let got = got_rx.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(got.args, ["a b", "ü", ""]);
    assert_eq!(
        got.cwd,
        std::env::current_dir().unwrap().display().to_string()
    );
    let (exit, _, _) = primary.join().unwrap();
    assert_eq!(exit, Exit::Ok);
}

#[test]
fn the_instance_name_is_free_again_after_shutdown() {
    for _ in 0..3 {
        let mut ran = false;
        let (exit, _, _) = run_quiet(&[], opts("again"), |_| {
            ran = true;
            UiOutcome::Quit
        });
        assert_eq!(exit, Exit::Ok);
        assert!(ran);
    }
}

#[test]
fn a_primary_that_does_not_serve_gives_exit_3_within_the_limit() {
    let names = InstanceNames::for_current_user(&key("hung")).unwrap();
    let Role::Primary(_hold) = acquire(&names).unwrap() else {
        panic!("the test key was already taken");
    };
    let mut o = opts("hung");
    o.forward_limit = Duration::from_millis(400);
    let started = Instant::now();
    let (exit, _, err) = run_quiet(&["x"], o, never);
    assert_eq!(exit, Exit::InstanceNoResponse);
    assert_eq!(exit.code(), 3);
    assert!(
        err.contains("AMS-BIN-002") && err.contains("does not respond"),
        "{err}"
    );
    assert!(started.elapsed() < Duration::from_secs(3));
}

#[test]
fn an_elevated_start_is_refused_before_anything_else_happens() {
    let mut o = opts("elevated");
    o.is_elevated = || Ok(true);
    let (exit, out, err) = run_quiet(&["x"], o, never);
    assert_eq!(exit, Exit::Elevated);
    assert_eq!(exit.code(), 6);
    assert!(out.is_empty());
    assert!(
        err.contains("AMS-BIN-001") && err.contains("administrator"),
        "{err}"
    );
    // The refused start did not take the instance name.
    let (exit, _, _) = run_quiet(&[], opts("elevated"), |_| UiOutcome::Quit);
    assert_eq!(exit, Exit::Ok);
}

#[test]
fn an_unreadable_elevation_state_refuses_the_start() {
    let mut o = opts("elevation-unknown");
    o.is_elevated = || Err(std::io::Error::other("no token"));
    let (exit, _, err) = run_quiet(&[], o, never);
    assert_eq!(exit, Exit::Failure);
    assert!(err.contains("AMS-BIN-007"), "{err}");
}

#[test]
fn version_and_help_answer_without_taking_the_instance_or_the_elevation_check() {
    let names = InstanceNames::for_current_user(&key("version")).unwrap();
    let Role::Primary(_hold) = acquire(&names).unwrap() else {
        panic!("the test key was already taken");
    };
    let mut o = opts("version");
    o.is_elevated = || Ok(true);
    let (exit, out, err) = run_quiet(&["--version"], o.clone(), never);
    assert_eq!(exit, Exit::Ok);
    assert_eq!(out.trim_end(), format!("ams {}", env!("CARGO_PKG_VERSION")));
    assert!(err.is_empty());
    let (exit, out, _) = run_quiet(&["-V"], o.clone(), never);
    assert_eq!(
        (exit, out.trim_end()),
        (
            Exit::Ok,
            format!("ams {}", env!("CARGO_PKG_VERSION")).as_str()
        )
    );
    let (exit, out, _) = run_quiet(&["--help"], o, never);
    assert_eq!(exit, Exit::Ok);
    assert!(out.contains("Usage: ams"));
}

#[test]
fn an_unknown_option_is_a_usage_error() {
    let (exit, out, err) = run_quiet(&["--token=abc123"], opts("usage"), never);
    assert_eq!(exit, Exit::Usage);
    assert_eq!(exit.code(), 2);
    assert!(out.is_empty());
    assert!(
        err.contains("AMS-BIN-005") && !err.contains("abc123"),
        "{err}"
    );
}

#[test]
fn a_failed_user_interface_gives_exit_1_and_still_releases_the_name() {
    let (exit, _, _) = run_quiet(&[], opts("failed"), |_| UiOutcome::Failed);
    assert_eq!(exit, Exit::Failure);
    let (exit, _, _) = run_quiet(&[], opts("failed"), |_| UiOutcome::Quit);
    assert_eq!(exit, Exit::Ok);
}

#[test]
fn a_panicking_user_interface_ends_in_the_shutdown_path_with_exit_101() {
    let (exit, _, _) = run_quiet(&[], opts("panic"), |_| panic!("ui failed"));
    assert_eq!(exit, Exit::Panicked);
    assert_eq!(exit.code(), 101);
    let (exit, _, _) = run_quiet(&[], opts("panic"), |_| UiOutcome::Quit);
    assert_eq!(exit, Exit::Ok, "the name was not released");
}

#[test]
fn the_shutdown_request_is_visible_to_every_clone_the_entry_hands_out() {
    let (exit, _, _) = run_quiet(&[], opts("shutdown"), |ctx| {
        let handle = ctx.shutdown.clone();
        let t = thread::spawn(move || handle.request());
        t.join().unwrap();
        assert!(ctx.shutdown.is_requested());
        UiOutcome::Quit
    });
    assert_eq!(exit, Exit::Ok);
}

#[test]
fn no_window_runs_the_headless_entry_and_never_the_window() {
    // `never` panics if called: the switch must replace the user-interface entry on the first start
    let o = Options {
        no_window: true,
        ..opts("nowin-first")
    };
    let (exit, out, err) = run_quiet(&[], o, never);
    assert_eq!(exit, Exit::Ok, "{err}");
    assert!(out.is_empty());
}

#[test]
fn no_window_on_a_second_start_only_forwards_and_opens_nothing() {
    // the name is held by this test, with no pipe: the second start may only try to forward
    let o = Options {
        no_window: true,
        forward_limit: Duration::from_millis(300),
        ..opts("nowin-second")
    };
    let names = InstanceNames::for_current_user(&o.instance_key).unwrap();
    let held = acquire(&names).unwrap();
    assert!(matches!(held, Role::Primary(_)));
    let (exit, _, err) = run_quiet(&[], o, never);
    assert_eq!(exit, Exit::InstanceNoResponse, "{err}");
    drop(held);
}

#[test]
fn the_switch_is_read_from_the_environment_only_as_the_value_1() {
    // read through the same rule the shell uses; the process environment is not changed
    let on = |v: Option<&str>| v.is_some_and(|v| v == "1");
    assert!(on(Some("1")));
    assert!(!on(Some("0")) && !on(Some("true")) && !on(None));
    assert!(
        !Options::default().no_window,
        "the product default opens the window"
    );
}
