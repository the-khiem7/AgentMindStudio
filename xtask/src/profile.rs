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
//!   `removed` and `new` files, extension names that appeared or went away, and links. It writes nothing.
//!   To roll a file back, copy it from `<backup>\files\<n>\...` to the path the manifest names.
//! * A symbolic link or junction, listed or inside a backed-up folder, is recorded as a link entry
//!   (kind and target text), never followed and never copied. The diff compares links by kind and
//!   target and prints the command that recreates a changed or removed one. Nothing it prints
//!   removes or overwrites a link.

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
const ITEMS: [Item; 43] = [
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
    // Claude Code: the user file in its two homes, the project file of the profile folder, the
    // managed policy file (read only), and the folders below the configuration folder
    Item::Path("$HOME/.claude.json"),
    Item::Path("$CLAUDE_CONFIG_DIR/.claude.json"),
    Item::Path("$HOME/.mcp.json"),
    Item::Path("$PROGRAMFILES/ClaudeCode/managed-mcp.json"),
    Item::Path("$CLAUDE_CONFIG_DIR/skills"),
    Item::Path("$CLAUDE_CONFIG_DIR/commands"),
    Item::Path("$CLAUDE_CONFIG_DIR/CLAUDE.md"),
    Item::Path("$CLAUDE_CONFIG_DIR/rules"),
    // Cursor: the user file, the skill roots it reads and the rules folder; the package manifest
    // of the editor install gives its version
    Item::Path("$HOME/.cursor/mcp.json"),
    Item::Path("$HOME/.cursor/skills"),
    Item::Path("$HOME/.codex/skills"),
    Item::Path("$HOME/.cursor/rules"),
    Item::Path("$HOME/AppData/Local/Programs/cursor/resources/app/package.json"),
    // Cline: the current settings file and the two older ones, the skill and rules folders and the
    // cross-tool instruction file
    Item::Path("$CLINE_DIR/data/settings/cline_mcp_settings.json"),
    Item::Path(
        "$APPDATA/Code/User/globalStorage/saoudrizwan.claude-dev/settings/cline_mcp_settings.json",
    ),
    Item::Path("$HOME/Documents/Cline/MCP/cline_mcp_settings.json"),
    Item::Path("$CLINE_DIR/skills"),
    Item::Path("$CLINE_DIR/rules"),
    Item::Path("$HOME/Documents/Cline/Rules"),
    Item::Path("$HOME/Cline/Rules"),
    Item::Path("$HOME/.agents/AGENTS.md"),
];

/// Folders whose entry names carry a client version.
const NAME_ITEMS: [Item; 1] = [Item::Names(
    "$HOME/.vscode/extensions",
    &[
        "kilocode.kilo-code-",
        "openai.chatgpt-",
        "github.copilot",
        "anthropic.claude-code-",
        "saoudrizwan.claude-dev-",
    ],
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
    pub claude_config_dir: PathBuf,
    pub cline_dir: PathBuf,
    pub program_files: PathBuf,
}

impl Env {
    /// The profile of the current user, with the override variables the clients honour.
    pub fn from_process() -> Result<Self, String> {
        Self::from_lookup(|k| std::env::var_os(k))
    }

    /// The profile named by `get` (a variable lookup): `USERPROFILE` or else `HOME`, `APPDATA`,
    /// `CODEX_HOME`, `KIRO_HOME` and `COPILOT_HOME`. A test passes its own lookup, so it points
    /// the tool at a sandbox tree and never reads the real profile or the process environment.
    pub fn from_lookup(get: impl Fn(&str) -> Option<std::ffi::OsString>) -> Result<Self, String> {
        let var = |k: &str| get(k).map(PathBuf::from);
        let home = var("USERPROFILE")
            .or_else(|| var("HOME"))
            .ok_or("USERPROFILE is not set")?;
        let appdata = var("APPDATA").unwrap_or_else(|| home.join("AppData").join("Roaming"));
        Ok(Self {
            codex_home: var("CODEX_HOME").unwrap_or_else(|| home.join(".codex")),
            kiro_home: var("KIRO_HOME").unwrap_or_else(|| home.join(".kiro")),
            copilot_home: var("COPILOT_HOME").unwrap_or_else(|| home.join(".copilot")),
            claude_config_dir: var("CLAUDE_CONFIG_DIR").unwrap_or_else(|| home.join(".claude")),
            cline_dir: var("CLINE_DIR").unwrap_or_else(|| home.join(".cline")),
            program_files: var("ProgramFiles").unwrap_or_else(|| home.join("Program Files")),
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
        } else if let Some(r) = token.strip_prefix("$CLAUDE_CONFIG_DIR") {
            (&self.claude_config_dir, r)
        } else if let Some(r) = token.strip_prefix("$CLINE_DIR") {
            (&self.cline_dir, r)
        } else if let Some(r) = token.strip_prefix("$PROGRAMFILES") {
            (&self.program_files, r)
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

/// One symbolic link or junction as recorded: its kind and the target text, never followed.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Link {
    kind: &'static str,
    target: String,
}

impl Link {
    fn json(&self) -> Value {
        json!({ "link_kind": self.kind, "target": self.target })
    }

    fn from_json(v: &Value) -> Option<Self> {
        let kind = match v.get("link_kind")?.as_str()? {
            "file symlink" => "file symlink",
            "junction" => "junction",
            _ => "directory symlink",
        };
        Some(Self {
            kind,
            target: v.get("target")?.as_str()?.to_owned(),
        })
    }

    fn text(&self) -> String {
        format!("{} -> {}", self.kind, self.target)
    }

    /// The PowerShell command that recreates this link at `at`.
    fn restore(&self, at: &Path) -> String {
        let item = if self.kind == "junction" {
            "Junction"
        } else {
            "SymbolicLink"
        };
        format!(
            "New-Item -ItemType {item} -Path '{}' -Target '{}'",
            at.display().to_string().replace('\'', "''"),
            self.target.replace('\'', "''")
        )
    }
}

/// Whether `path` itself is a symbolic link or a junction (it is not followed).
fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

/// A junction and a directory symlink carry the same attribute bits, so the kind is read from
/// the listing of the parent folder (`dir /AL` prints `<JUNCTION>` or `<SYMLINKD>`).
#[cfg(windows)]
fn is_junction(path: &Path) -> bool {
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
        return false;
    };
    let Ok(out) = std::process::Command::new("cmd")
        .args(["/C", "dir", "/AL"])
        .arg(parent)
        .stdin(std::process::Stdio::null())
        .output()
    else {
        return false;
    };
    let name = name.to_string_lossy().to_lowercase();
    String::from_utf8_lossy(&out.stdout).lines().any(|l| {
        l.split_once("<JUNCTION>").is_some_and(|(_, rest)| {
            rest.trim_start()
                .split(" [")
                .next()
                .is_some_and(|n| n.trim_end().to_lowercase() == name)
        })
    })
}

#[cfg(not(windows))]
fn is_junction(_path: &Path) -> bool {
    false
}

/// The link at `path` (which `symlink_metadata` said is a link), or `None` when it is not one.
fn read_link_of(path: &Path) -> Option<Link> {
    let md = fs::symlink_metadata(path).ok()?;
    if !md.file_type().is_symlink() {
        return None;
    }
    #[cfg(windows)]
    let is_dir = {
        use std::os::windows::fs::MetadataExt;
        md.file_attributes() & 0x10 != 0
    };
    #[cfg(not(windows))]
    let is_dir = fs::metadata(path).is_ok_and(|m| m.is_dir());
    let kind = if !is_dir {
        "file symlink"
    } else if is_junction(path) {
        "junction"
    } else {
        "directory symlink"
    };
    let target = fs::read_link(path)
        .map(|t| t.to_string_lossy().into_owned())
        .unwrap_or_default();
    Some(Link { kind, target })
}

/// What lies below a folder: files as `(relative path with /, length)` and links as
/// `(relative path with /, link)`, both sorted. A link is recorded and never followed, so a
/// junction's target folder is not listed.
#[derive(Default)]
struct Tree {
    files: Vec<(String, u64)>,
    links: Vec<(String, Link)>,
}

fn walk(dir: &Path) -> Tree {
    fn go(base: &Path, dir: &Path, out: &mut Tree) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            let p = e.path();
            let Ok(rel) = p.strip_prefix(base) else {
                continue;
            };
            let rel = rel.to_string_lossy().replace('\\', "/");
            if ft.is_symlink() {
                if let Some(l) = read_link_of(&p) {
                    out.links.push((rel, l));
                }
            } else if ft.is_dir() {
                go(base, &p, out);
            } else if let Ok(md) = e.metadata() {
                out.files.push((rel, md.len()));
            }
        }
    }
    let mut out = Tree::default();
    go(dir, dir, &mut out);
    out.files.sort();
    out.links.sort_by(|a, b| a.0.cmp(&b.0));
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
                if let Some(link) = read_link_of(&live) {
                    lines.push(format!("link   {token}: {}", link.text()));
                    let mut e = link.json();
                    e["token"] = json!(token);
                    e["kind"] = json!("link");
                    entries.push(e);
                } else if md.is_dir() {
                    let mut listed = Vec::new();
                    let tree = walk(&live);
                    let links: Vec<Value> = tree
                        .links
                        .iter()
                        .map(|(rel, l)| {
                            let mut v = l.json();
                            v["rel"] = json!(rel);
                            v
                        })
                        .collect();
                    for (rel, len) in tree.files {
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
                    lines.push(format!(
                        "folder {token}: {} file(s), {} link(s)",
                        listed.len(),
                        links.len()
                    ));
                    entries.push(json!({ "token": token, "kind": "folder", "slot": i, "files": listed, "links": links }));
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
                    entries.push(json!({ "token": token, "kind": "unclassified" }));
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

/// Collects the lines of a diff and what the closing hint has to say.
#[derive(Default)]
struct Report {
    out: Vec<String>,
    count: usize,
    files_to_copy_back: bool,
    new_paths: bool,
    links: bool,
}

impl Report {
    fn line(&mut self, text: String) {
        self.out.push(text);
        self.count += 1;
    }

    /// A changed, removed or new file.
    fn file(&mut self, what: &str, path: &str) {
        match what {
            "new    " => self.new_paths = true,
            _ => self.files_to_copy_back = true,
        }
        self.line(format!("{what} {path}"));
    }

    /// A link that changed kind or target, appeared or went away. Prints the old and the new
    /// target and, where an old link was recorded, the command that recreates it.
    fn link(&mut self, path: &str, at: &Path, old: Option<&Link>, now: Option<&Link>, note: &str) {
        let change = match (old, now) {
            (None, Some(_)) => "added",
            (Some(_), None) => "removed",
            _ => "changed",
        };
        let show = |l: Option<&Link>| l.map_or_else(|| "none".to_owned(), Link::text);
        self.links = true;
        self.line(format!(
            "link    {path}: {change}{note}; old {}; now {}",
            show(old),
            show(now)
        ));
        if let Some(old) = old {
            self.out
                .push(format!("        restore: {}", old.restore(at)));
        }
    }
}

fn file_in(slot: &Path, rel: &str, live: &Path, copied: bool) -> Option<bool> {
    // `Some(true)` when the live file differs from the copy, `None` when it cannot be compared.
    let now = fs::read(live).ok()?;
    if !copied {
        return Some(false);
    }
    Some(fs::read(slot.join(rel)).ok().as_deref() != Some(now.as_slice()))
}

/// What changed in the live profile since `backup`. Names only; nothing is written. A link is
/// compared by kind and target and never followed.
pub fn diff(env: &Env, backup: &Path) -> Result<Vec<String>, String> {
    let entries = read_manifest(backup)?;
    let mut r = Report::default();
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
                    r.file("new    ", &format!("{token}/{n}"));
                }
                for n in before.difference(&now) {
                    r.file("removed", &format!("{token}/{n}"));
                }
            }
            "absent" => {
                if let Some(l) = read_link_of(&live) {
                    r.link(token, &live, None, Some(&l), "");
                } else if fs::symlink_metadata(&live).is_ok() {
                    r.file("new    ", token);
                }
            }
            "link" => {
                let old = Link::from_json(e);
                let now = read_link_of(&live);
                if old != now {
                    r.link(token, &live, old.as_ref(), now.as_ref(), "");
                }
            }
            "file" => {
                let copied = e.get("copied").and_then(Value::as_bool).unwrap_or(false);
                if let Some(l) = read_link_of(&live) {
                    let note =
                        " (a file in the backup, now a link; the copy is in the backup folder)";
                    r.link(token, &live, None, Some(&l), note);
                } else if let Some(s) = slot {
                    match file_in(&s, "file", &live, copied) {
                        None => r.file("removed", token),
                        Some(true) => r.file("changed", token),
                        Some(false) => {}
                    }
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
                let before_links: BTreeMap<String, Link> = e
                    .get("links")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|l| Some((l.get("rel")?.as_str()?.to_owned(), Link::from_json(l)?)))
                    .collect();
                let tree = walk(&live);
                let now_links: BTreeMap<String, Link> = tree.links.into_iter().collect();
                let now: BTreeSet<String> = tree.files.into_iter().map(|(r, _)| r).collect();
                for (rel, copied) in &before {
                    let path = live.join(rel.replace('/', "\\"));
                    // A file the run replaced by a link is reported as that link, not as a file.
                    if is_link(&path) {
                        continue;
                    }
                    match file_in(&slot, rel, &path, *copied) {
                        None => r.file("removed", &format!("{token}/{rel}")),
                        Some(true) => r.file("changed", &format!("{token}/{rel}")),
                        Some(false) => {}
                    }
                }
                for rel in now.iter().filter(|r| !before.contains_key(*r)) {
                    r.file("new    ", &format!("{token}/{rel}"));
                }
                let rels: BTreeSet<&String> = before_links.keys().chain(now_links.keys()).collect();
                for rel in rels {
                    let (old, new) = (before_links.get(rel), now_links.get(rel));
                    if old != new {
                        let at = live.join(rel.replace('/', "\\"));
                        let note = if old.is_none() && before.contains_key(rel) {
                            " (a file in the backup, now a link)"
                        } else {
                            ""
                        };
                        r.link(&format!("{token}/{rel}"), &at, old, new, note);
                    }
                }
            }
            _ => {}
        }
    }
    if r.count == 0 {
        r.out.push("no change since the backup".to_owned());
        return Ok(r.out);
    }
    r.out.push(format!("{} difference(s).", r.count));
    if r.files_to_copy_back {
        r.out.push(format!(
            "A changed or removed file is rolled back by copying it from {}\\files\\<n>\\ to the path the token names.",
            backup.display()
        ));
    }
    if r.new_paths {
        r.out.push(
            "A path marked new was absent from the backup: check that the run created it before you remove it by hand."
                .to_owned(),
        );
    }
    if r.links {
        r.out.push(
            "A link is never removed or overwritten by this tool or by this hint. For a link that changed or went away, the restore line gives the command that recreates the recorded link; run it only after you have looked at the path yourself. A link marked added was not in the backup: leave it unless you know the run made it."
                .to_owned(),
        );
    }
    Ok(r.out)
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
            claude_config_dir: home.join(".claude"),
            cline_dir: home.join(".cline"),
            program_files: home.join("Program Files"),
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
        let all: Vec<String> = walk(&dest).files.into_iter().map(|(r, _)| r).collect();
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

    // ---- links: every case runs in a sandbox under %TEMP% that the test creates and deletes ----

    #[cfg(windows)]
    mod links {
        use super::*;
        use std::collections::HashMap;

        const MARKER: &str = "TARGET-CONTENT-MARKER";

        #[derive(Clone, Copy, Debug)]
        enum Kind {
            Junction,
            FileSymlink,
        }

        fn sandbox_env(t: &Path) -> Env {
            let vars: HashMap<&str, PathBuf> = HashMap::from([
                ("HOME", t.join("home")),
                ("APPDATA", t.join("appdata")),
                ("CODEX_HOME", t.join("codex")),
                ("KIRO_HOME", t.join("kiro")),
                ("COPILOT_HOME", t.join("copilot")),
            ]);
            Env::from_lookup(|k| vars.get(k).map(|p| p.clone().into_os_string())).unwrap()
        }

        fn make_target(kind: Kind, at: &Path) {
            match kind {
                Kind::Junction => put(&at.join("big.txt"), MARKER),
                Kind::FileSymlink => put(at, MARKER),
            }
        }

        fn make_link(kind: Kind, link: &Path, target: &Path) -> Result<(), String> {
            fs::create_dir_all(link.parent().unwrap()).unwrap();
            match kind {
                Kind::Junction => {
                    use std::os::windows::process::CommandExt;
                    let mut cmd = std::process::Command::new("cmd");
                    // cmd strips the outer pair of quotes of the whole command line
                    cmd.arg("/C").raw_arg(format!(
                        "\"mklink /J \"{}\" \"{}\"\"",
                        link.display(),
                        target.display()
                    ));
                    let out = cmd
                        .stdin(std::process::Stdio::null())
                        .output()
                        .map_err(|e| e.to_string())?;
                    if out.status.success() {
                        Ok(())
                    } else {
                        Err(String::from_utf8_lossy(&out.stderr).into_owned())
                    }
                }
                Kind::FileSymlink => {
                    std::os::windows::fs::symlink_file(target, link).map_err(|e| e.to_string())
                }
            }
        }

        fn remove_link(kind: Kind, link: &Path) {
            match kind {
                Kind::Junction => fs::remove_dir(link).unwrap(),
                Kind::FileSymlink => fs::remove_file(link).unwrap(),
            }
        }

        struct Fx {
            t: TempDir,
            env: Env,
            /// A listed item that is itself a link.
            top: PathBuf,
            /// A link inside a backed-up folder.
            inner: PathBuf,
            /// A path that is absent when the backup is taken.
            late: PathBuf,
        }

        impl Fx {
            fn target(&self, name: &str) -> PathBuf {
                self.t.path().join("store").join(name)
            }
        }

        /// A fake profile with two links. `None` (with a message) when the host refuses to create
        /// this kind of link, which a file symlink needs Developer Mode or elevation for.
        fn fixture(kind: Kind) -> Option<Fx> {
            let t = TempDir::new().unwrap();
            let env = sandbox_env(t.path());
            let (top, inner, late) = match kind {
                Kind::Junction => (
                    env.kiro_home.join("skills"),
                    env.home.join(".agents/skills/shared"),
                    env.copilot_home.join("skills"),
                ),
                Kind::FileSymlink => (
                    env.codex_home.join("AGENTS.md"),
                    env.home.join(".agents/skills/shared.md"),
                    env.copilot_home.join("copilot-instructions.md"),
                ),
            };
            put(&env.codex_home.join("config.toml"), "model = \"x\"\n");
            put(&env.home.join(".agents/skills/own/SKILL.md"), "own");
            let fx = Fx {
                t,
                env,
                top,
                inner,
                late,
            };
            make_target(kind, &fx.target("a"));
            make_target(kind, &fx.target("b"));
            make_target(kind, &fx.target("c"));
            for (link, target) in [(&fx.top, "a"), (&fx.inner, "b")] {
                if let Err(e) = make_link(kind, link, &fx.target(target)) {
                    eprintln!("SKIPPED {kind:?} case: cannot create the link here ({e})");
                    return None;
                }
            }
            Some(fx)
        }

        fn kind_text(kind: Kind) -> &'static str {
            match kind {
                Kind::Junction => "junction",
                Kind::FileSymlink => "file symlink",
            }
        }

        const KINDS: [Kind; 2] = [Kind::Junction, Kind::FileSymlink];

        #[test]
        fn an_unchanged_link_is_recorded_with_kind_and_target_and_not_reported() {
            for kind in KINDS {
                let Some(fx) = fixture(kind) else { continue };
                let dest = fx.t.path().join("backup");
                let lines = backup(&fx.env, &dest).unwrap();
                let text = lines.join("\n");
                assert!(text.contains("link   "), "{kind:?}: {text}");
                let token = if matches!(kind, Kind::Junction) {
                    "$KIRO_HOME/skills"
                } else {
                    "$CODEX_HOME/AGENTS.md"
                };
                assert!(!text.contains(&format!("absent {token}")), "{text}");
                let manifest = fs::read_to_string(dest.join("profile-backup.json")).unwrap();
                assert!(manifest.contains(kind_text(kind)), "{manifest}");
                assert!(manifest.contains("a\""), "the target text is recorded");
                assert_eq!(
                    diff(&fx.env, &dest).unwrap(),
                    vec!["no change since the backup"],
                    "{kind:?}"
                );
            }
        }

        #[test]
        fn a_changed_target_is_reported_as_a_link_with_old_and_new_target() {
            for kind in KINDS {
                let Some(fx) = fixture(kind) else { continue };
                let dest = fx.t.path().join("backup");
                backup(&fx.env, &dest).unwrap();
                for link in [&fx.top, &fx.inner] {
                    remove_link(kind, link);
                    make_link(kind, link, &fx.target("c")).unwrap();
                }
                let text = diff(&fx.env, &dest).unwrap().join("\n");
                let old = fx.target("a");
                let new = fx.target("c");
                assert!(
                    text.contains(&format!("old {} -> {}", kind_text(kind), old.display())),
                    "{text}"
                );
                assert!(
                    text.contains(&format!("now {} -> {}", kind_text(kind), new.display())),
                    "{text}"
                );
                assert_eq!(text.matches("link    ").count(), 2, "{text}");
                assert!(text.contains("2 difference(s)."), "{text}");
                assert!(
                    text.contains(&format!("-Target '{}'", old.display())),
                    "{text}"
                );
                assert!(
                    !text.contains("new     "),
                    "a link is never listed as a new file: {text}"
                );
            }
        }

        #[test]
        fn a_removed_link_and_an_added_link_are_reported_as_links() {
            for kind in KINDS {
                let Some(fx) = fixture(kind) else { continue };
                let dest = fx.t.path().join("backup");
                backup(&fx.env, &dest).unwrap();
                remove_link(kind, &fx.inner);
                make_link(kind, &fx.late, &fx.target("c")).unwrap();
                let text = diff(&fx.env, &dest).unwrap().join("\n");
                assert!(text.contains("shared"), "{text}");
                assert!(text.contains(": removed; old"), "{text}");
                assert!(text.contains(": added; old none; now"), "{text}");
                assert!(!text.contains("new     "), "{text}");
                assert!(
                    !text.contains("removed $"),
                    "a link is not listed as a removed file: {text}"
                );
                assert!(
                    text.contains(&format!("-Target '{}'", fx.target("b").display())),
                    "{text}"
                );
                assert!(text.contains("2 difference(s)."), "{text}");
            }
        }

        #[test]
        fn a_dangling_link_is_still_a_link_entry() {
            for kind in KINDS {
                let Some(fx) = fixture(kind) else { continue };
                match kind {
                    Kind::Junction => fs::remove_dir_all(fx.target("a")).unwrap(),
                    Kind::FileSymlink => fs::remove_file(fx.target("a")).unwrap(),
                }
                let dest = fx.t.path().join("backup");
                let text = backup(&fx.env, &dest).unwrap().join("\n");
                assert!(text.contains("link   $"), "{kind:?}: {text}");
                let token = if matches!(kind, Kind::Junction) {
                    "$KIRO_HOME/skills"
                } else {
                    "$CODEX_HOME/AGENTS.md"
                };
                assert!(!text.contains(&format!("absent {token}")), "{text}");
                let manifest = fs::read_to_string(dest.join("profile-backup.json")).unwrap();
                assert!(
                    manifest
                        .contains(&format!("{}", fx.target("a").display()).replace('\\', "\\\\")),
                    "{manifest}"
                );
                assert_eq!(
                    diff(&fx.env, &dest).unwrap(),
                    vec!["no change since the backup"],
                    "{kind:?}"
                );
            }
        }

        #[test]
        fn a_junction_target_folder_is_neither_listed_nor_copied() {
            let Some(fx) = fixture(Kind::Junction) else {
                return;
            };
            let dest = fx.t.path().join("backup");
            backup(&fx.env, &dest).unwrap();
            let mut copied = Vec::new();
            fn all(d: &Path, out: &mut Vec<PathBuf>) {
                for e in fs::read_dir(d).unwrap().flatten() {
                    if e.path().is_dir() {
                        all(&e.path(), out);
                    } else {
                        out.push(e.path());
                    }
                }
            }
            all(&dest, &mut copied);
            for p in &copied {
                assert!(
                    !fs::read_to_string(p).unwrap().contains(MARKER),
                    "{}",
                    p.display()
                );
                assert!(!p.ends_with("big.txt"), "{}", p.display());
            }
            // a file added inside the target is not a change of the profile either
            put(&fx.target("a").join("later.txt"), "later");
            assert_eq!(
                diff(&fx.env, &dest).unwrap(),
                vec!["no change since the backup"]
            );
            assert!(
                fx.target("a").join("big.txt").exists(),
                "the target is untouched"
            );
        }

        #[test]
        fn the_hint_never_suggests_deleting_or_overwriting_a_link() {
            for kind in KINDS {
                let Some(fx) = fixture(kind) else { continue };
                let dest = fx.t.path().join("backup");
                backup(&fx.env, &dest).unwrap();
                remove_link(kind, &fx.top);
                remove_link(kind, &fx.inner);
                make_link(kind, &fx.inner, &fx.target("c")).unwrap();
                make_link(kind, &fx.late, &fx.target("c")).unwrap();
                put(&fx.env.codex_home.join("config.toml"), "model = \"y\"\n");
                let lines = diff(&fx.env, &dest).unwrap();
                let text = lines.join("\n").to_lowercase();
                assert!(text.contains("restore: new-item -itemtype"), "{text}");
                for word in ["delete", "remove-item", "-force", "del ", "rm ", "rmdir"] {
                    assert!(
                        !text.contains(word),
                        "{kind:?} hint contains {word}: {text}"
                    );
                }
                // the live links are untouched by the diff
                assert!(is_link(&fx.inner) && is_link(&fx.late));
            }
        }

        #[test]
        fn a_path_the_tool_cannot_classify_gets_no_delete_hint() {
            let t = TempDir::new().unwrap();
            let env = sandbox_env(t.path());
            let dest = t.path().join("backup");
            backup(&env, &dest).unwrap();
            // a backup entry the diff does not understand is left alone
            let m = dest.join("profile-backup.json");
            let text =
                fs::read_to_string(&m)
                    .unwrap()
                    .replacen("\"absent\"", "\"unclassified\"", 1);
            fs::write(&m, text).unwrap();
            put(&env.codex_home.join("config.toml"), "now present");
            let out = diff(&env, &dest).unwrap().join("\n").to_lowercase();
            assert!(!out.contains("delete") && !out.contains("remove"), "{out}");
        }
    }
}
