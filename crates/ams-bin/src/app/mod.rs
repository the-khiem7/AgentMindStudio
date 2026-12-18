//! The application service of Phase 1 (read-only foundation). It implements the UI's `Service`
//! trait by running the core read service over the real platform ports, recording each scan in the
//! metadata store, and turning the inventory into the redacted view models of the screens.
//!
//! Read-only mode is the only mode: no method writes a client file, installs a package, starts a
//! process or opens the network, except the user-triggered update check. The only state it
//! changes is AMS's own database (settings, custom folders, scan observations).

mod clients;
mod inventory;
mod model;
mod phase3;
mod phase6;
mod ports;
mod raw;
mod real;
mod record;
mod scanned;
mod setup;
mod skills;
mod tokens;
mod window;
mod writeside;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ams_adapter_api::tokens::{EnvSnapshot, dedupe_key, normalize_abs};
use ams_core::inventory::{ItemBody, ItemKind};
use ams_core::process::CancelToken as CoreCancel;
use ams_core::scan::{FsRoot, Limits, ReadService};
use ams_platform::diag::{DetectedClient, DiagnosticsReport, ErrorCount, ExportSummary};
use ams_platform::update::{UpdateError, UpdateStatus};
use ams_registry::Registry;
use ams_registry::custom::{CustomPathError, CustomPaths};
use ams_registry::detect::{ClientStatus, detect};
use ams_service_api::{CancelToken, Service, ServiceError};
use ams_store::observation::{Id, RunState};
use ams_store::scan::{Retention, prune_scan_runs, record_scan_run};
use ams_store::settings::{self, Value};
use ams_view::{
    AboutView, ArtifactKind, ClientsView, CoverageView, CustomFolder, InventoryQuery,
    InventoryTree, ItemDetail, ItemKey, Mode, RawView, SafeText, SettingsView, Theme, UpdateCheck,
    UserFacingError,
};

use model::{
    Key, Text, decode_key, encode_key, err_cancelled, err_release_page, err_scan, err_stale,
    err_store, kind_of_view, user_error,
};
use scanned::{Group, Scanned, build_groups, item_display_path};

pub use ports::{CheckUpdate, Clock, LongPath, OpenRoot, OpenUrl, Ports, ScanFs, SharedFs};
pub use real::real_ports;
pub use setup::{SetupOptions, SetupSide};
pub use skills::{SkillsOptions, SkillsSide};
pub use tokens::Tokenizer;
pub use writeside::{WriteHooks, WriteSide};

/// Longest raw text the raw view reads and shows.
const RAW_MAX: usize = 1024 * 1024;

/// Where the service finds the user and where it keeps its own data.
#[derive(Clone, Debug)]
pub struct AppConfig {
    /// Product version shown in About and compared by the update check.
    pub version: String,
    /// The database file; its folder is created when missing.
    pub db_path: PathBuf,
    /// Profile folder (known-folder API).
    pub home: String,
    /// Roaming application data folder.
    pub appdata: String,
    /// Values of the override variables the adapters name (for example `CODEX_HOME`).
    pub vars: Vec<(String, String)>,
}

#[derive(Debug)]
struct Folder {
    id: Id,
    /// `$HOME/...` or `$APPDATA/...`
    token: String,
    abs: String,
}

#[derive(Debug)]
pub(crate) struct Inner {
    generation: u64,
    last: Option<Arc<Scanned>>,
    folders: Vec<Folder>,
    theme: Theme,
    release_url: Option<String>,
}

/// The application service. One instance serves the whole UI; every method may run on its own
/// worker thread.
pub struct AppService {
    registry: Arc<Registry>,
    cfg: AppConfig,
    ports: Ports,
    text: Text,
    db: Mutex<ams_store::Connection>,
    inner: Arc<Mutex<Inner>>,
    write: Arc<WriteSide>,
    skills: Arc<SkillsSide>,
    setup: Arc<SetupSide>,
}

impl std::fmt::Debug for AppService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AppService")
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn under(base: &str, path: &str) -> bool {
    let (b, p) = (dedupe_key(base), dedupe_key(path));
    let b = b.trim_end_matches('\\');
    p == b || p.strip_prefix(b).is_some_and(|r| r.starts_with('\\'))
}

/// The path with its 8.3 short names expanded (rule T9), or as given when it has none.
fn long_form_of(ports: &Ports, path: &str) -> String {
    let short = path.split('\\').any(|s| {
        s.as_bytes()
            .windows(2)
            .any(|w| w[0] == b'~' && w[1].is_ascii_digit())
    });
    if !short {
        return path.to_owned();
    }
    (ports.long_path)(path)
        .and_then(|l| normalize_abs(&l).ok())
        .unwrap_or_else(|| path.to_owned())
}

fn env_of(cfg: &AppConfig, ports: &Ports) -> EnvSnapshot {
    let long =
        |p: &str| normalize_abs(p).map_or_else(|_| p.to_owned(), |n| long_form_of(ports, &n));
    let home = long(&cfg.home);
    let appdata = long(&cfg.appdata);
    let vars: Vec<(String, String)> = cfg.vars.iter().map(|(k, v)| (k.clone(), long(v))).collect();
    let vars: Vec<(&str, &str)> = vars.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    EnvSnapshot::new(Some(&home), Some(&appdata), &vars)
}

/// The token roots of the journal and the snapshot index, in the same long form as the scan.
fn tokenizer_of(cfg: &AppConfig, ports: &Ports) -> Tokenizer {
    let long =
        |p: &str| normalize_abs(p).map_or_else(|_| p.to_owned(), |n| long_form_of(ports, &n));
    let vars: Vec<(String, String)> = cfg.vars.iter().map(|(k, v)| (k.clone(), long(v))).collect();
    Tokenizer::new(&long(&cfg.home), &long(&cfg.appdata), &vars)
}

fn id_hex(id: &Id) -> String {
    id.iter().map(|b| format!("{b:02x}")).collect()
}

impl AppService {
    /// Opens the database (applying any missing schema step) and loads the saved settings and custom folders.
    pub fn open(registry: Registry, cfg: AppConfig, ports: Ports) -> Result<Self, ServiceError> {
        Self::open_with(registry, cfg, ports, WriteHooks::default())
    }

    /// [`AppService::open`] with the seams of the write side (failure injection, the retention
    /// policy, the clock). The product passes the defaults.
    pub fn open_with(
        registry: Registry,
        cfg: AppConfig,
        ports: Ports,
        hooks: WriteHooks,
    ) -> Result<Self, ServiceError> {
        let registry = Arc::new(registry);
        if let Some(dir) = cfg.db_path.parent() {
            std::fs::create_dir_all(dir).map_err(|_| err_store())?;
        }
        let now = (ports.now_ms)();
        let db = ams_store::open_and_prepare(&cfg.db_path, ams_store::STEPS, now)
            .map_err(|_| err_store())?;
        // interrupted operations are classified by the journal when the write side opens below,
        // with the stable cause code AMS-ENG-016 (introduction 3.7)
        let theme = match settings::get(&db, "ui.theme") {
            Ok(Value::Enum(m)) if m == "light" => Theme::Light,
            Ok(Value::Enum(m)) if m == "dark" => Theme::Dark,
            _ => Theme::System,
        };
        let folders = ams_store::custom_folder::list_custom_folders(&db)
            .map_err(|_| err_store())?
            .into_iter()
            .filter(|f| f.enabled)
            .filter_map(|f| {
                let abs = Self::token_to_abs(&cfg, &f.path_token)?;
                Some(Folder {
                    id: f.id,
                    token: f.path_token,
                    abs,
                })
            })
            .collect();
        let inner = Arc::new(Mutex::new(Inner {
            generation: 0,
            last: None,
            folders,
            theme,
            release_url: None,
        }));
        let env = env_of(&cfg, &ports);
        let tokenizer = tokenizer_of(&cfg, &ports);
        let data_dir = cfg
            .db_path
            .parent()
            .map_or_else(PathBuf::new, Path::to_path_buf);
        let skills_opts = hooks.skills.clone();
        let write = WriteSide::open(
            writeside::WriteParts {
                registry: Arc::clone(&registry),
                inner: Arc::clone(&inner),
                env,
                data_dir,
                tokenizer,
                hooks,
            },
            &cfg.db_path,
        )?;
        let write = Arc::new(write);
        let skills = Arc::new(SkillsSide::new(
            Arc::clone(&write),
            Arc::clone(&registry),
            cfg.db_path
                .parent()
                .map_or_else(PathBuf::new, Path::to_path_buf),
            skills_opts,
        ));
        let data_dir = cfg
            .db_path
            .parent()
            .map_or_else(PathBuf::new, Path::to_path_buf);
        let setup_opts = SetupOptions::for_profile(
            &cfg.home,
            &cfg.appdata,
            &data_dir.to_string_lossy(),
            &cfg.version,
        );
        let setup_port = Arc::new(ams_platform::setupfile::RealSetupFile::new(
            setup_opts.forbidden.clone(),
        ));
        let setup = SetupSide::new(Arc::clone(&write), setup_port, setup_opts);
        Ok(AppService {
            registry,
            cfg,
            ports,
            text: Text::default(),
            db: Mutex::new(db),
            inner,
            write,
            skills,
            setup,
        })
    }

    /// The service of the product: the real ports and the real profile.
    pub fn open_real(data_dir: &Path) -> Result<Self, ServiceError> {
        let registry = crate::build_registry().map_err(|_| err_scan())?;
        let names: Vec<&str> = registry
            .entries()
            .iter()
            .flat_map(|e| e.tokens.iter().map(|t| t.env_var))
            .collect();
        let host = ams_platform::hostenv::HostEnv::capture(&names).map_err(|_| err_scan())?;
        let cfg = AppConfig {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            db_path: data_dir.join("ams.db"),
            home: host.home,
            appdata: host.appdata,
            vars: host.vars,
        };
        Self::open(registry, cfg, real_ports())
    }

    fn token_to_abs(cfg: &AppConfig, token: &str) -> Option<String> {
        let (base, rest) = if let Some(r) = token.strip_prefix("$HOME") {
            (&cfg.home, r)
        } else {
            (&cfg.appdata, token.strip_prefix("$APPDATA")?)
        };
        let rest = rest.trim_start_matches('/');
        let joined = if rest.is_empty() {
            base.clone()
        } else {
            format!(
                "{}\\{}",
                base.trim_end_matches('\\'),
                rest.replace('/', "\\")
            )
        };
        normalize_abs(&joined).ok()
    }

    /// The environment of a scan with every folder in its long form, so the paths a source
    /// resolves to and the tokens they are shown with (`$HOME/...`) agree.
    fn env(&self) -> EnvSnapshot {
        env_of(&self.cfg, &self.ports)
    }

    /// The write side, as the UI takes it: plan, review, apply, restore, recover and the history.
    /// It refuses every call that could change a file until the mode is Standard.
    pub fn write_service(&self) -> Arc<WriteSide> {
        Arc::clone(&self.write)
    }

    /// The skills command center, as the UI takes it. It refuses every call until the mode is Standard.
    pub fn skills_service(&self) -> Arc<SkillsSide> {
        Arc::clone(&self.skills)
    }

    /// The setup file side, as the UI takes it: export of MCP servers to one file and the read of such a
    /// file. An import is planned through the write side, so it needs Standard mode.
    pub fn setup_service(&self) -> Arc<SetupSide> {
        Arc::clone(&self.setup)
    }

    /// The declared roots of a scan: the profile, the roaming data folder, every override folder
    /// of an adapter and every custom folder, each only once and only when not inside another.
    fn bases(&self, folders: &[Folder]) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let candidates = std::iter::once(self.cfg.home.clone())
            .chain(std::iter::once(self.cfg.appdata.clone()))
            .chain(self.cfg.vars.iter().map(|(_, v)| v.clone()))
            .chain(folders.iter().map(|f| f.abs.clone()));
        for c in candidates {
            let Ok(n) = normalize_abs(&c) else { continue };
            let n = self.long_form(&n);
            if !out.iter().any(|b| under(b, &n)) {
                out.retain(|b| !under(&n, b));
                out.push(n);
            }
        }
        out
    }

    /// The path with its 8.3 short names expanded (rule T9), or as given when it has none.
    fn long_form(&self, path: &str) -> String {
        long_form_of(&self.ports, path)
    }

    fn roots(&self, bases: &[String]) -> Vec<FsRoot<SharedFs>> {
        bases
            .iter()
            .filter_map(|b| {
                (self.ports.open_root)(b).map(|fs| FsRoot {
                    base: b.clone(),
                    fs,
                })
            })
            .collect()
    }

    fn read_service(&self, bases: &[String]) -> ReadService<'_, SharedFs> {
        let lp = Arc::clone(&self.ports.long_path);
        ReadService::new(&self.registry, self.roots(bases), Limits::default())
            .with_long_paths(move |p| lp(p))
    }

    fn current(&self) -> Option<Arc<Scanned>> {
        lock(&self.inner).last.clone()
    }

    fn scanned_for(&self, key: ItemKey) -> Result<(Arc<Scanned>, Key), ServiceError> {
        let (generation, k) = decode_key(key).ok_or_else(err_stale)?;
        let sc = self.current().ok_or_else(err_stale)?;
        if sc.generation & 0xFFFF != generation {
            return Err(err_stale());
        }
        Ok((sc, k))
    }

    fn custom_paths(&self, folders: &[Folder]) -> Vec<ams_registry::custom::CustomPath> {
        let mut paths = CustomPaths::new();
        for f in folders {
            let label = f
                .abs
                .rsplit('\\')
                .next()
                .filter(|l| !l.is_empty())
                .unwrap_or("custom");
            let label: String = label.chars().take(64).collect();
            for e in self.registry.entries() {
                let _ = paths.add(&self.registry, &e.descriptor.id.0, &f.abs, &label);
            }
        }
        paths.as_slice().to_vec()
    }

    fn record(&self, sc: &Scanned, state: RunState, started: i64, finished: i64) {
        let reason = (state == RunState::Cancelled).then(|| "AMS-CORE-006".to_owned());
        let rec = record::scan_record(
            &self.registry,
            &sc.inv,
            &sc.detections,
            &sc.custom,
            record::RunInfo {
                id: uuid::Uuid::now_v7().into_bytes(),
                state,
                reason_code: reason,
                started_at: started,
                finished_at: finished.max(started),
            },
        );
        let mut db = lock(&self.db);
        match record_scan_run(&mut db, &rec) {
            Ok(()) => {
                // the retention rule of the snapshots (AMS-D30): 30 days and the last 20 runs
                if prune_scan_runs(&mut db, finished, Retention::DEFAULT).is_err() {
                    tracing::warn!(code = "scan_prune_failed");
                }
            }
            Err(_) => tracing::warn!(code = "scan_record_failed"),
        }
    }

    fn settings_view(&self) -> SettingsView {
        let g = lock(&self.inner);
        SettingsView {
            mode: if self.write.is_read_only() {
                Mode::ReadOnly
            } else {
                Mode::Standard
            },
            theme: g.theme,
            custom_folders: g
                .folders
                .iter()
                .enumerate()
                .map(|(i, f)| CustomFolder {
                    id: encode_key(0, Key::Folder(u32::try_from(i).unwrap_or(u32::MAX))),
                    display: self.text.s(&f.token),
                    status: self.text.fixed(if self.ports.probe.exists(&f.abs) {
                        "Read at the next scan"
                    } else {
                        "Folder not found"
                    }),
                })
                .collect(),
        }
    }

    // ------------------------------------------------------------ diagnostics export

    /// The metadata-only report of the last scan (AMS-D44): versions, which clients were
    /// detected, counts and error codes. No path, no content, no name from a client file.
    pub fn diagnostics_report(&self) -> DiagnosticsReport {
        let mut r = DiagnosticsReport::new(&self.cfg.version);
        if let Some(sc) = self.current() {
            r.detected_clients = sc
                .detections
                .iter()
                .map(|d| DetectedClient {
                    id: d.surface.0.clone(),
                    detected: d.status != ClientStatus::NotDetected,
                    version: d.version.as_ref().map(|v| v.text.clone()),
                })
                .collect();
            let count = |k: ItemKind| sc.inv.items_of(k).count() as u64;
            r.counts
                .insert("sources".into(), sc.inv.sources.len() as u64);
            r.counts.insert("items_mcp".into(), count(ItemKind::Mcp));
            r.counts
                .insert("items_skill".into(), count(ItemKind::Skill));
            r.counts
                .insert("items_instruction".into(), count(ItemKind::Instruction));
            r.counts
                .insert("diagnostics".into(), sc.inv.diagnostics.len() as u64);
            let mut codes: std::collections::BTreeMap<&str, u64> =
                std::collections::BTreeMap::new();
            for d in &sc.inv.diagnostics {
                *codes.entry(d.code.as_str()).or_default() += 1;
            }
            r.error_codes = codes
                .into_iter()
                .map(|(code, count)| ErrorCount {
                    code: code.to_owned(),
                    count,
                })
                .collect();
        }
        r
    }

    /// The text of the export, for the preview the user reads before saving.
    pub fn diagnostics_preview(&self) -> Result<String, UserFacingError> {
        self.diagnostics_report()
            .to_json(&self.text.redactor)
            .map_err(|_| diag_error())
    }

    /// Writes the diagnostics zip to `target` (replacing a file there). Nothing is written when a check fails.
    pub fn export_diagnostics(&self, target: &Path) -> Result<ExportSummary, UserFacingError> {
        ams_platform::diag::export_zip(&self.diagnostics_report(), &self.text.redactor, target)
            .map_err(|_| diag_error())
    }
}

fn diag_error() -> UserFacingError {
    user_error(
        "AMS-APP-009",
        "The diagnostics were not exported.",
        Some("A value in the report was not allowed, or the file could not be written."),
        "Choose another folder and try again.",
    )
}

fn update_error(e: &UpdateError) -> UserFacingError {
    let (what, cause, next): (&'static str, &'static str, &'static str) = match e {
        UpdateError::NotConfigured => (
            "This build cannot check for updates.",
            "No update source is configured in this build.",
            "Download new versions from the project page.",
        ),
        UpdateError::TryLater => (
            "The update check was refused for now.",
            "GitHub is limiting requests at the moment.",
            "Try again in a few minutes.",
        ),
        UpdateError::Network | UpdateError::Setup(_) => (
            "The update server could not be reached.",
            "The network or the proxy setting did not allow the request.",
            "Check the network and the proxy setting, then try again.",
        ),
        UpdateError::Timeout => (
            "The update server did not answer in time.",
            "The request took longer than the limit.",
            "Try again later.",
        ),
        UpdateError::NoUsableRelease(_) | UpdateError::BadCurrentVersion => (
            "No usable release was found.",
            "The answer did not describe a release AMS can compare.",
            "Try again later or look at the project page.",
        ),
    };
    UserFacingError {
        code: e.code(),
        what_failed: SafeText::from_catalogue(what),
        what_was_protected: SafeText::from_catalogue(
            "Read-only mode. Nothing was downloaded or installed.",
        ),
        cause: Some(SafeText::from_catalogue(cause)),
        next_action: SafeText::from_catalogue(next),
    }
}

fn folder_error(e: CustomPathError) -> UserFacingError {
    let (what, cause): (&'static str, &'static str) = match e {
        CustomPathError::NotAbsolute => (
            "The folder was not added.",
            "The path is not an absolute Windows path.",
        ),
        CustomPathError::EscapesRoot => ("The folder was not added.", "The path contains `..`."),
        CustomPathError::ReservedName => (
            "The folder was not added.",
            "The path contains a name Windows reserves.",
        ),
        CustomPathError::Duplicate => (
            "The folder was not added.",
            "The folder is already in the list.",
        ),
        CustomPathError::UnknownAdapter | CustomPathError::BadLabel => (
            "The folder was not added.",
            "The folder name cannot be used as a label.",
        ),
    };
    UserFacingError {
        code: e.code(),
        what_failed: SafeText::from_catalogue(what),
        what_was_protected: SafeText::from_catalogue(
            "Read-only mode. No client file was created or changed.",
        ),
        cause: Some(SafeText::from_catalogue(cause)),
        next_action: SafeText::from_catalogue(
            "Enter the full path of a folder below your user folder.",
        ),
    }
}

impl Service for AppService {
    fn clients(&self) -> Result<ClientsView, ServiceError> {
        Ok(match self.current() {
            Some(sc) => sc.clients.clone(),
            None => clients::clients_view(
                &self.text,
                &self.registry,
                &ams_core::inventory::Inventory::default(),
                &[],
                &[],
                0,
                false,
            ),
        })
    }

    fn scan(&self, cancel: &CancelToken) -> Result<ClientsView, ServiceError> {
        let started = (self.ports.now_ms)();
        let (folders_snapshot, generation) = {
            let mut g = lock(&self.inner);
            g.generation += 1;
            (
                g.folders
                    .iter()
                    .map(|f| Folder {
                        id: f.id,
                        token: f.token.clone(),
                        abs: f.abs.clone(),
                    })
                    .collect::<Vec<_>>(),
                g.generation,
            )
        };
        let env = self.env();
        self.write.scan_finished(env.clone());
        let detections = detect(&self.registry, &env, &*self.ports.probe);
        let custom = self.custom_paths(&folders_snapshot);
        let bases = self.bases(&folders_snapshot);
        let core_cancel = CoreCancel(cancel.flag());
        let inv = self.read_service(&bases).scan(&env, &custom, &core_cancel);
        let cancelled = cancel.is_cancelled();
        let view = clients::clients_view(
            &self.text,
            &self.registry,
            &inv,
            &detections,
            &custom,
            generation,
            true,
        );
        let groups =
            [ItemKind::Mcp, ItemKind::Skill, ItemKind::Instruction].map(|k| build_groups(&inv, k));
        let sc = Arc::new(Scanned {
            generation,
            inv,
            detections,
            custom,
            bases,
            groups,
            clients: view.clone(),
        });
        let finished = (self.ports.now_ms)();
        self.record(
            &sc,
            if cancelled {
                RunState::Cancelled
            } else {
                RunState::Completed
            },
            started,
            finished,
        );
        tracing::info!(
            code = "scan_finished",
            sources = sc.inv.sources.len(),
            items = sc.inv.items.len(),
            diagnostics = sc.inv.diagnostics.len(),
            cancelled
        );
        if cancelled {
            return Err(err_cancelled());
        }
        lock(&self.inner).last = Some(sc);
        Ok(view)
    }

    fn inventory(
        &self,
        kind: ArtifactKind,
        query: &InventoryQuery,
    ) -> Result<InventoryTree, ServiceError> {
        Ok(match self.current() {
            Some(sc) => inventory::tree(&self.text, &self.registry, &sc, kind_of_view(kind), query),
            None => InventoryTree {
                generation: 0,
                freshness: ams_view::Freshness::Fresh,
                kind,
                nodes: Vec::new(),
            },
        })
    }

    fn detail(&self, item: ItemKey) -> Result<ItemDetail, ServiceError> {
        let (sc, key) = self.scanned_for(item)?;
        let found = match key {
            Key::Item(n, client) => inventory::detail(
                &self.text,
                &self.registry,
                &sc,
                ams_core::inventory::ItemId(n),
                client,
                None,
            ),
            Key::Group(kind, n) => {
                let g: &Group = sc
                    .groups_of(kind)
                    .get(usize::try_from(n).map_err(|_| err_stale())?)
                    .ok_or_else(err_stale)?;
                g.items.first().and_then(|first| {
                    inventory::detail(
                        &self.text,
                        &self.registry,
                        &sc,
                        *first,
                        None,
                        Some((item, g)),
                    )
                })
            }
            _ => None,
        };
        found.ok_or_else(err_stale)
    }

    fn raw(&self, item: ItemKey) -> Result<RawView, ServiceError> {
        let (sc, key) = self.scanned_for(item)?;
        let id = match key {
            Key::Item(n, _) => ams_core::inventory::ItemId(n),
            Key::Group(kind, n) => *sc
                .groups_of(kind)
                .get(usize::try_from(n).map_err(|_| err_stale())?)
                .and_then(|g| g.items.first())
                .ok_or_else(err_stale)?,
            _ => return Err(err_stale()),
        };
        let it = sc.item(id).ok_or_else(err_stale)?;
        let service = self.read_service(&sc.bases);
        let (bytes, truncated) = service
            .read_for_display(&it.path, RAW_MAX)
            .ok_or_else(err_stale)?;
        let text = String::from_utf8_lossy(&bytes);
        let redacted = if truncated {
            "The source is larger than the read limit, so it is not shown.".to_owned()
        } else {
            raw::redact_raw(&self.text.redactor, &text)
        };
        let title = match &it.body {
            ItemBody::Instruction(i) => i.title.as_str().to_owned(),
            _ => it.name.clone(),
        };
        Ok(RawView {
            key: item,
            title: self.text.s(&title),
            source_path: self.text.s(&item_display_path(&sc.inv, &sc.custom, it)),
            line_count: u32::try_from(redacted.lines().count()).unwrap_or(u32::MAX),
            text: SafeText::__from_redactor(redacted),
            truncated,
            confidence: model::view_confidence(it.confidence),
        })
    }

    fn coverage(&self, kind: ArtifactKind) -> Result<CoverageView, ServiceError> {
        Ok(match self.current() {
            Some(sc) => inventory::coverage(&self.text, &self.registry, &sc, kind_of_view(kind)),
            None => CoverageView {
                generation: 0,
                freshness: ams_view::Freshness::Fresh,
                kind,
                rows: Vec::new(),
                columns: Vec::new(),
                footnote: SafeText::from_catalogue(""),
            },
        })
    }

    fn settings(&self) -> Result<SettingsView, ServiceError> {
        Ok(self.settings_view())
    }

    fn set_mode(&self, mode: Mode) -> Result<SettingsView, ServiceError> {
        match mode {
            Mode::ReadOnly => self.write.disable(),
            Mode::Standard => self.write.enable()?,
        }
        tracing::info!(code = "mode_changed", read_only = self.write.is_read_only());
        Ok(self.settings_view())
    }

    fn set_theme(&self, theme: Theme) -> Result<SettingsView, ServiceError> {
        let member = match theme {
            Theme::System => "system",
            Theme::Light => "light",
            Theme::Dark => "dark",
        };
        settings::set(&lock(&self.db), "ui.theme", &Value::Enum(member.to_owned()))
            .map_err(|_| err_store())?;
        lock(&self.inner).theme = theme;
        Ok(self.settings_view())
    }

    fn add_custom_folder(&self, input: &str) -> Result<SettingsView, ServiceError> {
        let abs = normalize_abs(input.trim()).map_err(|e| {
            folder_error(match e {
                ams_adapter_api::tokens::TokenError::EscapesRoot => CustomPathError::EscapesRoot,
                ams_adapter_api::tokens::TokenError::ReservedName => CustomPathError::ReservedName,
                _ => CustomPathError::NotAbsolute,
            })
        })?;
        let token = if under(&self.cfg.home, &abs) {
            ("$HOME", &self.cfg.home)
        } else if under(&self.cfg.appdata, &abs) {
            ("$APPDATA", &self.cfg.appdata)
        } else {
            return Err(model::err_folder_outside_profile());
        };
        let base = normalize_abs(token.1).map_err(|_| err_scan())?;
        let rel: String = abs.chars().skip(base.chars().count()).collect();
        let rel = rel.trim_matches('\\').replace('\\', "/");
        let path_token = if rel.is_empty() {
            token.0.to_owned()
        } else {
            format!("{}/{rel}", token.0)
        };
        {
            let g = lock(&self.inner);
            if g.folders
                .iter()
                .any(|f| dedupe_key(&f.abs) == dedupe_key(&abs))
            {
                return Err(folder_error(CustomPathError::Duplicate));
            }
        }
        // the registry checks the text of the path for every adapter before it is stored
        let label = abs
            .rsplit('\\')
            .next()
            .filter(|l| !l.is_empty())
            .unwrap_or("custom");
        let mut probe = CustomPaths::new();
        for e in self.registry.entries() {
            probe
                .add(&self.registry, &e.descriptor.id.0, &abs, label)
                .map_err(folder_error)?;
        }
        let id: Id = uuid::Uuid::now_v7().into_bytes();
        let row = ams_store::custom_folder::CustomFolder {
            id,
            path_token: path_token.clone(),
            enabled: true,
            added_at: (self.ports.now_ms)(),
        };
        ams_store::custom_folder::add_custom_folder(&lock(&self.db), &row).map_err(
            |e| match e {
                ams_store::observation::ObservationError::Conflict => {
                    folder_error(CustomPathError::Duplicate)
                }
                _ => err_store(),
            },
        )?;
        lock(&self.inner).folders.push(Folder {
            id,
            token: path_token,
            abs,
        });
        tracing::info!(code = "custom_folder_added");
        Ok(self.settings_view())
    }

    fn remove_custom_folder(&self, id: ItemKey) -> Result<SettingsView, ServiceError> {
        let Some((_, Key::Folder(n))) = decode_key(id) else {
            return Err(err_stale());
        };
        let target = {
            let g = lock(&self.inner);
            g.folders
                .get(usize::try_from(n).map_err(|_| err_stale())?)
                .map(|f| f.id)
        };
        let Some(folder_id) = target else {
            return Err(err_stale());
        };
        ams_store::custom_folder::remove_custom_folder(&lock(&self.db), folder_id)
            .map_err(|_| err_store())?;
        lock(&self.inner).folders.retain(|f| f.id != folder_id);
        tracing::info!(code = "custom_folder_removed", id = %id_hex(&folder_id));
        Ok(self.settings_view())
    }

    fn about(&self) -> AboutView {
        AboutView {
            version: self.text.s(&self.cfg.version),
            licence: self.text.fixed("Apache-2.0"),
            notices: vec![
                self.text.fixed(
                    "Slint 1.19.1, Slint Royalty-free License 2.0. The licence text is in LICENSES\\LicenseRef-Slint-Royalty-free-2.0.md next to the application.",
                ),
                self.text.fixed(
                    "Every other third-party component and its licence is listed in THIRD-PARTY-NOTICES.txt next to the application.",
                ),
            ],
        }
    }

    fn check_for_updates(&self, cancel: &CancelToken) -> Result<UpdateCheck, ServiceError> {
        if cancel.is_cancelled() {
            return Err(err_cancelled());
        }
        match (self.ports.check_update)(&self.cfg.version) {
            Ok(r) => {
                if cancel.is_cancelled() {
                    return Err(err_cancelled());
                }
                Ok(match r.status {
                    UpdateStatus::UpToDate => UpdateCheck::UpToDate {
                        running: self.text.s(&r.current),
                    },
                    UpdateStatus::Ahead => UpdateCheck::NewerBuild {
                        running: self.text.s(&r.current),
                        latest: self.text.s(&r.latest),
                    },
                    UpdateStatus::UpdateAvailable => {
                        lock(&self.inner).release_url = Some(r.page_url.clone());
                        UpdateCheck::Available {
                            latest: self.text.s(&r.latest),
                            release_url: self.text.s(&r.page_url),
                        }
                    }
                })
            }
            Err(UpdateError::NoUsableRelease(_)) => Ok(UpdateCheck::NoRelease),
            Err(e) => Err(update_error(&e)),
        }
    }

    fn open_release_page(&self) -> Result<(), ServiceError> {
        let url = lock(&self.inner)
            .release_url
            .clone()
            .ok_or_else(err_release_page)?;
        (self.ports.open_url)(&url).map_err(|_| err_release_page())
    }
}
