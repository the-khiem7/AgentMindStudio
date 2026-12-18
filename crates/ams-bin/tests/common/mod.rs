#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Shared pieces of the integration tests of the application: a sandbox profile under `%TEMP%`
//! built from the client fixtures, the real service over it, and spies on every port.

pub mod setup;
pub mod skills;
pub mod write;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use ams_app::app::{AppConfig, AppService, Ports, ScanFs, SharedFs, real_ports};
use ams_core::link::{LinkPort, NodeKind};
use ams_core::ports::{FsPort, LockGuard, PortResult, RunPort};
use ams_core::process::{CancelToken, Outcome, RunSpec};
use ams_platform::ports::RealFs;
use ams_platform::probe::RealProbe;
use ams_platform::sandbox::Sandbox;
use ams_registry::detect::MetadataProbe;

/// Credential values planted in the sandbox. None of them may reach a view, an accessible label,
/// a log line, the database or the diagnostics export.
pub const SENTINELS: [&str; 9] = [
    "SENTINEL_URL_PASSWORD_91c4",
    "SENTINEL_ENV_VALUE_7b21",
    "SENTINEL_HEADER_VALUE_5d08",
    "SENTINEL_ARG_VALUE_3e66",
    "SENTINEL_BEARER_VALUE_a1f2",
    "SENTINEL_SKILL_PASSWORD_c9d3",
    "ghp_SENTINELTOKENVALUE0123456789",
    "SENTINEL_JSON_ENV_VALUE_44ab",
    "SENTINEL_TOML_ENV_VALUE_88cd",
];

pub fn fixtures_clients() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .map(PathBuf::from)
        .unwrap_or_default()
        .join("fixtures")
        .join("clients")
}

/// A fake `%USERPROFILE%` tree under `%TEMP%`, with an app data folder next to it.
pub struct Profile {
    pub sandbox: Sandbox,
    pub home: PathBuf,
    pub appdata: PathBuf,
    pub data: PathBuf,
}

impl Profile {
    pub fn new(tag: &str) -> Self {
        let sandbox = Sandbox::new(tag);
        let home = sandbox.p("profile");
        let appdata = home.join("AppData").join("Roaming");
        let data = sandbox.p("ams-data");
        std::fs::create_dir_all(&appdata).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        Profile {
            sandbox,
            home,
            appdata,
            data,
        }
    }

    /// The profile of a sandbox another process made (a child of a crash test). The folder is not
    /// removed when this value drops: the process that made it owns it.
    pub fn existing(root: &Path) -> std::mem::ManuallyDrop<Self> {
        let sandbox = Sandbox {
            root: root.to_path_buf(),
        };
        let home = sandbox.p("profile");
        let appdata = home.join("AppData").join("Roaming");
        let data = sandbox.p("ams-data");
        std::mem::ManuallyDrop::new(Profile {
            sandbox,
            home,
            appdata,
            data,
        })
    }

    pub fn write(&self, rel: &str, bytes: &[u8]) {
        let p = self.home.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, bytes).unwrap();
    }

    pub fn append(&self, rel: &str, text: &str) {
        use std::io::Write;
        let p = self.home.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(p)
            .unwrap();
        f.write_all(text.as_bytes()).unwrap();
    }

    /// Where a case file lives in the profile. The folders of a closer layer (a project folder)
    /// have no place in a user profile and are skipped.
    fn place(rel: &str) -> Option<String> {
        let (top, rest) = rel.split_once('/')?;
        Some(match top {
            "home" => rest.to_owned(),
            "appdata" => format!("AppData/Roaming/{rest}"),
            "codex-home" => format!(".codex/{rest}"),
            "kiro-home" => format!(".kiro/{rest}"),
            "copilot-home" => format!(".copilot/{rest}"),
            _ => return None,
        })
    }

    /// Copies one fixture case into the profile; a file that is already there is kept (the
    /// shared skill root is the destination of several cases).
    pub fn copy_case(&self, client: &str, artefact: &str, case: &str) -> usize {
        let dir = fixtures_clients()
            .join(client)
            .join(artefact)
            .join("cases")
            .join(case);
        let mut copied = 0;
        fn walk(base: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
            for e in std::fs::read_dir(dir).unwrap().filter_map(Result::ok) {
                let p = e.path();
                if p.is_dir() {
                    walk(base, &p, out);
                } else {
                    let rel = p
                        .strip_prefix(base)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/");
                    out.push((rel, std::fs::read(&p).unwrap()));
                }
            }
        }
        let mut files = Vec::new();
        walk(&dir, &dir, &mut files);
        for (rel, bytes) in files {
            let Some(dest) = Self::place(&rel) else {
                continue;
            };
            let target = self.home.join(&dest);
            if target.exists() {
                continue;
            }
            self.write(&dest, &bytes);
            copied += 1;
        }
        copied
    }

    /// The five surfaces, each with a valid MCP config, skills and instructions.
    pub fn five_surfaces(&self) -> usize {
        let cases = [
            ("codex", "mcp", "valid-layers"),
            ("codex", "skill", "valid"),
            ("codex", "instruction", "override-selected"),
            ("kiro", "mcp", "valid-layers"),
            ("kiro", "skill", "valid"),
            ("kiro", "instruction", "activation-set"),
            ("copilot-cli", "mcp", "valid-layers"),
            ("copilot-cli", "skill", "valid"),
            ("copilot-cli", "instruction", "personal-pair"),
            ("copilot-vscode", "mcp", "valid-layers"),
            ("copilot-vscode", "skill", "valid"),
            ("copilot-vscode", "instruction", "activation-set"),
            ("kilo", "mcp", "valid-layers"),
            ("kilo", "skill", "valid"),
            ("kilo", "instruction", "ordered-refs"),
        ];
        cases.iter().map(|(c, a, k)| self.copy_case(c, a, k)).sum()
    }

    /// Credential values in every place a client file can hold one.
    pub fn plant_sentinels(&self) {
        self.append(
            ".codex/config.toml",
            "\n[mcp_servers.planted-remote]\nurl = \"https://planteduser:SENTINEL_URL_PASSWORD_91c4@planted.example.invalid/mcp?token=SENTINEL_BEARER_VALUE_a1f2\"\nbearer_token_env_var = \"AMS_FAKE_PLANTED_TOKEN\"\nhttp_headers = { X-Planted = \"SENTINEL_HEADER_VALUE_5d08\" }\n\n[mcp_servers.planted-local]\ncommand = \"planted-tool\"\nargs = [\"--api-key\", \"SENTINEL_ARG_VALUE_3e66\", \"--plain\"]\n\n[mcp_servers.planted-local.env]\nHARMLESS_LOOKING_NAME = \"SENTINEL_TOML_ENV_VALUE_88cd\"\n",
        );
        // a JSON client: add a server with a credential in its env map to the fixture's file
        let kiro = self.home.join(".kiro/settings/mcp.json");
        let mut doc: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&kiro).unwrap()).unwrap();
        doc["mcpServers"]["planted-json"] = serde_json::json!({
            "command": "planted-json-tool",
            "args": ["--flag"],
            "env": { "PLAIN_NAME": "SENTINEL_JSON_ENV_VALUE_44ab" }
        });
        std::fs::write(&kiro, serde_json::to_vec_pretty(&doc).unwrap()).unwrap();
        self.write(
            ".agents/skills/planted-skill/SKILL.md",
            b"---\nname: planted-skill\ndescription: \"Uses the password: SENTINEL_SKILL_PASSWORD_c9d3 for a demo\"\n---\nBody text with ghp_SENTINELTOKENVALUE0123456789 inside.\n",
        );
        self.write(
            ".codex/AGENTS.md",
            b"# Rules\nAlways keep answers short. The token is ghp_SENTINELTOKENVALUE0123456789.\n",
        );
    }

    /// The installs of the verified clients, as a scan reads their versions: the npm package of
    /// the Codex CLI and the extension folder of Kilo in VS Code. The Kiro CLI is pretended by the
    /// probe (`Counts::fake_kiro_cli`). Nothing here starts a client.
    pub fn install_client_versions(&self, codex: &str, kilo: &str) {
        self.write(
            "AppData/Roaming/npm/node_modules/@openai/codex/package.json",
            format!("{{\"name\":\"@openai/codex\",\"version\":\"{codex}\"}}").as_bytes(),
        );
        self.write(
            &format!(".vscode/extensions/kilocode.kilo-code-{kilo}-win32-x64/package.json"),
            format!("{{\"name\":\"kilo-code\",\"version\":\"{kilo}\"}}").as_bytes(),
        );
    }

    pub fn config(&self) -> AppConfig {
        AppConfig {
            version: "0.2.0".into(),
            db_path: self.data.join("ams.db"),
            home: self.home.to_string_lossy().into_owned(),
            appdata: self.appdata.to_string_lossy().into_owned(),
            vars: Vec::new(),
        }
    }
}

// ---------------------------------------------------------------- spies

/// Counts of every way the service could reach outside its own memory.
#[derive(Debug, Default)]
pub struct Counts {
    pub fs_reads: AtomicU32,
    pub fs_mutations: AtomicU32,
    pub fs_locks: AtomicU32,
    pub probe_calls: AtomicU32,
    pub runs: AtomicU32,
    pub nets: AtomicU32,
    pub opens: AtomicU32,
    /// The probe pretends a Kiro CLI of the verified version is on the path (no file is read).
    pub fake_kiro_cli: std::sync::atomic::AtomicBool,
}

impl Counts {
    pub fn get(c: &AtomicU32) -> u32 {
        c.load(Ordering::SeqCst)
    }
}

struct SpyFs {
    inner: RealFs,
    counts: Arc<Counts>,
}

impl FsPort for SpyFs {
    fn read(&self, rel: &str, max: usize) -> PortResult<Vec<u8>> {
        self.counts.fs_reads.fetch_add(1, Ordering::SeqCst);
        self.inner.read(rel, max)
    }
    fn write_new(&self, rel: &str, bytes: &[u8]) -> PortResult<()> {
        self.counts.fs_mutations.fetch_add(1, Ordering::SeqCst);
        self.inner.write_new(rel, bytes)
    }
    fn replace(&self, rel: &str, bytes: &[u8]) -> PortResult<()> {
        self.counts.fs_mutations.fetch_add(1, Ordering::SeqCst);
        self.inner.replace(rel, bytes)
    }
    fn list(&self, rel: &str) -> PortResult<Vec<String>> {
        self.counts.fs_reads.fetch_add(1, Ordering::SeqCst);
        self.inner.list(rel)
    }
    fn lock_exclusive(&self, rel: &str) -> PortResult<Box<dyn LockGuard>> {
        self.counts.fs_locks.fetch_add(1, Ordering::SeqCst);
        self.inner.lock_exclusive(rel)
    }
    fn digest(&self) -> PortResult<String> {
        self.inner.digest()
    }
}

impl LinkPort for SpyFs {
    fn node_kind(&self, rel: &str) -> PortResult<NodeKind> {
        self.counts.fs_reads.fetch_add(1, Ordering::SeqCst);
        self.inner.node_kind(rel)
    }
    fn read_linked(&self, rel: &str, max: usize) -> PortResult<Vec<u8>> {
        self.counts.fs_reads.fetch_add(1, Ordering::SeqCst);
        self.inner.read_linked(rel, max)
    }
    fn list_linked(&self, rel: &str) -> PortResult<Vec<String>> {
        self.counts.fs_reads.fetch_add(1, Ordering::SeqCst);
        self.inner.list_linked(rel)
    }
}

/// The path the pretended Kiro CLI has; nothing exists there.
const FAKE_KIRO_CLI: &str = r"X:\ams-test-only\kiro-cli.exe";

struct SpyProbe {
    inner: RealProbe,
    counts: Arc<Counts>,
}

impl MetadataProbe for SpyProbe {
    fn exists(&self, abs: &str) -> bool {
        self.counts.probe_calls.fetch_add(1, Ordering::SeqCst);
        self.inner.exists(abs)
    }
    fn read_text(&self, abs: &str, max: usize) -> Option<String> {
        self.counts.probe_calls.fetch_add(1, Ordering::SeqCst);
        self.inner.read_text(abs, max)
    }
    fn list_dir(&self, abs: &str) -> Vec<String> {
        self.counts.probe_calls.fetch_add(1, Ordering::SeqCst);
        self.inner.list_dir(abs)
    }
    fn find_executable(&self, name: &str) -> Option<String> {
        self.counts.probe_calls.fetch_add(1, Ordering::SeqCst);
        if name == "kiro-cli" && self.counts.fake_kiro_cli.load(Ordering::SeqCst) {
            return Some(FAKE_KIRO_CLI.to_owned());
        }
        self.inner.find_executable(name)
    }
    fn file_version(&self, abs: &str) -> Option<String> {
        self.counts.probe_calls.fetch_add(1, Ordering::SeqCst);
        if abs == FAKE_KIRO_CLI && self.counts.fake_kiro_cli.load(Ordering::SeqCst) {
            return Some("3.10.3".to_owned());
        }
        self.inner.file_version(abs)
    }
}

struct SpyRun {
    counts: Arc<Counts>,
}

impl RunPort for SpyRun {
    fn run(&self, _spec: &RunSpec, _cancel: &CancelToken) -> PortResult<Outcome> {
        self.counts.runs.fetch_add(1, Ordering::SeqCst);
        Err(ams_core::ports::PortError::NotFound)
    }
    fn is_alive(&self, _pid: u32) -> bool {
        self.counts.runs.fetch_add(1, Ordering::SeqCst);
        false
    }
}

/// The real ports of the product with a spy around each one. The probe looks only at an empty
/// `PATH`, so a client installed on the developer's machine never changes a result.
pub fn spy_ports(counts: &Arc<Counts>) -> Ports {
    let real = real_ports();
    let c = Arc::clone(counts);
    let open_root: ams_app::app::OpenRoot = Arc::new(move |base| {
        let inner = RealFs::open(Path::new(base)).ok()?;
        Some(SharedFs(Arc::new(SpyFs {
            inner,
            counts: Arc::clone(&c),
        }) as Arc<dyn ScanFs>))
    });
    let c = Arc::clone(counts);
    let check_counts = Arc::clone(counts);
    let open_counts = Arc::clone(counts);
    Ports {
        open_root,
        probe: Arc::new(SpyProbe {
            inner: RealProbe::with_path(""),
            counts: c,
        }),
        long_path: real.long_path,
        run: Arc::new(SpyRun {
            counts: Arc::clone(counts),
        }),
        check_update: Arc::new(move |_current| {
            check_counts.nets.fetch_add(1, Ordering::SeqCst);
            Err(ams_platform::update::UpdateError::Network)
        }),
        open_url: Arc::new(move |_url| {
            open_counts.opens.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }),
        now_ms: real.now_ms,
    }
}

pub fn service_with(profile: &Profile, ports: Ports) -> AppService {
    let registry = ams_app::build_registry().unwrap();
    AppService::open(registry, profile.config(), ports).unwrap()
}

/// Digest of the whole profile tree through the real bounded file system: every path, size and hash.
pub fn profile_digest(profile: &Profile) -> String {
    RealFs::open(&profile.home).unwrap().digest().unwrap()
}

/// Every byte of a file tree, for searching for a planted value.
pub fn all_bytes(dir: &Path) -> Vec<u8> {
    let mut out = Vec::new();
    fn walk(dir: &Path, out: &mut Vec<u8>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for e in rd.filter_map(Result::ok) {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if let Ok(b) = std::fs::read(&p) {
                out.extend_from_slice(&b);
            }
        }
    }
    walk(dir, &mut out);
    out
}

/// True when `needle` occurs in `hay`, as UTF-8 or as UTF-16 little endian.
pub fn contains_bytes(hay: &[u8], needle: &str) -> bool {
    let utf8 = needle.as_bytes();
    let utf16: Vec<u8> = needle.encode_utf16().flat_map(u16::to_le_bytes).collect();
    [utf8.to_vec(), utf16]
        .iter()
        .any(|n| hay.windows(n.len()).any(|w| w == n.as_slice()))
}
