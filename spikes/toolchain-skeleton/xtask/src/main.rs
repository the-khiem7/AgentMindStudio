//! Single automation entry: `cargo xtask check [--fast]`, `cargo xtask layering`,
//! `cargo xtask skills` and `cargo xtask fixtures [--root <dir>]`.
#![allow(clippy::print_stdout, clippy::print_stderr)]

mod fixtures;
mod secrets;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::process::{Command, ExitCode};

/// Allowed internal edges: crate -> internal crates it may depend on (normal and build edges).
fn allowed() -> BTreeMap<&'static str, &'static [&'static str]> {
    BTreeMap::from([
        ("ams-domain", &[][..]),
        ("ams-view", &[][..]),
        ("ams-core", &["ams-domain", "ams-view"][..]),
        ("ams-adapters", &["ams-domain"][..]),
        ("ams-platform", &["ams-core", "ams-domain"][..]),
        ("ams-store", &["ams-core", "ams-domain"][..]),
        ("ams-ui", &["ams-view"][..]),
        (
            "agentmindstudio",
            &[
                "ams-domain",
                "ams-view",
                "ams-core",
                "ams-adapters",
                "ams-platform",
                "ams-store",
                "ams-ui",
            ][..],
        ),
    ])
}

/// External crates only one product crate may use.
fn exclusive() -> [(&'static str, &'static [&'static str]); 2] {
    [("windows", &["ams-platform"]), ("slint", &["ams-ui"])]
}

fn layering() -> Result<(), String> {
    let md = cargo_metadata::MetadataCommand::new()
        .exec()
        .map_err(|e| e.to_string())?;
    let members: BTreeSet<String> = md
        .workspace_packages()
        .iter()
        .map(|p| p.name.to_string())
        .collect();
    let allow = allowed();
    let mut errors = Vec::new();
    for p in md.workspace_packages() {
        let name = p.name.as_str();
        if name == "xtask" {
            continue;
        }
        let ok = allow.get(name).copied().unwrap_or(&[]);
        for d in &p.dependencies {
            let dn = d.name.as_str();
            if members.contains(dn) && dn != "xtask" && !ok.contains(&dn) {
                errors.push(format!("forbidden edge: {name} -> {dn}"));
            }
            for (ext, owners) in exclusive() {
                if dn == ext && !owners.contains(&name) {
                    errors.push(format!("forbidden edge: {name} -> {ext} (only {owners:?})"));
                }
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

/// Fixtures verifier plus secret scan (AMS-Q59, GT-04).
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

/// Pinned skills runner contract test and package gate tests (AMS-D60, GT-08). The probe workspace sits next to
/// this skeleton under `spikes/`; the call runs inside it so its own manifest, lock file and config apply.
/// A drift of the runner pin, JSON shape, lock shape or staging layout fails the contract test and this step.
fn skills_runner() -> Result<(), String> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|skeleton| skeleton.parent())
        .map(|spikes| spikes.join("skills-runner"))
        .ok_or("cannot locate the skills-runner workspace")?;
    if !dir.join("Cargo.toml").is_file() {
        return Err(format!("no skills-runner workspace at {}", dir.display()));
    }
    println!("== skills-runner: cargo test --release --locked (contract, gate, update tests)");
    match Command::new("cargo")
        .args(["test", "--release", "--locked"])
        .current_dir(&dir)
        .status()
    {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => Err(format!("step 'skills-runner' failed with {s}")),
        Err(e) => Err(format!("step 'skills-runner' could not start: {e}")),
    }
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

fn check(fast: bool) -> Result<(), String> {
    run("fmt", &["fmt", "--all", "--", "--check"], &[])?;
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
    )?;
    run(
        "nextest",
        &["nextest", "run", "--workspace", "--locked"],
        &[("INSTA_UPDATE", "no")],
    )?;
    run(
        "doctest",
        &["test", "--workspace", "--doc", "--locked"],
        &[],
    )?;
    skills_runner()?;
    if !fast {
        run("deny", &["deny", "--locked", "check"], &[])?;
    }
    println!("== fixtures");
    fixtures_cmd(None).map_err(|e| format!("step 'fixtures' failed: {e}"))?;
    println!("== layering");
    layering().map_err(|e| format!("step 'layering' failed:\n{e}"))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let r = match args.first().map(String::as_str) {
        Some("check") => check(args.iter().any(|a| a == "--fast")),
        Some("skills") => skills_runner(),
        Some("layering") => layering().map_err(|e| format!("step 'layering' failed:\n{e}")),
        Some("fixtures") => {
            let root = args
                .iter()
                .position(|a| a == "--root")
                .and_then(|i| args.get(i + 1))
                .map(PathBuf::from);
            fixtures_cmd(root).map_err(|e| format!("step 'fixtures' failed: {e}"))
        }
        _ => Err(
            "usage: cargo xtask check [--fast] | layering | skills | fixtures [--root <dir>]"
                .into(),
        ),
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
