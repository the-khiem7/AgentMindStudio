//! `cargo xtask profile-backup <dest>` and `cargo xtask profile-diff <backup>`: a copy of the client
//! files AMS reads, taken before an owner-run check that starts a real client, and the list of what
//! changed afterwards, so the run can be checked and rolled back by hand.
//!
//! * The backup holds exactly the files and folders the adapters read (their source templates):
//!   the user config of each client, its skills and rules folders, and the instruction files. It
//!   holds no client history, no login file and nothing else of a client's own state. A config file
//!   can hold credential values the user typed, so the backup folder is as private as the profile.
//! * Folders the adapters only list for a version (the VS Code extensions folder, the npm package
//!   of the Codex CLI) are recorded as names, or as the one `package.json`, never as a tree.
//! * The destination must not exist or must be empty, and must not lie inside a backed-up folder.
//! * `profile-diff` reads the live profile and the backup and prints names only: `changed`,
//!   `removed` and `new` files, and extension names that appeared or went away. It writes nothing.
//!   To roll a file back, copy it from `<backup>\files\<n>\...` to the path the manifest names.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

/// One thing the adapters read, by the token the descriptors use.
#[derive(Clone, Copy, Debug)]
enum Item {
    /// A file or a folder, copied whole (folders as a tree).
    Path(&'static str),
    /// The names inside a folder that start with one of the prefixes, recorded and not copied.
    Names(&'static str, &'static [&'static str]),
}

/// Everything AMS reads from a client profile (the `template` of each source and each install
/// probe in the adapter descriptors, one entry for each distinct place).
const ITEMS: [Item; 22] = [
    Item::Path("$CODEX_HOME/config.toml"),
    Item::Path("$CODEX_HOME/AGENTS.md"),
    Item::Path("$CODEX_HOME/AGENTS.override.md"),
    Item::Path("$KIRO_HOME/settings/mcp.json"),
    Item::Path("$KIRO_HOME/skills"),
    Item::Path("$KIRO_HOME/steering"),
    Item::Path("$COPILOT_HOME/mcp-config.json"),
    Item::Path("$COPILOT_HOME/copilot-instructions.md"),
    Item::Path("$COPILOT_HOME/instructions"),
    Item::Path("$COPILOT_HOME/skills"),
    Item::Path("$HOME/.agents/skills"),
    Item::Path("$HOME/.claude/skills"),
    Item::Path("$HOME/.copilot/skills"),
    Item::Path("$HOME/.config/kilo/kilo.json"),
    Item::Path("$HOME/.config/kilo/kilo.jsonc"),
    Item::Path("$HOME/.kilo/skills"),
    Item::Path("$HOME/.kilocode/rules"),
    Item::Path("$HOME/.kilocode/skills"),
    Item::Path("$APPDATA/Code/User/mcp.json"),
    Item::Path("$APPDATA/Code/User/globalStorage/storage.json"),
    Item::Path("$APPDATA/Code/User/prompts"),
    Item::Path("$APPDATA/npm/node_modules/@openai/codex/package.json"),
];

/// Folders whose entry names carry a client version.
const NAME_ITEMS: [Item; 1] = [Item::Names(
    "$HOME/.vscode/extensions",
    &["kilocode.kilo-code-", "openai.chatgpt-", "github.copilot"],
)];

/// Largest single file copied. A larger one is listed as skipped.
const MAX_FILE: u64 = 16 * 1024 * 1024;

/// The folders the tokens stand for.
#[derive(Clone, Debug)]
pub struct Env {
    pub home: PathBuf,
    pub appdata: PathBuf,
    pub codex_home: PathBuf,
    pub kiro_home: PathBuf,
    pub copilot_home: PathBuf,
}

impl Env {
    /// The profile of the current user, with the override variables the clients honour.
    pub fn from_process() -> Result<Self, String> {
        let var = |k: &str| std::env::var_os(k).map(PathBuf::from);
        let home = var("USERPROFILE").ok_or("USERPROFILE is not set")?;
        let appdata = var("APPDATA").unwrap_or_else(|| home.join("AppData").join("Roaming"));
        Ok(Self {
            codex_home: var("CODEX_HOME").unwrap_or_else(|| home.join(".codex")),
            kiro_home: var("KIRO_HOME").unwrap_or_else(|| home.join(".kiro")),
            copilot_home: var("COPILOT_HOME").unwrap_or_else(|| home.join(".copilot")),
            home,
            appdata,
        })
    }

    fn resolve(&self, token: &str) -> PathBuf {
        let (base, rest) = if let Some(r) = token.strip_prefix("$CODEX_HOME") {
            (&self.codex_home, r)
        } else if let Some(r) = token.strip_prefix("$KIRO_HOME") {
            (&self.kiro_home, r)
        } else if let Some(r) = token.strip_prefix("$COPILOT_HOME") {
            (&self.copilot_home, r)
        } else if let Some(r) = token.strip_prefix("$APPDATA") {
            (&self.appdata, r)
        } else if let Some(r) = token.strip_prefix("$HOME") {
            (&self.home, r)
        } else {
            return PathBuf::from(token);
        };
        let mut p = base.clone();
        for part in rest.split('/').filter(|s| !s.is_empty()) {
            p.push(part);
        }
        p
    }
}

fn token_of(item: &Item) -> &'static str {
    match item {
        Item::Path(t) | Item::Names(t, _) => t,
    }
}

/// Files below `dir` as `(relative path with /, length)`, sorted. Links are not followed.
fn walk(dir: &Path) -> Vec<(String, u64)> {
    fn go(base: &Path, dir: &Path, out: &mut Vec<(String, u64)>) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            let p = e.path();
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                go(base, &p, out);
            } else if let (Ok(rel), Ok(md)) = (p.strip_prefix(base), e.metadata()) {
                out.push((rel.to_string_lossy().replace('\\', "/"), md.len()));
            }
        }
    }
    let mut out = Vec::new();
    go(dir, dir, &mut out);
    out.sort();
    out
}

fn names(dir: &Path, prefixes: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| {
            let l = n.to_lowercase();
            prefixes.iter().any(|p| l.starts_with(p))
        })
        .collect();
    v.sort();
    v
}

fn copy_file(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("cannot create a backup folder: {e}"))?;
    }
    fs::copy(from, to)
        .map(|_| ())
        .map_err(|e| format!("cannot copy a file: {e}"))
}

fn inside(path: &Path, folder: &Path) -> bool {
    let p = path.to_string_lossy().to_lowercase().replace('\\', "/");
    let f = folder.to_string_lossy().to_lowercase().replace('\\', "/");
    p == f || p.starts_with(&format!("{}/", f.trim_end_matches('/')))
}

/// Copies what AMS reads into `dest`. Returns the lines to print.
pub fn backup(env: &Env, dest: &Path) -> Result<Vec<String>, String> {
    if dest.exists() && fs::read_dir(dest).map_or(true, |mut r| r.next().is_some()) {
        return Err("the destination exists and is not an empty folder".into());
    }
    for item in ITEMS.iter().chain(NAME_ITEMS.iter()) {
        let root = env.resolve(token_of(item));
        if inside(dest, &root) {
            return Err(format!(
                "the destination lies inside {}: choose a folder outside the client folders",
                token_of(item)
            ));
        }
    }
    fs::create_dir_all(dest).map_err(|e| format!("cannot create the destination: {e}"))?;
    let mut entries = Vec::new();
    let mut lines = Vec::new();
    let (mut files, mut bytes, mut skipped) = (0u64, 0u64, 0u64);
    for (i, item) in ITEMS.iter().chain(NAME_ITEMS.iter()).enumerate() {
        let token = token_of(item);
        let live = env.resolve(token);
        let slot = dest.join("files").join(format!("{i:02}"));
        match item {
            Item::Names(_, prefixes) => {
                let list = names(&live, prefixes);
                lines.push(format!("names  {token}: {} entr(ies)", list.len()));
                entries.push(json!({ "token": token, "kind": "names", "names": list }));
            }
            Item::Path(_) => {
                let Ok(md) = fs::symlink_metadata(&live) else {
                    lines.push(format!("absent {token}"));
                    entries.push(json!({ "token": token, "kind": "absent" }));
                    continue;
                };
                if md.is_dir() {
                    let mut listed = Vec::new();
                    for (rel, len) in walk(&live) {
                        if len > MAX_FILE {
                            skipped += 1;
                            listed.push(json!({ "rel": rel, "len": len, "copied": false }));
                            continue;
                        }
                        copy_file(&live.join(rel.replace('/', "\\")), &slot.join(&rel))?;
                        files += 1;
                        bytes += len;
                        listed.push(json!({ "rel": rel, "len": len, "copied": true }));
                    }
                    lines.push(format!("folder {token}: {} file(s)", listed.len()));
                    entries.push(
                        json!({ "token": token, "kind": "folder", "slot": i, "files": listed }),
                    );
                } else if md.is_file() {
                    if md.len() > MAX_FILE {
                        skipped += 1;
                        lines.push(format!("skip   {token}: larger than the copy limit"));
                        entries.push(json!({ "token": token, "kind": "file", "slot": i, "len": md.len(), "copied": false }));
                        continue;
                    }
                    copy_file(&live, &slot.join("file"))?;
                    files += 1;
                    bytes += md.len();
                    lines.push(format!("file   {token}"));
                    entries.push(json!({ "token": token, "kind": "file", "slot": i, "len": md.len(), "copied": true }));
                } else {
                    lines.push(format!("skip   {token}: not a file or a folder"));
                    entries.push(json!({ "token": token, "kind": "absent" }));
                }
            }
        }
    }
    let manifest = json!({ "format": 1, "entries": entries });
    fs::write(
        dest.join("profile-backup.json"),
        serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("cannot write the manifest: {e}"))?;
    lines.push(format!(
        "backup done: {files} file(s), {bytes} byte(s), {skipped} skipped, manifest profile-backup.json"
    ));
    Ok(lines)
}

fn read_manifest(backup: &Path) -> Result<Vec<Value>, String> {
    let bytes = fs::read(backup.join("profile-backup.json"))
        .map_err(|_| "no profile-backup.json in that folder".to_owned())?;
    let v: Value =
        serde_json::from_slice(&bytes).map_err(|_| "the manifest is not valid".to_owned())?;
    v.get("entries")
        .and_then(Value::as_array)
        .cloned()
        .ok_or_else(|| "the manifest has no entries".to_owned())
}

/// What changed in the live profile since `backup`. Names only; nothing is written.
pub fn diff(env: &Env, backup: &Path) -> Result<Vec<String>, String> {
    let entries = read_manifest(backup)?;
    let mut out = Vec::new();
    let mut count = 0usize;
    for e in &entries {
        let token = e.get("token").and_then(Value::as_str).unwrap_or("?");
        let kind = e.get("kind").and_then(Value::as_str).unwrap_or("");
        let live = env.resolve(token);
        let slot = e
            .get("slot")
            .and_then(Value::as_u64)
            .map(|i| backup.join("files").join(format!("{i:02}")));
        match kind {
            "names" => {
                let before: BTreeSet<String> = e
                    .get("names")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect();
                let prefixes: &[&str] = NAME_ITEMS
                    .iter()
                    .find_map(|n| match n {
                        Item::Names(t, p) if *t == token => Some(*p),
                        _ => None,
                    })
                    .unwrap_or(&[]);
                let now: BTreeSet<String> = names(&live, prefixes).into_iter().collect();
                for n in now.difference(&before) {
                    out.push(format!("new     {token}/{n}"));
                    count += 1;
                }
                for n in before.difference(&now) {
                    out.push(format!("removed {token}/{n}"));
                    count += 1;
                }
            }
            "absent" => {
                if fs::symlink_metadata(&live).is_ok() {
                    out.push(format!("new     {token}"));
                    count += 1;
                }
            }
            "file" => {
                let copied = e.get("copied").and_then(Value::as_bool).unwrap_or(false);
                match (fs::read(&live), slot, copied) {
                    (Err(_), _, _) => {
                        out.push(format!("removed {token}"));
                        count += 1;
                    }
                    (Ok(now), Some(s), true) => {
                        if fs::read(s.join("file")).ok().as_deref() != Some(now.as_slice()) {
                            out.push(format!("changed {token}"));
                            count += 1;
                        }
                    }
                    (Ok(_), _, _) => {}
                }
            }
            "folder" => {
                let Some(slot) = slot else { continue };
                let before: BTreeMap<String, bool> = e
                    .get("files")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|f| {
                        Some((
                            f.get("rel")?.as_str()?.to_owned(),
                            f.get("copied").and_then(Value::as_bool).unwrap_or(false),
                        ))
                    })
                    .collect();
                let now: BTreeMap<String, u64> = walk(&live).into_iter().collect();
                for (rel, copied) in &before {
                    match fs::read(live.join(rel.replace('/', "\\"))) {
                        Err(_) => {
                            out.push(format!("removed {token}/{rel}"));
                            count += 1;
                        }
                        Ok(bytes) if *copied => {
                            if fs::read(slot.join(rel)).ok().as_deref() != Some(bytes.as_slice()) {
                                out.push(format!("changed {token}/{rel}"));
                                count += 1;
                            }
                        }
                        Ok(_) => {}
                    }
                }
                for rel in now.keys().filter(|r| !before.contains_key(*r)) {
                    out.push(format!("new     {token}/{rel}"));
                    count += 1;
                }
            }
            _ => {}
        }
    }
    if count == 0 {
        out.push("no change since the backup".to_owned());
    } else {
        out.push(format!(
            "{count} difference(s). A changed or removed file is rolled back by copying it from {}\\files\\<n>\\ to the path the token names; a new file is deleted by hand.",
            backup.display()
        ));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use assert_fs::TempDir;

    fn env_in(t: &Path) -> Env {
        let home = t.join("home");
        Env {
            appdata: home.join("AppData").join("Roaming"),
            codex_home: home.join(".codex"),
            kiro_home: home.join(".kiro"),
            copilot_home: home.join(".copilot"),
            home,
        }
    }

    fn put(p: &Path, text: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    fn profile(env: &Env) {
        put(&env.codex_home.join("config.toml"), "model = \"x\"\n");
        put(&env.codex_home.join("auth.json"), "SECRET-LOGIN");
        put(&env.codex_home.join("sessions").join("log.txt"), "history");
        put(&env.kiro_home.join("settings").join("mcp.json"), "{}");
        put(
            &env.home.join(".agents/skills/a/SKILL.md"),
            "---\nname: a\n---\n",
        );
        put(&env.home.join(".agents/skills/a/ref/n.md"), "n");
        put(
            &env.home
                .join(".vscode/extensions/kilocode.kilo-code-7.8.40-win32-x64/package.json"),
            "{}",
        );
    }

    #[test]
    fn a_backup_holds_what_ams_reads_and_nothing_of_the_clients_own_state() {
        let t = TempDir::new().unwrap();
        let env = env_in(t.path());
        profile(&env);
        let dest = t.path().join("backup");
        let lines = backup(&env, &dest).unwrap();
        assert!(
            lines.last().unwrap().starts_with("backup done: 4 file(s)"),
            "{lines:?}"
        );
        let all: Vec<String> = walk(&dest).into_iter().map(|(r, _)| r).collect();
        assert_eq!(
            fs::read_to_string(dest.join("files/00/file")).unwrap(),
            "model = \"x\"\n"
        );
        assert!(all.iter().any(|r| r.ends_with("ref/n.md")));
        assert!(
            !all.iter()
                .any(|r| r.contains("auth.json") || r.contains("log.txt")),
            "{all:?}"
        );
        let manifest = fs::read_to_string(dest.join("profile-backup.json")).unwrap();
        assert!(
            manifest.contains("kilocode.kilo-code-7.8.40-win32-x64"),
            "the version name is recorded"
        );
        assert!(!manifest.contains("SECRET-LOGIN"));
    }

    #[test]
    fn the_diff_lists_changed_removed_and_new_names_and_changes_nothing() {
        let t = TempDir::new().unwrap();
        let env = env_in(t.path());
        profile(&env);
        let dest = t.path().join("backup");
        backup(&env, &dest).unwrap();
        assert_eq!(
            diff(&env, &dest).unwrap(),
            vec!["no change since the backup"]
        );

        put(&env.codex_home.join("config.toml"), "model = \"y\"\n");
        fs::remove_file(env.kiro_home.join("settings").join("mcp.json")).unwrap();
        put(&env.home.join(".agents/skills/b/SKILL.md"), "new");
        put(&env.codex_home.join("AGENTS.md"), "created by a client");
        fs::create_dir_all(
            env.home
                .join(".vscode/extensions/kilocode.kilo-code-7.9.0-win32-x64"),
        )
        .unwrap();
        let before = fs::read(env.codex_home.join("config.toml")).unwrap();
        let lines = diff(&env, &dest).unwrap();
        let text = lines.join("\n");
        assert!(text.contains("changed $CODEX_HOME/config.toml"), "{text}");
        assert!(
            text.contains("removed $KIRO_HOME/settings/mcp.json"),
            "{text}"
        );
        assert!(
            text.contains("new     $HOME/.agents/skills/b/SKILL.md"),
            "{text}"
        );
        assert!(text.contains("new     $CODEX_HOME/AGENTS.md"), "{text}");
        assert!(
            text.contains("new     $HOME/.vscode/extensions/kilocode.kilo-code-7.9.0-win32-x64"),
            "{text}"
        );
        assert!(text.contains("5 difference(s)"), "{text}");
        assert_eq!(
            fs::read(env.codex_home.join("config.toml")).unwrap(),
            before
        );
    }

    #[test]
    fn a_destination_that_is_not_empty_or_lies_inside_a_client_folder_is_refused() {
        let t = TempDir::new().unwrap();
        let env = env_in(t.path());
        profile(&env);
        assert!(backup(&env, &env.home.join(".agents/skills/copy")).is_err());
        let full = t.path().join("full");
        put(&full.join("x"), "x");
        assert!(backup(&env, &full).is_err());
        let ok = t.path().join("empty");
        fs::create_dir_all(&ok).unwrap();
        assert!(backup(&env, &ok).is_ok());
    }

    #[test]
    fn every_template_the_adapters_read_is_covered_by_the_backup_list() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("crates");
        let mut missing = Vec::new();
        for e in fs::read_dir(&root).unwrap().flatten() {
            let d = e.path().join("src").join("descriptor.toml");
            let Ok(text) = fs::read_to_string(&d) else {
                continue;
            };
            for line in text.lines() {
                let l = line.trim();
                let Some(rest) = l
                    .strip_prefix("template = ")
                    .or_else(|| l.split("template = ").nth(1))
                else {
                    continue;
                };
                let t = rest.trim_start_matches('"').split('"').next().unwrap_or("");
                let covered = ITEMS.iter().chain(NAME_ITEMS.iter()).any(|i| token_of(i) == t)
                    // folders the adapters list for an install probe only
                    || t.contains("AppData/Local/Programs/Kiro");
                if !covered && t.starts_with('$') {
                    missing.push(t.to_owned());
                }
            }
        }
        assert!(missing.is_empty(), "not in the backup list: {missing:?}");
    }
}
