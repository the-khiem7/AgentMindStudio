//! The skills command center of the application (FR-MKT-1 to FR-MKT-13, AMS-D51, AMS-D99 to AMS-D102).
//! It builds the core `SkillsEngine` over the real platform parts: the staged gateway over the pinned
//! runner, the disk folder list, the JSON state file and the same folder port the write side uses. The
//! first launch is read-only and installs nothing: the engine exists only after the first switch to
//! Standard mode, every call is refused again after a switch back, and the runner is installed only
//! when the user asks for it in the Skills screen after a confirmation that shows the exact command,
//! the folder and the telemetry state (AMS-D100).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use ams_adapter_api::model::{AdapterId, SurfaceId};
use ams_core::folderports::FolderPort;
use ams_core::plan::TargetRef;
use ams_core::redact::Redactor as CentralRedactor;
use ams_core::skills::command::{PIN, RunnerAgent};
use ams_core::skills::failure::SkillsFailure;
use ams_core::skills::port::SkillsState;
use ams_core::skills::service::{SkillTarget, SkillsEngine};
use ams_platform::skills::{DiskFolders, GatewayConfig, JsonState, SkillsGateway, runner};
use ams_registry::Registry;
use ams_service_api::{CancelToken, ServiceError, SkillsService};
use ams_view::{
    ConfirmToken, InstalledSkillsView, PlanId, RunPreviewView, RunnerStatusView, SafeText,
    SkillApplyView, SkillFindView, SkillInitView, SkillOperationKind, SkillPlanView,
    SkillPreviewId, SkillPreviewView, SkillProgressEvent, SkillRef, SkillSourceRequest,
    SkillStageView, SkillTargetId, SkillTargetView, TelemetryStateView, WarningKind,
};

use super::writeside::WriteSide;

/// Test seams of the skills side. The product uses the defaults: the runner folder below the AMS data
/// folder, the first `node` on `PATH` and an online install of the pinned package.
#[derive(Clone, Debug, Default)]
pub struct SkillsOptions {
    /// Replaces the runner folder (a sandbox under `%TEMP%` in tests).
    pub runner_dir: Option<PathBuf>,
    /// Replaces `node.exe`.
    pub node: Option<PathBuf>,
    /// Installs the runner from the local package cache with `--offline` (tests, never the network).
    pub offline_install: bool,
    /// Extra variables of the runner's child environment, for example `SKILLS_API_URL` that points the
    /// search at a fake endpoint on the loopback address.
    pub extra_env: BTreeMap<String, String>,
}

struct Built {
    engine: SkillsEngine,
    /// The central redactor: the gateway turns paths into tokens, and the text of a package (a hook, a
    /// description, a finding) also passes the secret rules before a screen sees it (INV-17, INV-18).
    redactor: CentralRedactor,
}

/// The skills service of the application. One instance serves the whole UI.
pub struct SkillsSide {
    write: Arc<WriteSide>,
    registry: Arc<Registry>,
    opts: SkillsOptions,
    data_dir: PathBuf,
    built: Mutex<Option<Arc<Built>>>,
}

impl std::fmt::Debug for SkillsSide {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SkillsSide")
    }
}

/// The words the Skills screen shows for a skill surface.
fn label_of(surface: &str) -> String {
    match surface {
        "codex-cli" => "Codex CLI",
        "codex-desktop" => "Codex desktop app",
        "codex-ide" => "Codex IDE extension",
        "copilot-cli" => "Copilot CLI",
        "copilot-vscode" => "Copilot in VS Code",
        "kilo-vscode" => "Kilo in VS Code",
        "kilo-cli" => "Kilo CLI",
        "kilo-jetbrains" => "Kilo in JetBrains",
        "kiro-cli" => "Kiro CLI",
        "kiro-ide" => "Kiro IDE",
        other => other,
    }
    .to_owned()
}

fn agent_of(surface: &str) -> RunnerAgent {
    if surface.starts_with("codex") {
        RunnerAgent::Codex
    } else if surface.starts_with("kiro") {
        RunnerAgent::KiroCli
    } else if surface.starts_with("kilo") {
        RunnerAgent::Kilo
    } else {
        RunnerAgent::GithubCopilot
    }
}

fn text(s: impl Into<String>) -> SafeText {
    SafeText::__from_redactor(s.into())
}

/// A text that came from a package, passed through the secret rules.
fn scrub(r: &CentralRedactor, t: &SafeText) -> SafeText {
    text(r.redact_text(t.as_str()).as_str().to_owned())
}

fn scrub_preview(r: &CentralRedactor, mut v: SkillPreviewView) -> SkillPreviewView {
    for p in &mut v.skills {
        p.name = scrub(r, &p.name);
        p.description = scrub(r, &p.description);
        for f in &mut p.files {
            f.path = scrub(r, &f.path);
        }
        for h in &mut p.hooks {
            h.file = scrub(r, &h.file);
            h.content = scrub(r, &h.content);
        }
    }
    for f in &mut v.findings {
        f.text = scrub(r, &f.text);
    }
    v
}

fn scrub_plan(r: &CentralRedactor, mut p: SkillPlanView) -> SkillPlanView {
    p.skill = scrub(r, &p.skill);
    for c in &mut p.changes {
        c.path = scrub(r, &c.path);
    }
    for w in &mut p.warnings {
        *w = scrub(r, w);
    }
    p
}

impl SkillsSide {
    pub(crate) fn new(
        write: Arc<WriteSide>,
        registry: Arc<Registry>,
        data_dir: PathBuf,
        opts: SkillsOptions,
    ) -> Self {
        Self {
            write,
            registry,
            opts,
            data_dir,
            built: Mutex::new(None),
        }
    }

    fn skills_dir(&self) -> PathBuf {
        self.data_dir.join("skills")
    }

    fn runner_dir(&self) -> PathBuf {
        self.opts
            .runner_dir
            .clone()
            .unwrap_or_else(|| self.skills_dir().join("runner"))
    }

    /// One target per skill write declaration of the adapters, in registry order. A declaration that is
    /// not verified is listed with its reason and is never offered a write (INV-7).
    fn targets(&self) -> Vec<SkillTarget> {
        let mut out = Vec::new();
        let mut n = 0u32;
        for e in self.registry.entries() {
            for w in &e.descriptor.skill_writes {
                n += 1;
                let shared = e
                    .descriptor
                    .skill_writes
                    .iter()
                    .filter(|o| o.source == w.source)
                    .count()
                    > 1;
                let note = if w.verified {
                    shared.then(|| "Other surfaces of this client read the same folder.".to_owned())
                } else {
                    Some(
                        w.unverified_reason
                            .clone()
                            .unwrap_or_else(|| "This surface is not verified for writes.".into()),
                    )
                };
                out.push(SkillTarget {
                    id: SkillTargetId(n),
                    label: label_of(&w.surface.0),
                    target: TargetRef {
                        adapter: AdapterId(e.descriptor.id.0.clone()),
                        surface: SurfaceId(w.surface.0.clone()),
                        source: w.source.clone(),
                    },
                    agent: agent_of(&w.surface.0),
                    shared_root: shared,
                    note,
                });
            }
        }
        out
    }

    /// The engine, built on the first call after the switch to Standard mode. Before that, and after a
    /// switch back to read-only, every call is refused with the read-only text.
    fn built(&self) -> Result<Arc<Built>, ServiceError> {
        if self.write.is_read_only() {
            return Err(super::writeside::read_only_error());
        }
        let mut slot = self.built.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(b) = slot.as_ref() {
            return Ok(Arc::clone(b));
        }
        let engine = self.write.engine()?;
        let folders: Arc<dyn FolderPort> = self.write.folder_port();
        let targets = self.targets();
        // the real skill roots must not change during a run of the runner
        let watch: Vec<PathBuf> = targets
            .iter()
            .filter_map(|t| {
                folders
                    .resolve_root(&t.target.adapter, &t.target.source)
                    .ok()
                    .map(|r| PathBuf::from(r.root.0))
            })
            .collect();
        let mut cfg = GatewayConfig::new(self.runner_dir(), self.skills_dir().join("scratch"));
        cfg.node.clone_from(&self.opts.node);
        cfg.extra_env.clone_from(&self.opts.extra_env);
        cfg.watch = watch;
        let gateway = Arc::new(SkillsGateway::new(cfg));
        let state: Arc<dyn SkillsState> =
            Arc::new(JsonState::new(self.skills_dir().join("state.json")));
        let built = Arc::new(Built {
            engine: SkillsEngine::new(
                engine,
                folders,
                gateway,
                Arc::new(DiskFolders),
                state,
                targets,
            ),
            redactor: CentralRedactor::new(),
        });
        *slot = Some(Arc::clone(&built));
        Ok(built)
    }

    fn install_command(&self) -> String {
        let mut c = format!(
            "npm install --prefix $AMS_DATA/skills/runner skills@{PIN} --ignore-scripts --no-audit --no-fund"
        );
        if self.opts.offline_install {
            c.push_str(" --offline");
        }
        c
    }
}

impl SkillsService for SkillsSide {
    fn runner_status(&self) -> Result<RunnerStatusView, ServiceError> {
        self.built()?.engine.runner_status()
    }

    fn runner_install_preview(&self) -> Result<RunPreviewView, ServiceError> {
        let b = self.built()?;
        let status = b.engine.runner_status()?;
        Ok(RunPreviewView {
            command: text(self.install_command()),
            telemetry: status.telemetry,
            needs_telemetry_choice: !status.telemetry_confirmed,
            mutates_staging: false,
        })
    }

    fn install_runner(
        &self,
        progress: &mut dyn FnMut(SkillProgressEvent),
    ) -> Result<RunnerStatusView, ServiceError> {
        let b = self.built()?;
        progress(SkillProgressEvent::Stage(SkillStageView::CheckRunner));
        progress(SkillProgressEvent::Line(text(
            "Installing the pinned skills runner into the AgentMindStudio data folder.",
        )));
        progress(SkillProgressEvent::Stage(SkillStageView::Fetch));
        runner::install(
            &self.runner_dir(),
            self.opts.node.as_deref(),
            self.opts.offline_install,
        )
        .map_err(|f: SkillsFailure| f.user_error())?;
        progress(SkillProgressEvent::Stage(SkillStageView::Done));
        b.engine.runner_status()
    }

    fn confirm_telemetry(
        &self,
        state: TelemetryStateView,
    ) -> Result<RunnerStatusView, ServiceError> {
        self.built()?.engine.confirm_telemetry(state)
    }

    fn skill_targets(&self) -> Result<Vec<SkillTargetView>, ServiceError> {
        self.built()?.engine.skill_targets()
    }

    fn run_preview(
        &self,
        kind: SkillOperationKind,
        request: &SkillSourceRequest,
    ) -> Result<RunPreviewView, ServiceError> {
        self.built()?.engine.run_preview(kind, request)
    }

    fn find(
        &self,
        query: &str,
        cancel: &CancelToken,
        progress: &mut dyn FnMut(SkillProgressEvent),
    ) -> Result<SkillFindView, ServiceError> {
        self.built()?.engine.find(query, cancel, progress)
    }

    fn installed(&self) -> Result<InstalledSkillsView, ServiceError> {
        self.built()?.engine.installed()
    }

    fn preview(
        &self,
        request: &SkillSourceRequest,
        cancel: &CancelToken,
        progress: &mut dyn FnMut(SkillProgressEvent),
    ) -> Result<SkillPreviewView, ServiceError> {
        let b = self.built()?;
        let v = b.engine.preview(request, cancel, progress)?;
        Ok(scrub_preview(&b.redactor, v))
    }

    fn plan_install(&self, preview: SkillPreviewId) -> Result<Vec<SkillPlanView>, ServiceError> {
        let b = self.built()?;
        let plans = b.engine.plan_install(preview)?;
        Ok(plans
            .into_iter()
            .map(|p| scrub_plan(&b.redactor, p))
            .collect())
    }

    fn plan_update(
        &self,
        skill: &SkillRef,
        cancel: &CancelToken,
        progress: &mut dyn FnMut(SkillProgressEvent),
    ) -> Result<(SkillPreviewView, SkillPlanView), ServiceError> {
        let b = self.built()?;
        let (v, p) = b.engine.plan_update(skill, cancel, progress)?;
        Ok((scrub_preview(&b.redactor, v), scrub_plan(&b.redactor, p)))
    }

    fn plan_remove(&self, skill: &SkillRef) -> Result<SkillPlanView, ServiceError> {
        let b = self.built()?;
        let p = b.engine.plan_remove(skill)?;
        Ok(scrub_plan(&b.redactor, p))
    }

    fn init(
        &self,
        name: &str,
        targets: &[SkillTargetId],
        cancel: &CancelToken,
        progress: &mut dyn FnMut(SkillProgressEvent),
    ) -> Result<SkillInitView, ServiceError> {
        let b = self.built()?;
        let v = b.engine.init(name, targets, cancel, progress)?;
        Ok(SkillInitView {
            preview: scrub_preview(&b.redactor, v.preview),
        })
    }

    fn confirm_skill_plan(
        &self,
        plan: PlanId,
        token: ConfirmToken,
        acknowledged: &[WarningKind],
        package_confirmed: bool,
        hook_confirmed: bool,
    ) -> Result<(), ServiceError> {
        self.built()?.engine.confirm_skill_plan(
            plan,
            token,
            acknowledged,
            package_confirmed,
            hook_confirmed,
        )
    }

    fn apply_skill_plan(
        &self,
        plan: PlanId,
        cancel: &CancelToken,
    ) -> Result<SkillApplyView, ServiceError> {
        self.built()?.engine.apply_skill_plan(plan, cancel)
    }

    fn cancel_skill_plan(&self, plan: PlanId) -> Result<(), ServiceError> {
        self.built()?.engine.cancel_skill_plan(plan)
    }

    fn discard_preview(&self, preview: SkillPreviewId) -> Result<(), ServiceError> {
        self.built()?.engine.discard_preview(preview)
    }
}
