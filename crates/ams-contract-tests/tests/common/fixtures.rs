#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Harness for the fixture-driven read tests: loads a case directory of `fixtures/clients` (read
//! only) into fake filesystems laid out like a user profile, runs the real read service over all
//! five adapters, and summarizes the inventory for one client as stable text.
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use ams_adapter_api::model::{ParseState, SourceId};
use ams_adapter_api::tokens::EnvSnapshot;
use ams_core::inventory::{
    FingerprintView, Inventory, Item, ItemBody, Source, TransportKind, Visibility,
};
use ams_core::link::LinkFs;
use ams_core::ports::{FakeFs, FsPort};
use ams_core::process::CancelToken;
use ams_core::scan::{FsRoot, Limits, ReadService};
use ams_registry::Registry;
use ams_registry::custom::CustomPaths;

pub const HOME: &str = r"C:\Users\test";
pub const APPDATA: &str = r"C:\Users\test\AppData\Roaming";
pub const CUSTOM_BASE: &str = r"C:\custom";

pub fn env() -> EnvSnapshot {
    EnvSnapshot::new(Some(HOME), Some(APPDATA), &[])
}

pub fn registry() -> Registry {
    Registry::new(&[
        ams_adapter_codex::register,
        ams_adapter_kilo::register,
        ams_adapter_kiro::register,
        ams_adapter_copilot_cli::register,
        ams_adapter_copilot_vscode::register,
    ])
    .map_err(|f| format!("{f:?}"))
    .unwrap()
}

pub fn fixtures_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .map(PathBuf::from)
        .unwrap_or_default()
        .join("fixtures")
        .join("clients")
}

/// Every file below `dir` as (path relative to `dir` with `/`, bytes), sorted.
pub fn load_dir(dir: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for e in rd.filter_map(Result::ok) {
            let p = e.path();
            if p.is_dir() {
                walk(base, &p, out);
            } else if let Ok(b) = std::fs::read(&p) {
                let rel = p
                    .strip_prefix(base)
                    .map(|r| r.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_default();
                out.push((rel, b));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

pub fn case_files(client: &str, artefact: &str, case: &str) -> Vec<(String, Vec<u8>)> {
    load_dir(
        &fixtures_root()
            .join(client)
            .join(artefact)
            .join("cases")
            .join(case),
    )
}

/// Where a case file lives in the fake user profile. Folders `project-layer` and
/// `layer-workspace` are the closer layer and go to the custom base.
pub fn place(rel: &str) -> (bool, String) {
    let (top, rest) = rel.split_once('/').unwrap_or((rel, ""));
    match top {
        "home" => (false, rest.to_owned()),
        "appdata" => (false, format!("AppData/Roaming/{rest}")),
        "codex-home" => (false, format!(".codex/{rest}")),
        "kiro-home" => (false, format!(".kiro/{rest}")),
        "copilot-home" => (false, format!(".copilot/{rest}")),
        _ => (true, rel.to_owned()),
    }
}

/// Test wiring of the closer layer: some clients keep their project layer in a file with another
/// name than the user file (Copilot CLI `.mcp.json`, VS Code `.vscode/mcp.json`). The custom
/// root models that layer, so the file is moved to the name the user root uses.
fn relocate_closer(rel: &str) -> String {
    rel.replace("/.mcp.json", "/mcp-config.json")
        .replace("/.vscode/mcp.json", "/Code/User/mcp.json")
        .replace("/.kilo/kilo.jsonc", "/.config/kilo/kilo.jsonc")
}

pub struct Scan {
    pub inv: Inventory,
    pub fs_digest_before: String,
    pub fs_digest_after: String,
}

/// Scans a set of case files with all five adapters. `closer` names the folder (for example
/// `project-layer`) that is added as a custom path of `closer_adapter`.
pub fn scan_files(
    files: &[(String, Vec<u8>)],
    links: &[&str],
    closer: Option<(&str, &str)>,
) -> Scan {
    let reg = registry();
    let a = FakeFs::new();
    let b = FakeFs::new();
    for (rel, bytes) in files {
        let (is_closer, p) = place(rel);
        let target = if is_closer { &b } else { &a };
        let p = if is_closer { relocate_closer(&p) } else { p };
        target.write_new(&p, bytes).unwrap();
    }
    let before = format!("{}{}", a.digest().unwrap(), b.digest().unwrap());
    let roots = vec![
        FsRoot {
            base: HOME.into(),
            fs: LinkFs::new(a, links),
        },
        FsRoot {
            base: CUSTOM_BASE.into(),
            fs: LinkFs::new(b, &[]),
        },
    ];
    let mut custom = CustomPaths::new();
    if let Some((adapter, dir)) = closer {
        custom
            .add(&reg, adapter, &format!(r"{CUSTOM_BASE}\{dir}"), dir)
            .unwrap();
    }
    let svc = ReadService::new(&reg, roots, Limits::default());
    let inv = svc.scan(&env(), custom.as_slice(), &CancelToken::default());
    let after = format!("{}{}", svc_digest(&svc, 0), svc_digest(&svc, 1));
    Scan {
        inv,
        fs_digest_before: before,
        fs_digest_after: after,
    }
}

fn svc_digest(svc: &ReadService<'_, LinkFs<FakeFs>>, i: usize) -> String {
    svc.roots()[i].fs.inner().digest().unwrap()
}

pub fn scan_case(client: &str, artefact: &str, case: &str, closer: Option<(&str, &str)>) -> Scan {
    scan_files(&case_files(client, artefact, case), &[], closer)
}

// ---- summary ------------------------------------------------------------------------------

fn join<T: std::fmt::Debug>(v: &[T]) -> String {
    v.iter()
        .map(|x| format!("{x:?}"))
        .collect::<Vec<_>>()
        .join(",")
}

fn source_line(s: &Source) -> String {
    let surfaces: std::collections::BTreeSet<&str> =
        s.consumers.iter().map(|c| c.surface.0.as_str()).collect();
    format!(
        "source {} layer={} shape={:?} state={:?} linked={} notes=[{}] surfaces=[{}]{}",
        s.token_path.as_deref().unwrap_or(&s.path),
        s.layer.name,
        s.shape,
        s.state,
        s.linked,
        join(&s.notes),
        surfaces.into_iter().collect::<Vec<_>>().join(","),
        if s.ambiguous_with.is_empty() {
            String::new()
        } else {
            format!(" ambiguous_with={}", s.ambiguous_with.join(";"))
        }
    )
}

fn item_line(it: &Item) -> String {
    let surfaces: Vec<&str> = it.surfaces.iter().map(|s| s.0.as_str()).collect();
    let vis: Vec<String> = it
        .visibility
        .iter()
        .map(|v| {
            let w = match v.visibility {
                Visibility::Effective => "effective".to_owned(),
                Visibility::Shadowed { by } => format!("shadowed-by-{}", by.0),
                Visibility::Contested => "contested".to_owned(),
            };
            format!("{}:{w}", v.surface.0)
        })
        .collect();
    let head = format!(
        "{:?} {} #{} entry={:?} layer={} state={:?} conf={:?} linked={} ro={} notes=[{}] surfaces=[{}] vis=[{}]",
        it.kind,
        it.name,
        it.id.0,
        it.entry,
        it.layer.name,
        it.state,
        it.confidence,
        it.linked,
        it.read_only,
        join(&it.notes),
        surfaces.join(","),
        vis.join(",")
    );
    let body = match &it.body {
        ItemBody::Mcp(m) => {
            let fp = match &m.fingerprint {
                FingerprintView::Computed { quality, hash, .. } => {
                    format!("{quality:?}:{}", &hash[..8])
                }
                FingerprintView::Unfingerprintable(u) => format!("{u:?}"),
            };
            let target = match m.transport {
                TransportKind::Remote => m
                    .endpoint
                    .as_ref()
                    .map(|e| e.as_str().to_owned())
                    .unwrap_or_default(),
                TransportKind::Local => {
                    let args: Vec<&str> = m.args.iter().map(|a| a.as_str()).collect();
                    format!(
                        "{} {}",
                        m.command.as_ref().map(|c| c.as_str()).unwrap_or_default(),
                        args.join(" ")
                    )
                }
            };
            let creds: Vec<String> = m
                .credential_refs
                .iter()
                .map(|c| format!("{:?}:{}", c.form, c.name))
                .collect();
            format!(
                "  {:?} {} enabled={:?} creds=[{}] unknown=[{}] fp={} cred_in_url={}",
                m.transport,
                target.trim(),
                m.enabled,
                creds.join(","),
                m.unknown_fields.join(","),
                fp,
                m.credential_in_url
            )
        }
        ItemBody::Skill(s) => format!(
            "  skill name={:?} dir={} desc={} unknown=[{}]",
            s.name.as_ref().map(|n| n.as_str()),
            s.dir_name.as_str(),
            s.description.as_ref().map_or("none", |_| "present"),
            s.unknown_fields.join(",")
        ),
        ItemBody::Instruction(i) => format!(
            "  instruction title={} activation={:?} precedence={:?} selected={:?}",
            i.title.as_str(),
            i.activation,
            i.precedence,
            i.selected
        ),
    };
    format!("item {head}\n{body}")
}

/// Stable text of everything the inventory knows about one adapter.
pub fn summary(inv: &Inventory, adapter: &str) -> String {
    let mut out = String::new();
    for s in inv
        .sources
        .iter()
        .filter(|s| s.consumers.iter().any(|c| c.adapter.0 == adapter))
        .filter(|s| s.state != ParseState::NotFound || !s.notes.is_empty())
    {
        let _ = writeln!(out, "{}", source_line(s));
    }
    let mine: Vec<&Item> = inv
        .items
        .iter()
        .filter(|i| i.adapters.iter().any(|a| a.0 == adapter))
        .collect();
    for it in &mine {
        let _ = writeln!(out, "{}", item_line(it));
    }
    for r in &inv.relations {
        let a = inv.item(r.a).unwrap();
        let b = inv.item(r.b).unwrap();
        if a.adapters.iter().any(|x| x.0 == adapter) || b.adapters.iter().any(|x| x.0 == adapter) {
            let _ = writeln!(out, "relation {:?} #{} ~ #{}", r.kind, r.a.0, r.b.0);
        }
    }
    for d in inv
        .diagnostics
        .iter()
        .filter(|d| d.adapter.as_ref().is_none_or(|a| a.0 == adapter))
    {
        let _ = writeln!(
            out,
            "diag {} decl={} entry={} pos={:?}",
            d.code.as_str(),
            d.decl.as_ref().map_or("-", |x| x.0.as_str()),
            d.entry,
            d.position
        );
    }
    out
}

pub fn source_state(inv: &Inventory, decl: &str, layer: &str) -> Option<ParseState> {
    inv.sources
        .iter()
        .find(|s| {
            s.layer.name == layer && s.consumers.iter().any(|c| c.decl == SourceId(decl.into()))
        })
        .map(|s| s.state)
}
