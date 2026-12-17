//! Layering and purity rules of the product workspace.
//!
//! - `edges`: the allowed internal edges per crate (normal and build edges), the allowed extra
//!   edges of dev-dependencies, and the external crates only one product crate may use.
//! - `purity`: direct-dependency allowlist and forbidden closure for the pure crates.
//! - `ui_deps`: the UI crate depends directly only on `slint`, `ams-view` and `ams-service-api`.
//! - `clippy_copies`: the per-crate `clippy.toml` of every pure crate is an identical copy.
//!
//! The checks read `cargo metadata`; the rule functions take plain data so tests can feed them
//! synthetic graphs.

use std::collections::{BTreeMap, BTreeSet};

use cargo_metadata::{DependencyKind, MetadataCommand};

/// One dependency edge of a workspace crate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dep {
    pub name: String,
    pub kind: DependencyKind,
}

/// A workspace crate and its direct dependencies.
#[derive(Debug, Clone)]
pub struct Pkg {
    pub name: String,
    pub deps: Vec<Dep>,
}

/// The wiring crate: package `agentmindstudio`, binary `ams`.
pub const BIN_PACKAGE: &str = "agentmindstudio";

const ADAPTERS: [&str; 8] = [
    "ams-adapter-codex",
    "ams-adapter-claude-code",
    "ams-adapter-cursor",
    "ams-adapter-cline",
    "ams-adapter-kilo",
    "ams-adapter-kiro",
    "ams-adapter-copilot-cli",
    "ams-adapter-copilot-vscode",
];

/// Product crates the wiring crate may depend on.
const PRODUCT: [&str; 17] = [
    "ams-domain",
    "ams-view",
    "ams-service-api",
    "ams-adapter-api",
    "ams-adapter-codex",
    "ams-adapter-claude-code",
    "ams-adapter-cursor",
    "ams-adapter-cline",
    "ams-adapter-kilo",
    "ams-adapter-kiro",
    "ams-adapter-copilot-cli",
    "ams-adapter-copilot-vscode",
    "ams-registry",
    "ams-core",
    "ams-platform",
    "ams-store",
    "ams-ui",
];

/// Allowed internal edges: crate -> internal crates it may depend on (normal and build edges).
pub fn allowed() -> BTreeMap<&'static str, Vec<&'static str>> {
    let mut m: BTreeMap<&'static str, Vec<&'static str>> = BTreeMap::new();
    m.insert("ams-domain", vec![]);
    m.insert("ams-view", vec![]);
    m.insert("ams-service-api", vec!["ams-view"]);
    m.insert("ams-adapter-api", vec![]);
    for a in ADAPTERS {
        m.insert(a, vec!["ams-adapter-api"]);
    }
    m.insert("ams-registry", vec!["ams-adapter-api"]);
    m.insert(
        "ams-core",
        vec![
            "ams-domain",
            "ams-view",
            "ams-service-api",
            "ams-adapter-api",
            "ams-registry",
        ],
    );
    m.insert(
        "ams-platform",
        vec!["ams-core", "ams-domain", "ams-registry", "ams-adapter-api"],
    );
    m.insert("ams-store", vec!["ams-core", "ams-domain"]);
    m.insert("ams-ui", vec!["ams-view", "ams-service-api"]);
    m.insert(BIN_PACKAGE, PRODUCT.to_vec());
    // Test harness for the adapter contract: library edges are the contract crates, the adapters
    // and the registry are exercised as dev-dependencies.
    m.insert(
        "ams-contract-tests",
        vec!["ams-adapter-api", "ams-service-api", "ams-view"],
    );
    m
}

/// Extra internal edges allowed for dev-dependencies only (test wiring).
pub fn allowed_dev() -> BTreeMap<&'static str, Vec<&'static str>> {
    BTreeMap::from([
        ("ams-store", vec!["ams-platform"]),
        (
            "ams-contract-tests",
            vec![
                "ams-adapter-codex",
                "ams-adapter-claude-code",
                "ams-adapter-cursor",
                "ams-adapter-cline",
                "ams-adapter-kilo",
                "ams-adapter-kiro",
                "ams-adapter-copilot-cli",
                "ams-adapter-copilot-vscode",
                "ams-registry",
                "ams-core",
            ],
        ),
    ])
}

/// External crates only the named product crates may depend on directly.
pub fn exclusive() -> Vec<(&'static str, Vec<&'static str>)> {
    vec![
        ("windows", vec!["ams-platform"]),
        ("windows-sys", vec!["ams-platform"]),
        ("cap-std", vec!["ams-platform"]),
        ("cap-fs-ext", vec!["ams-platform"]),
        ("process-wrap", vec!["ams-platform"]),
        ("ureq", vec!["ams-platform"]),
        ("rusqlite", vec!["ams-store"]),
        ("slint", vec!["ams-ui"]),
        ("slint-build", vec!["ams-ui"]),
        ("i-slint-backend-testing", vec!["ams-ui"]),
    ]
}

/// Checks the internal edges and the exclusive external crates. Returns one line per violation.
pub fn check_edges(pkgs: &[Pkg]) -> Vec<String> {
    let members: BTreeSet<&str> = pkgs.iter().map(|p| p.name.as_str()).collect();
    let allow = allowed();
    let allow_dev = allowed_dev();
    let ex = exclusive();
    let mut errors = Vec::new();
    for p in pkgs {
        let name = p.name.as_str();
        if name == "xtask" {
            continue;
        }
        let ok = allow.get(name);
        let ok_dev = allow_dev.get(name);
        for d in &p.deps {
            let dn = d.name.as_str();
            if members.contains(dn) && dn != "xtask" {
                let in_main = ok.is_some_and(|l| l.contains(&dn));
                let in_dev = ok_dev.is_some_and(|l| l.contains(&dn));
                let allowed = match d.kind {
                    DependencyKind::Development => in_main || in_dev,
                    _ => in_main,
                };
                if !allowed {
                    errors.push(format!("forbidden edge: {name} -> {dn} ({:?})", d.kind));
                }
            }
            for (ext, owners) in &ex {
                if dn == *ext && !owners.contains(&name) {
                    errors.push(format!(
                        "forbidden edge: {name} -> {ext} (only {owners:?} may depend on it)"
                    ));
                }
            }
        }
    }
    errors
}

fn load_packages() -> Result<(Vec<Pkg>, cargo_metadata::Metadata), String> {
    let md = MetadataCommand::new()
        .no_deps()
        .exec()
        .map_err(|e| e.to_string())?;
    let pkgs = md
        .workspace_packages()
        .iter()
        .map(|p| Pkg {
            name: p.name.to_string(),
            deps: p
                .dependencies
                .iter()
                .map(|d| Dep {
                    name: d.name.clone(),
                    kind: d.kind,
                })
                .collect(),
        })
        .collect();
    Ok((pkgs, md))
}

/// `cargo xtask layering`.
pub fn layering() -> Result<(), String> {
    let (pkgs, _) = load_packages()?;
    let errors = check_edges(&pkgs);
    if errors.is_empty() {
        println!("layering: ok ({} crates)", pkgs.len());
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

// ---------------------------------------------------------------- purity

/// Crates whose direct normal dependencies are limited to an allowlist (the adapters).
const ADAPTER_PREFIX: &str = "ams-adapter-";
const ADAPTER_ALLOWED_DIRECT: &[&str] = &[
    "ams-adapter-api",
    "serde",
    "serde_json",
    "toml_edit",
    "jsonc-parser",
    "saphyr",
    "thiserror",
];
/// Crates whose normal-dependency closure must hold no capability-bearing crate.
const PURE_CLOSURE: &[&str] = &[
    "ams-domain",
    "ams-view",
    "ams-service-api",
    "ams-registry",
    "ams-core",
];
/// Crates that grant OS, process or network authority.
const FORBIDDEN_IN_CLOSURE: &[&str] = &[
    "windows",
    "windows-sys",
    "windows-core",
    "winapi",
    "libc",
    "rustix",
    "cap-std",
    "cap-primitives",
    "tempfile",
    "walkdir",
    "dirs",
    "known-folders",
    "tokio",
    "mio",
    "socket2",
    "reqwest",
    "hyper",
    "ureq",
    "slint",
];

/// Direct-dependency allowlist of the adapter crates. Returns one line per violation.
pub fn adapter_allowlist_violations(pkgs: &[Pkg]) -> Vec<String> {
    let mut out = Vec::new();
    for p in pkgs.iter().filter(|p| p.name.starts_with(ADAPTER_PREFIX)) {
        for d in p.deps.iter().filter(|d| d.kind == DependencyKind::Normal) {
            if !ADAPTER_ALLOWED_DIRECT.contains(&d.name.as_str()) {
                out.push(format!(
                    "{}: direct dependency `{}` is not on the adapter allowlist",
                    p.name, d.name
                ));
            }
        }
    }
    out
}

/// `cargo xtask purity`: adapter allowlist and the closure of the pure crates.
pub fn purity() -> Result<(), String> {
    let (pkgs, _) = load_packages()?;
    let mut failures = adapter_allowlist_violations(&pkgs);
    let md = MetadataCommand::new()
        .other_options(vec![
            "--filter-platform".into(),
            "x86_64-pc-windows-msvc".into(),
        ])
        .exec()
        .map_err(|e| e.to_string())?;
    let resolve = md
        .resolve
        .as_ref()
        .ok_or("cargo metadata has no resolve graph")?;
    let names: BTreeMap<_, _> = md
        .packages
        .iter()
        .map(|p| (&p.id, p.name.as_str()))
        .collect();
    let nodes: BTreeMap<_, _> = resolve.nodes.iter().map(|n| (&n.id, n)).collect();
    for p in md
        .workspace_packages()
        .into_iter()
        .filter(|p| p.name.starts_with(ADAPTER_PREFIX) || PURE_CLOSURE.contains(&p.name.as_str()))
    {
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        let mut stack = vec![&p.id];
        while let Some(id) = stack.pop() {
            let Some(node) = nodes.get(id) else { continue };
            for dep in &node.deps {
                if dep
                    .dep_kinds
                    .iter()
                    .any(|k| k.kind == DependencyKind::Normal)
                    && let Some(n) = names.get(&dep.pkg)
                    && seen.insert(n)
                {
                    stack.push(&dep.pkg);
                }
            }
        }
        for f in FORBIDDEN_IN_CLOSURE.iter().filter(|f| seen.contains(**f)) {
            failures.push(format!(
                "{}: closure contains capability-bearing crate `{f}`",
                p.name
            ));
        }
    }
    if failures.is_empty() {
        println!("purity: ok");
        Ok(())
    } else {
        Err(format!("purity failed:\n{}", failures.join("\n")))
    }
}

// ---------------------------------------------------------------- UI dependencies

const UI_CRATE: &str = "ams-ui";
// `i-slint-backend-testing` is an optional dependency behind the `headless` feature (test support).
const UI_ALLOWED_NORMAL: &[&str] = &[
    "slint",
    "ams-view",
    "ams-service-api",
    "i-slint-backend-testing",
];
const UI_ALLOWED_BUILD: &[&str] = &["slint-build"];

/// Direct-dependency allowlist of the UI crate. Returns one line per violation.
pub fn ui_dep_violations(pkgs: &[Pkg]) -> Vec<String> {
    let Some(p) = pkgs.iter().find(|p| p.name == UI_CRATE) else {
        return vec![format!("crate `{UI_CRATE}` not found in the workspace")];
    };
    let mut out = Vec::new();
    for d in &p.deps {
        let ok = match d.kind {
            DependencyKind::Normal => UI_ALLOWED_NORMAL.contains(&d.name.as_str()),
            DependencyKind::Build => UI_ALLOWED_BUILD.contains(&d.name.as_str()),
            _ => true,
        };
        if !ok {
            out.push(format!(
                "{UI_CRATE}: direct dependency `{}` ({:?}) is not on the UI allowlist",
                d.name, d.kind
            ));
        }
    }
    out
}

/// `cargo xtask ui-deps`.
pub fn ui_deps() -> Result<(), String> {
    let (pkgs, md) = load_packages()?;
    let mut failures = ui_dep_violations(&pkgs);
    let cfg = md
        .workspace_packages()
        .iter()
        .find(|p| p.name == UI_CRATE)
        .and_then(|p| p.manifest_path.parent().map(|d| d.join("clippy.toml")))
        .and_then(|f| std::fs::read_to_string(f).ok())
        .unwrap_or_default();
    if !cfg.contains("std::fs::read") {
        failures.push(format!(
            "{UI_CRATE}: clippy.toml is missing or does not ban std::fs::read"
        ));
    }
    if failures.is_empty() {
        println!("ui-deps: ok");
        Ok(())
    } else {
        Err(format!("ui-deps failed:\n{}", failures.join("\n")))
    }
}

// ---------------------------------------------------------------- clippy copies

/// Copy groups: the first crate of a group holds the reference text.
fn clippy_groups() -> Vec<(&'static str, Vec<String>)> {
    let mut adapters: Vec<String> = vec![
        "ams-adapter-api".into(),
        "ams-domain".into(),
        "ams-view".into(),
    ];
    adapters.extend(ADAPTERS.iter().map(|s| (*s).to_string()));
    vec![
        ("pure", adapters),
        (
            "core",
            vec![
                "ams-core".into(),
                "ams-registry".into(),
                "ams-service-api".into(),
            ],
        ),
    ]
}

/// Returns the crates whose `clippy.toml` is missing or differs from the reference of its group.
pub fn clippy_copy_violations(texts: &BTreeMap<String, String>) -> Vec<String> {
    let mut out = Vec::new();
    for (_group, crates) in clippy_groups() {
        // Only crates present in the workspace are compared (the layout grows crate by crate).
        let crates: Vec<&String> = crates.iter().filter(|c| texts.contains_key(*c)).collect();
        let Some(ref_name) = crates.first() else {
            continue;
        };
        let reference = &texts[ref_name.as_str()];
        for c in crates.iter().copied() {
            match texts.get(c) {
                Some(t) if !t.is_empty() && t == reference => {}
                _ => out.push(format!(
                    "{c}: clippy.toml differs from {ref_name} or is missing"
                )),
            }
        }
    }
    out
}

/// `cargo xtask clippy-copies`.
pub fn clippy_copies() -> Result<(), String> {
    let (_, md) = load_packages()?;
    let mut texts = BTreeMap::new();
    for p in md.workspace_packages() {
        if let Some(dir) = p.manifest_path.parent() {
            let text = std::fs::read_to_string(dir.join("clippy.toml")).unwrap_or_default();
            texts.insert(p.name.to_string(), text);
        }
    }
    let bad = clippy_copy_violations(&texts);
    if bad.is_empty() {
        println!("clippy-copies: ok");
        Ok(())
    } else {
        Err(format!("clippy-copies failed:\n{}", bad.join("\n")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pkg(name: &str, deps: &[(&str, DependencyKind)]) -> Pkg {
        Pkg {
            name: name.into(),
            deps: deps
                .iter()
                .map(|(n, k)| Dep {
                    name: (*n).into(),
                    kind: *k,
                })
                .collect(),
        }
    }

    fn graph() -> Vec<Pkg> {
        use DependencyKind::{Development as Dev, Normal as N};
        vec![
            pkg("ams-domain", &[]),
            pkg("ams-view", &[]),
            pkg("ams-service-api", &[("ams-view", N)]),
            pkg("ams-adapter-api", &[]),
            pkg("ams-adapter-codex", &[("ams-adapter-api", N)]),
            pkg("ams-registry", &[("ams-adapter-api", N)]),
            pkg(
                "ams-core",
                &[("ams-domain", N), ("ams-view", N), ("ams-registry", N)],
            ),
            pkg("ams-platform", &[("ams-core", N), ("windows", N)]),
            pkg(
                "ams-store",
                &[("ams-core", N), ("rusqlite", N), ("ams-platform", Dev)],
            ),
            pkg("ams-ui", &[("ams-view", N), ("slint", N)]),
            pkg(BIN_PACKAGE, &[("ams-core", N), ("ams-ui", N)]),
        ]
    }

    #[test]
    fn the_product_graph_passes() {
        assert_eq!(check_edges(&graph()), Vec::<String>::new());
    }

    #[test]
    fn windows_in_domain_core_or_adapters_fails() {
        for victim in ["ams-domain", "ams-core", "ams-adapter-codex", "ams-store"] {
            let mut g = graph();
            let p = g.iter_mut().find(|p| p.name == victim).unwrap();
            p.deps.push(Dep {
                name: "windows".into(),
                kind: DependencyKind::Normal,
            });
            let errors = check_edges(&g);
            assert!(
                errors
                    .iter()
                    .any(|e| e.contains(victim) && e.contains("windows")),
                "{victim}: {errors:?}"
            );
        }
    }

    #[test]
    fn slint_outside_the_ui_crate_fails() {
        for victim in [
            "ams-domain",
            "ams-core",
            "ams-adapter-codex",
            "ams-platform",
        ] {
            let mut g = graph();
            let p = g.iter_mut().find(|p| p.name == victim).unwrap();
            p.deps.push(Dep {
                name: "slint".into(),
                kind: DependencyKind::Normal,
            });
            assert!(
                check_edges(&g)
                    .iter()
                    .any(|e| e.contains(victim) && e.contains("slint")),
                "{victim}"
            );
        }
    }

    #[test]
    fn the_ui_reaches_the_application_only_through_the_service_api() {
        for forbidden in [
            "ams-core",
            "ams-domain",
            "ams-store",
            "ams-platform",
            "ams-registry",
        ] {
            let mut g = graph();
            let p = g.iter_mut().find(|p| p.name == "ams-ui").unwrap();
            p.deps.push(Dep {
                name: forbidden.into(),
                kind: DependencyKind::Normal,
            });
            assert!(
                check_edges(&g)
                    .iter()
                    .any(|e| e.contains("ams-ui") && e.contains(forbidden)),
                "{forbidden}"
            );
            assert!(
                ui_dep_violations(&g).iter().any(|e| e.contains(forbidden)),
                "{forbidden}"
            );
        }
    }

    #[test]
    fn adapters_may_depend_only_on_the_adapter_api() {
        let mut g = graph();
        let p = g
            .iter_mut()
            .find(|p| p.name == "ams-adapter-codex")
            .unwrap();
        p.deps.push(Dep {
            name: "ams-core".into(),
            kind: DependencyKind::Normal,
        });
        p.deps.push(Dep {
            name: "tempfile".into(),
            kind: DependencyKind::Normal,
        });
        assert!(check_edges(&g).iter().any(|e| e.contains("ams-core")));
        assert!(
            adapter_allowlist_violations(&g)
                .iter()
                .any(|e| e.contains("tempfile"))
        );
    }

    #[test]
    fn a_dev_edge_from_store_to_platform_is_allowed_but_a_normal_one_is_not() {
        let mut g = graph();
        let p = g.iter_mut().find(|p| p.name == "ams-store").unwrap();
        p.deps.retain(|d| d.name != "ams-platform");
        p.deps.push(Dep {
            name: "ams-platform".into(),
            kind: DependencyKind::Normal,
        });
        assert!(
            check_edges(&g)
                .iter()
                .any(|e| e.contains("ams-store -> ams-platform"))
        );
    }

    #[test]
    fn clippy_copies_must_match_their_reference() {
        let mut texts: BTreeMap<String, String> = BTreeMap::new();
        for (_, crates) in clippy_groups() {
            for c in crates {
                texts.insert(c, "same".into());
            }
        }
        assert!(clippy_copy_violations(&texts).is_empty());
        texts.insert("ams-adapter-codex".into(), "different".into());
        assert_eq!(clippy_copy_violations(&texts).len(), 1);
    }
}
