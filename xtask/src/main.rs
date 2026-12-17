//! Single automation entry: `cargo xtask check [--fast]`, `cargo xtask layering`,
//! `cargo xtask purity`, `cargo xtask ui-deps`, `cargo xtask clippy-copies`,
//! `cargo xtask skills`, `cargo xtask fixtures [--root <dir>]`, `cargo xtask profile-backup <dest>` and
//! `cargo xtask profile-diff <backup>`, `cargo xtask package [--no-build]`, `cargo xtask package-verify <zip>` and\n//! `cargo xtask release-tests [<test args>]`.
#![allow(clippy::print_stdout, clippy::print_stderr)]

mod fixtures;
mod layering;
mod package;
mod profile;
mod secrets;

use std::path::PathBuf;
use std::process::{Command, ExitCode};
use std::time::{Duration, Instant};

/// Fixtures verifier plus secret scan (AMS-D49, GT-04).
fn fixtures_cmd(root: Option<PathBuf>) -> Result<(), String> {
    let root = root
        .or_else(fixtures::default_root)
        .ok_or("no fixtures folder found (use --root <dir>)")?;
    let report = fixtures::verify(&root);
    print!("{}", report.render());
    if report.findings.is_empty() {
        Ok(())
    } else {
        Err(format!("{} fixture findings", report.findings.len()))
    }
}

/// `profile-backup <dest>` copies what AMS reads of the client profiles; `profile-diff <backup>`
/// lists what changed since (names only). Neither writes outside the destination.
fn profile_cmd(arg: Option<&String>, backup: bool) -> Result<(), String> {
    let path = arg.ok_or(if backup {
        "usage: cargo xtask profile-backup <dest>"
    } else {
        "usage: cargo xtask profile-diff <backup>"
    })?;
    let env = profile::Env::from_process()?;
    let lines = if backup {
        profile::backup(&env, &PathBuf::from(path))?
    } else {
        profile::diff(&env, &PathBuf::from(path))?
    };
    for l in lines {
        println!("{l}");
    }
    Ok(())
}

/// Pinned skills runner contract test, parser captures, package gate and service tests (AMS-D60, GT-08).
/// They are product tests: the runner is installed offline into a sandbox under the temp folder and every
/// source is a fake on the loopback address. A drift of the runner pin, a JSON shape, the lock shape, the
/// staging layout or an output text anchor fails the contract test and this step.
///
/// `with_app` adds the application-level tests of the Skills screen (`skills_wiring`, `skills_e2e` and
/// `skills_exit` of the `agentmindstudio` package: the headless flow with the process spy, the failure
/// injection at every step, TST-S3, the restore from Activity and the redaction scan). `cargo xtask skills`
/// runs them. `cargo xtask check` leaves them out of this step because its nextest step runs every test of
/// the workspace, those three binaries included, and fails when one of them fails (running them twice
/// would only repeat about 45 s).
fn skills_runner(with_app: bool) -> Result<(), String> {
    let mut steps: Vec<&[&str]> = vec![
        &["test", "--locked", "-p", "ams-core", "--lib", "skills"],
        &[
            "test",
            "--locked",
            "-p",
            "ams-core",
            "--test",
            "skills_parse",
            "--test",
            "skills_engine",
        ],
        &[
            "test",
            "--locked",
            "-p",
            "ams-platform",
            "--test",
            "skills_contract",
            "--test",
            "skills_gateway",
            "--test",
            "skills_flow",
        ],
        &[
            "test",
            "--locked",
            "-p",
            "ams-contract-tests",
            "--test",
            "skills_rows",
        ],
    ];
    if with_app {
        steps.push(&[
            "test",
            "--locked",
            "-p",
            "agentmindstudio",
            "--test",
            "skills_wiring",
            "--test",
            "skills_e2e",
            "--test",
            "skills_exit",
        ]);
    }
    for args in steps {
        run("skills-runner", args, &[])?;
    }
    Ok(())
}
fn run(step: &str, args: &[&str], env: &[(&str, &str)]) -> Result<(), String> {
    println!("== {step}: cargo {}", args.join(" "));
    let mut c = Command::new("cargo");
    c.args(args);
    for (k, v) in env {
        c.env(k, v);
    }
    match c.status() {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => Err(format!("step '{step}' failed with {s}")),
        Err(e) => Err(format!("step '{step}' could not start: {e}")),
    }
}

/// Runs one step, prints its wall time and records it in the summary.
fn timed(
    summary: &mut Vec<(String, Duration)>,
    name: &str,
    step: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let start = Instant::now();
    let r = step();
    summary.push((name.to_string(), start.elapsed()));
    r
}

fn print_summary(summary: &[(String, Duration)]) {
    println!("== step times");
    for (name, d) in summary {
        println!("{name:>12}: {:7.1} s", d.as_secs_f64());
    }
    let total: Duration = summary.iter().map(|(_, d)| *d).sum();
    println!("{:>12}: {:7.1} s", "total", total.as_secs_f64());
}

fn check(fast: bool) -> Result<(), String> {
    let mut summary = Vec::new();
    let result = (|| {
        timed(&mut summary, "fmt", || {
            run("fmt", &["fmt", "--all", "--", "--check"], &[])
        })?;
        timed(&mut summary, "clippy", || {
            run(
                "clippy",
                &[
                    "clippy",
                    "--workspace",
                    "--all-targets",
                    "--locked",
                    "--",
                    "-D",
                    "warnings",
                ],
                &[],
            )
        })?;
        timed(&mut summary, "nextest", || {
            run(
                "nextest",
                &["nextest", "run", "--workspace", "--locked"],
                &[("INSTA_UPDATE", "no")],
            )
        })?;
        timed(&mut summary, "doctest", || {
            run(
                "doctest",
                &["test", "--workspace", "--doc", "--locked"],
                &[],
            )
        })?;
        timed(&mut summary, "skills-runner", || skills_runner(false))?;
        if !fast {
            timed(&mut summary, "deny", || {
                run("deny", &["deny", "--locked", "check"], &[])
            })?;
        }
        timed(&mut summary, "fixtures", || {
            println!("== fixtures");
            fixtures_cmd(None).map_err(|e| format!("step 'fixtures' failed: {e}"))
        })?;
        timed(&mut summary, "layering", || {
            println!("== layering, purity, ui-deps, clippy-copies");
            layering::layering()
                .and_then(|()| layering::purity())
                .and_then(|()| layering::ui_deps())
                .and_then(|()| layering::clippy_copies())
                .map_err(|e| format!("step 'layering' failed:\n{e}"))
        })
    })();
    print_summary(&summary);
    result
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let r = match args.first().map(String::as_str) {
        Some("check") => check(args.iter().any(|a| a == "--fast")),
        Some("skills") => skills_runner(true),
        Some("layering") => layering::layering().map_err(|e| format!("step 'layering' failed:\n{e}")),
        Some("purity") => layering::purity(),
        Some("ui-deps") => layering::ui_deps(),
        Some("clippy-copies") => layering::clippy_copies(),
        Some("fixtures") => {
            let root = args
                .iter()
                .position(|a| a == "--root")
                .and_then(|i| args.get(i + 1))
                .map(PathBuf::from);
            fixtures_cmd(root).map_err(|e| format!("step 'fixtures' failed: {e}"))
        }
        Some("package") => package::package(args.iter().any(|a| a == "--no-build")),
        Some("package-verify") => match args.get(1) {
            Some(z) => package::verify(&PathBuf::from(z)),
            None => Err("usage: cargo xtask package-verify <zip>".into()),
        },
        Some("release-tests") => package::release_tests(&args[1..]),
        Some("profile-backup") => profile_cmd(args.get(1), true),
        Some("profile-diff") => profile_cmd(args.get(1), false),
        _ => Err("usage: cargo xtask check [--fast] | layering | purity | ui-deps | clippy-copies | skills | fixtures [--root <dir>] | profile-backup <dest> | profile-diff <backup> | package [--no-build] | package-verify <zip> | release-tests [-- <test args>]".into()),
    };
    match r {
        Ok(()) => {
            println!("OK");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("FAILED: {e}");
            ExitCode::FAILURE
        }
    }
}
