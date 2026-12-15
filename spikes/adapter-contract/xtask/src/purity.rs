//! `cargo run -p xtask -- purity` and `-- clippy-copies`.
//! Fails when an adapter crate's normal-dependency closure contains a capability-bearing crate,
//! or when its direct dependencies leave the allowlist. Complements clippy.toml (std calls) and
//! deny.toml (direct bans with `wrappers`).
use anyhow::{bail, Result};
use cargo_metadata::{DependencyKind, MetadataCommand};
use std::collections::{BTreeMap, BTreeSet};

const ADAPTER_PREFIX: &str = "ams-adapter-";
const ALLOWED_DIRECT: &[&str] = &["ams-adapter-api", "serde", "serde_json", "toml_edit", "jsonc-parser", "thiserror"];
/// Crates that grant OS, process or network authority. Extend as the first real build shows the closure.
const FORBIDDEN_IN_CLOSURE: &[&str] = &[
    "windows", "windows-sys", "windows-core", "winapi", "libc", "rustix", "cap-std", "cap-primitives",
    "tempfile", "walkdir", "dirs", "known-folders", "tokio", "mio", "socket2", "reqwest", "hyper", "ureq",
];

pub fn run() -> Result<()> {
    // `--filter-platform` is applied on the command line: cargo metadata --filter-platform x86_64-pc-windows-msvc
    let md = MetadataCommand::new().other_options(vec!["--filter-platform".into(), "x86_64-pc-windows-msvc".into()]).exec()?;
    let resolve = md.resolve.as_ref().ok_or_else(|| anyhow::anyhow!("no resolve graph"))?;
    let names: BTreeMap<_, _> = md.packages.iter().map(|p| (&p.id, p.name.as_str())).collect();
    let nodes: BTreeMap<_, _> = resolve.nodes.iter().map(|n| (&n.id, n)).collect();
    let mut failures: Vec<String> = Vec::new();

    for p in md.workspace_packages().into_iter().filter(|p| p.name.starts_with(ADAPTER_PREFIX)) {
        // direct allowlist (normal dependencies only)
        for d in p.dependencies.iter().filter(|d| d.kind == DependencyKind::Normal) {
            if !ALLOWED_DIRECT.contains(&d.name.as_str()) {
                failures.push(format!("{}: direct dependency `{}` is not on the adapter allowlist", p.name, d.name));
            }
        }
        // closure walk over normal edges
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        let mut stack = vec![&p.id];
        while let Some(id) = stack.pop() {
            let Some(node) = nodes.get(id) else { continue };
            for dep in &node.deps {
                if dep.dep_kinds.iter().any(|k| k.kind == DependencyKind::Normal)
                    && let Some(n) = names.get(&dep.pkg)
                    && seen.insert(n)
                {
                    stack.push(&dep.pkg);
                }
            }
        }
        for f in FORBIDDEN_IN_CLOSURE.iter().filter(|f| seen.contains(**f)) {
            failures.push(format!("{}: closure contains capability-bearing crate `{f}`", p.name));
        }
    }
    if failures.is_empty() { println!("purity: ok"); Ok(()) } else { bail!("purity failed:\n{}", failures.join("\n")) }
}

/// The adapter crates each carry their own `clippy.toml` (clippy looks in the crate directory
/// first). They must stay identical; the `ams-adapter-api` copy is the reference.
pub fn clippy_copies() -> Result<()> {
    let md = MetadataCommand::new().no_deps().exec()?;
    let mut copies: Vec<(String, String)> = Vec::new();
    for p in md.workspace_packages().into_iter().filter(|p| p.name.starts_with(ADAPTER_PREFIX)) {
        let Some(dir) = p.manifest_path.parent() else { continue };
        let text = std::fs::read_to_string(dir.join("clippy.toml")).unwrap_or_default();
        copies.push((p.name.to_string(), text));
    }
    let Some((ref_name, reference)) = copies.first().cloned() else { bail!("no adapter crates found") };
    let bad: Vec<String> = copies.iter().filter(|(_, t)| t.is_empty() || *t != reference).map(|(n, _)| format!("{n}: clippy.toml differs from {ref_name} or is missing")).collect();
    if bad.is_empty() {
        println!("clippy-copies: ok ({} crates)", copies.len());
        Ok(())
    } else {
        bail!("clippy-copies failed:\n{}", bad.join("\n"))
    }
}