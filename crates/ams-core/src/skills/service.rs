//! `SkillsEngine`: the [`SkillsService`] of the skills command center over the staged runner port and the
//! folder engine. The runner only ever writes a staging profile; the staged result passes the package gate
//! and is converted into a reviewed folder plan that the folder engine applies (AMS-D51, AMS-D91 to AMS-D96).
//! Every failure is the four-part text of INV-15 with an `AMS-SKL-NNN` or `AMS-ENG-NNN` code.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use ams_adapter_api::capability::Reload;
use ams_adapter_api::model::ArtifactKind;
use ams_service_api::{CancelToken as UiCancel, ServiceError, SkillsService};
use ams_view::{
    ConfirmToken as ViewToken, OpId, InstallModeView, InstalledSkillView, InstalledSkillsView,
    PlanId as ViewPlanId, RunPreviewView, RunnerStateView, RunnerStatusView, SafeText,
    SkillApplyView, SkillChangeKind, SkillChangeRow, SkillFileView, SkillFindView,
    SkillFindingView, SkillHitView, SkillHookView, SkillInitView, SkillOperationKind,
    SkillPackageView, SkillPlanView, SkillPreviewId, SkillPreviewView, SkillProgressEvent,
    SkillRef, SkillSourceRequest, SkillStageView, SkillTargetId, SkillTargetView,
    TelemetryStateView, WarningKind as ViewWarning,
};

use super::command::{RunnerAgent, SkillCommand, SourceKind, classify_source};
use super::failure::{SkillsFailure, runner_code_of};
use super::gate::{
    CheckedSkill, InstalledSet, StagedProfile, candidate_of, check_package, check_profile,
    edited_locally, record_of,
};
use super::parse::{FindResult, parse_add_json, parse_find};
use super::port::{
    InstallRecord, RunEnd, RunOutput, SkillFolders, SkillsRunnerPort, SkillsState, StageId,
    Telemetry,
};
use crate::engine::Engine;
use crate::error::{EngineError, Recovery};
use crate::folder::{FolderRequest, FolderReview};
use crate::folderports::{FolderPort, FolderTarget};
use crate::ops::{ConfirmToken, Operation, PlanId};
use crate::plan::TargetRef;
use crate::present::{user_facing, user_facing_apply};
use crate::process::CancelToken;
use crate::redact::Redactor;
use crate::tree::{CandidateTree, FileChangeKind, TreeCaps};

/// One client skill root the user can pick.
#[derive(Clone, Debug)]
pub struct SkillTarget {
    pub id: SkillTargetId,
    pub label: String,
    pub target: TargetRef,
    /// The runner agent whose root this is.
    pub agent: RunnerAgent,
    /// Other clients read the same root (the shared agents folder).
    pub shared_root: bool,
    pub note: Option<String>,
}

#[derive(Debug)]
struct Item {
    target: SkillTargetId,
    folder: String,
    tree: CandidateTree,
    hooks: bool,
}

#[derive(Debug)]
struct Preview {
    stage: Option<StageId>,
    kind: SourceKind,
    source: String,
    items: Vec<Item>,
    blocked: bool,
    /// `Some(name)` for an update of an installed skill: the plan is an `Update`.
    replacing: Option<String>,
    open_plans: usize,
}

#[derive(Debug)]
struct PlanState {
    preview: Option<u64>,
    target: SkillTargetId,
    name: String,
    hooks: bool,
    remove: bool,
    /// A restore of an earlier snapshot: the record is refreshed from the restored folder.
    restore: bool,
    record: Option<InstallRecord>,
}

#[derive(Debug, Default)]
struct Inner {
    previews: BTreeMap<u64, Preview>,
    plans: BTreeMap<u64, PlanState>,
}

pub struct SkillsEngine {
    engine: Arc<Engine>,
    folders: Arc<dyn FolderPort>,
    runner: Arc<dyn SkillsRunnerPort>,
    listing: Arc<dyn SkillFolders>,
    state: Arc<dyn SkillsState>,
    targets: Vec<SkillTarget>,
    /// The central redactor (INV-17, INV-18): the runner port turns paths into tokens, and every text that
    /// came from a package or the runner also passes the secret rules here before a screen, the log or
    /// the database can hold it.
    redactor: Redactor,
    caps: TreeCaps,
    inner: Mutex<Inner>,
    next: AtomicU64,
}

impl std::fmt::Debug for SkillsEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SkillsEngine")
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn text(s: impl Into<String>) -> SafeText {
    SafeText::__from_redactor(s.into())
}

fn fail(f: SkillsFailure) -> ServiceError {
    f.user_error()
}

fn engine_error(e: &EngineError) -> ServiceError {
    user_facing(e, Recovery::NotNeeded)
}

fn state_view(t: Telemetry) -> TelemetryStateView {
    match t {
        Telemetry::Off => TelemetryStateView::Off,
        Telemetry::On => TelemetryStateView::On,
    }
}

fn reload_text(r: Reload) -> Option<&'static str> {
    match r {
        Reload::None | Reload::Automatic => None,
        Reload::ReloadWindow => Some("Reload the client window so it sees the change."),
        Reload::RestartClient => Some("Restart the client so it sees the change."),
        Reload::NewSession => Some("Start a new session in the client so it sees the change."),
        Reload::Unknown => Some("Restart the client if it does not show the change."),
    }
}

fn caps_text(c: &TreeCaps) -> String {
    format!(
        "{} MiB total, {} MiB per file, {} files, depth {}; a package above {} MiB or {} files needs a confirmation",
        c.max_total_bytes >> 20,
        c.max_file_bytes >> 20,
        c.max_files,
        c.max_depth,
        c.confirm_bytes >> 20,
        c.confirm_files
    )
}

fn warning_text(k: ViewWarning) -> &'static str {
    match k {
        ViewWarning::SnapshotCap => {
            "The new snapshot would pass the total snapshot size; older snapshots are pruned first."
        }
        ViewWarning::SharedSource => "Other clients read this skill folder too.",
        ViewWarning::UnverifiedVersion => "The client version is not verified for this write.",
        ViewWarning::ChangedSincePlan => "The folder changed after the plan was made.",
        ViewWarning::MultiTarget => "This operation changes every folder listed below.",
        _ => "Review this warning before you apply.",
    }
}
impl SkillsEngine {
    pub fn new(
        engine: Arc<Engine>,
        folders: Arc<dyn FolderPort>,
        runner: Arc<dyn SkillsRunnerPort>,
        listing: Arc<dyn SkillFolders>,
        state: Arc<dyn SkillsState>,
        targets: Vec<SkillTarget>,
    ) -> Self {
        Self {
            engine,
            folders,
            runner,
            listing,
            state,
            targets,
            redactor: Redactor::new(),
            caps: TreeCaps::D58,
            inner: Mutex::new(Inner::default()),
            next: AtomicU64::new(1),
        }
    }

    /// A text of a package or of the runner for a screen: paths become tokens, then the secret rules apply.
    fn safe_str(&self, s: &str) -> String {
        self.redactor
            .redact_text(&self.runner.redact(s))
            .as_str()
            .to_owned()
    }

    fn safe(&self, s: &str) -> SafeText {
        text(self.safe_str(s))
    }

    fn target(&self, id: SkillTargetId) -> Result<&SkillTarget, ServiceError> {
        self.targets
            .iter()
            .find(|t| t.id == id)
            .ok_or_else(|| fail(SkillsFailure::TargetUnavailable))
    }

    fn writable(&self, t: &SkillTarget) -> bool {
        self.engine
            .offered_operations(&t.target, ArtifactKind::Skill)
            .contains(&Operation::AddBinding)
    }

    fn telemetry(&self) -> (Telemetry, bool) {
        match self.state.telemetry() {
            Some(t) => (t, true),
            None => (Telemetry::Off, false),
        }
    }

    fn require_confirmed(&self) -> Result<Telemetry, ServiceError> {
        match self.state.telemetry() {
            Some(t) => Ok(t),
            None => Err(fail(SkillsFailure::TelemetryNotConfirmed)),
        }
    }

    fn key(t: SkillTargetId, name: &str) -> String {
        format!("{}/{}", t.0, name)
    }

    fn display_command(&self, cmd: &SkillCommand) -> Result<String, ServiceError> {
        cmd.display().map(|c| self.safe_str(&c)).map_err(fail)
    }

    /// Reads a failed run into a failure with the runner's own code as the cause.
    fn run_failure(&self, o: &RunOutput) -> ServiceError {
        let f = match o.end {
            RunEnd::SpawnFailed => SkillsFailure::SpawnFailed,
            RunEnd::Timeout => SkillsFailure::Timeout,
            RunEnd::Cancelled => SkillsFailure::Cancelled,
            RunEnd::OutputLimit => SkillsFailure::OutputLimit,
            RunEnd::Exit(_) => runner_code_of(&o.err)
                .or_else(|| runner_code_of(&o.out))
                .map(SkillsFailure::from_runner_code)
                .unwrap_or(SkillsFailure::RunnerFailed),
        };
        let mut e = f.user_error();
        if let Some(code) = runner_code_of(&o.err).or_else(|| runner_code_of(&o.out))
            && code.chars().all(|c| c.is_ascii_uppercase() || c == '_')
        {
            e.cause = Some(text(format!("The runner reported {code}.")));
        }
        e
    }

    /// Checks the runner, begins a stage, runs one command and returns its output; the stage is ended on every
    /// failure path.
    fn staged_run(
        &self,
        label: &str,
        cmd: &SkillCommand,
        cancel: &UiCancel,
        progress: &mut dyn FnMut(SkillProgressEvent),
    ) -> Result<(StageId, RunOutput), ServiceError> {
        let telemetry = self.require_confirmed()?;
        progress(SkillProgressEvent::Stage(SkillStageView::CheckRunner));
        self.runner.check_runner().map_err(fail)?;
        progress(SkillProgressEvent::Stage(SkillStageView::Stage));
        let stage = self.runner.begin(label, telemetry).map_err(fail)?;
        progress(SkillProgressEvent::Stage(SkillStageView::Fetch));
        let core_cancel = CancelToken(cancel.flag());
        let out = self.runner.run(stage, cmd, &core_cancel);
        for l in out.out.lines().chain(out.err.lines()).take(200) {
            let l = l.trim();
            if !l.is_empty() {
                progress(SkillProgressEvent::Line(self.safe(l)));
            }
        }
        if out.end == RunEnd::Cancelled || cancel.is_cancelled() {
            self.runner.end(stage);
            progress(SkillProgressEvent::Stage(SkillStageView::Cancelled));
            return Err(fail(SkillsFailure::Cancelled));
        }
        Ok((stage, out))
    }

    fn installed_set(&self, replacing: Option<&str>) -> InstalledSet {
        let mut names = Vec::new();
        for t in &self.targets {
            if let Ok(root) = self
                .folders
                .resolve_root(&t.target.adapter, &t.target.source)
                && root.exists
                && let Ok(list) = self.listing.list(&root.root)
            {
                names.extend(list.into_iter().map(|(n, _)| n));
            }
        }
        let set = InstalledSet::new(names);
        match replacing {
            Some(r) => set.without(r),
            None => set,
        }
    }

    fn package_view(&self, s: &CheckedSkill) -> SkillPackageView {
        let mut files: Vec<SkillFileView> = s
            .files
            .iter()
            .map(|(rel, fp)| SkillFileView {
                path: self.safe(rel),
                bytes: fp.size,
                executable: s.executables.contains(rel),
            })
            .collect();
        files.sort_by(|a, b| a.path.as_str().cmp(b.path.as_str()));
        SkillPackageView {
            index: u32::try_from(s.index).unwrap_or(u32::MAX),
            name: self.safe(&s.folder),
            description: self.safe(&s.description),
            files,
            hooks: s
                .hooks
                .iter()
                .map(|h| SkillHookView {
                    file: self.safe(&h.file),
                    content: self.safe(&h.text),
                })
                .collect(),
            total_bytes: s.stats.bytes,
        }
    }

    /// A preview whose package the gate blocked before any run: the findings are shown and no plan exists.
    fn register_blocked(
        &self,
        report: &super::gate::Report,
        source: &str,
        kind: SourceKind,
        replacing: Option<&str>,
        command: String,
    ) -> SkillPreviewView {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        lock(&self.inner).previews.insert(
            id,
            Preview {
                stage: None,
                kind,
                source: source.trim().to_owned(),
                items: Vec::new(),
                blocked: true,
                replacing: replacing.map(str::to_owned),
                open_plans: 0,
            },
        );
        let mut findings: Vec<SkillFindingView> = report
            .findings
            .iter()
            .map(|f| SkillFindingView {
                text: text(f.ui_text()),
                blocking: f.severity() == super::gate::Severity::Block,
            })
            .collect();
        findings.sort_by_key(|f| !f.blocking);
        SkillPreviewView {
            id: SkillPreviewId(id),
            command: text(command),
            telemetry: state_view(self.telemetry().0),
            skills: Vec::new(),
            findings,
            caps: text(caps_text(&self.caps)),
            file_count: 0,
            total_bytes: 0,
            needs_package_confirmation: false,
            needs_hook_confirmation: false,
            blocked: true,
        }
    }
    /// Fetches a package into a staged profile, inspects it and registers the preview.
    #[allow(clippy::too_many_arguments)]
    fn stage_preview(
        &self,
        source: &str,
        skill: Option<&str>,
        targets: &[SkillTargetId],
        allow_insecure: bool,
        replacing: Option<&str>,
        cancel: &UiCancel,
        progress: &mut dyn FnMut(SkillProgressEvent),
    ) -> Result<SkillPreviewView, ServiceError> {
        let kind = classify_source(source, allow_insecure).map_err(fail)?;
        if targets.is_empty() {
            return Err(fail(SkillsFailure::TargetUnavailable));
        }
        let mut resolved: Vec<&SkillTarget> = Vec::new();
        for id in targets {
            let t = self.target(*id)?;
            if !self.writable(t) {
                return Err(fail(SkillsFailure::TargetUnavailable));
            }
            resolved.push(t);
        }
        // a local folder is gated before the runner is called (AMS-D51)
        if kind == SourceKind::Local
            && let Some(tree) = self.runner.read_source(source).map_err(fail)?
        {
            let pre = check_package(&tree, &self.installed_set(replacing), &self.caps);
            if pre.report.blocked() {
                return Ok(self.register_blocked(
                    &pre.report,
                    source,
                    kind,
                    replacing,
                    self.display_command(&SkillCommand::AddList {
                        source: source.trim().to_owned(),
                    })
                    .unwrap_or_default(),
                ));
            }
        }
        let mut agents: Vec<RunnerAgent> = resolved.iter().map(|t| t.agent).collect();
        agents.sort();
        agents.dedup();
        let cmd = SkillCommand::Add {
            source: source.trim().to_owned(),
            skills: skill.map(|s| vec![s.to_owned()]).unwrap_or_default(),
            agents: agents.clone(),
        };
        let command_text = self.display_command(&cmd)?;
        let (stage, out) = self.staged_run("add", &cmd, cancel, progress)?;
        match self.after_add(
            stage, kind, source, &agents, &resolved, replacing, &cmd, &out, progress,
        ) {
            Ok((view_pre, preview)) => {
                let id = self.next.fetch_add(1, Ordering::SeqCst);
                let mut view = view_pre;
                view.id = SkillPreviewId(id);
                view.command = text(command_text);
                let mut preview = preview;
                if preview.items.is_empty() {
                    // nothing to apply: the staging folder is not needed any more
                    self.runner.end(stage);
                    preview.stage = None;
                }
                lock(&self.inner).previews.insert(id, preview);
                progress(SkillProgressEvent::Stage(SkillStageView::Done));
                Ok(view)
            }
            Err(e) => {
                self.runner.end(stage);
                Err(e)
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn after_add(
        &self,
        stage: StageId,
        kind: SourceKind,
        source: &str,
        agents: &[RunnerAgent],
        resolved: &[&SkillTarget],
        replacing: Option<&str>,
        _cmd: &SkillCommand,
        out: &RunOutput,
        progress: &mut dyn FnMut(SkillProgressEvent),
    ) -> Result<(SkillPreviewView, Preview), ServiceError> {
        // 1. the end of the process and the shape of the JSON, whatever the exit code says
        if !matches!(out.end, RunEnd::Exit(_)) {
            return Err(self.run_failure(out));
        }
        let exit = out.exit().unwrap_or(-1);
        let json = kind != SourceKind::WellKnown;
        if json {
            let parsed = parse_add_json(&out.out);
            let entries = match (&parsed, exit) {
                (Ok(e), _) => e.clone(),
                (Err(_), 0) => return Err(fail(SkillsFailure::ContractChange)),
                (Err(_), _) => return Err(self.run_failure(out)),
            };
            if exit != 0 {
                if entries.iter().any(|e| e.status == "installed") {
                    // exit 1 while the JSON says `installed`: a failed mutation, the staging is rolled back
                    return Err(fail(SkillsFailure::UntrackedInstall));
                }
                return Err(self.run_failure(out));
            }
            if entries.iter().any(|e| e.status == "failed") {
                return Err(self.run_failure(out));
            }
            if entries.iter().any(|e| e.mode != "copy") {
                // `--copy` was passed: a different mode is a changed contract (AMS-D99)
                return Err(fail(SkillsFailure::ContractChange));
            }
            if entries.is_empty() {
                return Err(fail(SkillsFailure::NothingInstalled));
            }
        } else if exit != 0 {
            // a well-known source has no JSON mode (AMS-D62): the exit code and the staged result decide
            return Err(self.run_failure(out));
        }
        // 2. the staged profile and the gate
        progress(SkillProgressEvent::Stage(SkillStageView::Inspect));
        let profile: StagedProfile = self
            .runner
            .inspect(stage, agents, kind != SourceKind::Git)
            .map_err(fail)?;
        let installed = self.installed_set(replacing);
        let checked = check_profile(&profile, &installed, &self.caps);
        let mut findings: Vec<SkillFindingView> = checked
            .report
            .findings
            .iter()
            .map(|f| SkillFindingView {
                text: text(f.ui_text()),
                blocking: f.severity() == super::gate::Severity::Block,
            })
            .collect();
        findings.sort_by_key(|f| !f.blocking);
        let blocked = checked.blocked();
        if !blocked && checked.roots.iter().all(|(_, p)| p.skills.is_empty()) {
            return Err(fail(SkillsFailure::NothingInstalled));
        }
        let mut items = Vec::new();
        let mut skills_view: Vec<SkillPackageView> = Vec::new();
        let mut total_bytes = 0u64;
        let mut file_count = 0u64;
        let mut needs_confirm = false;
        let mut hook_confirm = false;
        if !blocked {
            for (i, (rel, tree)) in profile.requested_roots.iter().enumerate() {
                let Some((_, pkg)) = checked.roots.get(i) else {
                    continue;
                };
                if i == 0 {
                    total_bytes = pkg.total_bytes;
                    file_count = pkg.file_count;
                    needs_confirm = pkg.report.has(super::gate::Code::LargePackage);
                }
                for s in &pkg.skills {
                    if i == 0 {
                        skills_view.push(self.package_view(s));
                        hook_confirm |= !s.hooks.is_empty();
                    }
                    let cand = candidate_of(&tree.subtree(&s.folder), s)
                        .map_err(|_| fail(SkillsFailure::PlanFailed))?;
                    for t in resolved.iter().filter(|t| t.agent.root() == rel.as_str()) {
                        items.push(Item {
                            target: t.id,
                            folder: s.folder.clone(),
                            tree: cand.clone(),
                            hooks: !s.hooks.is_empty(),
                        });
                    }
                }
            }
        }
        let view = SkillPreviewView {
            id: SkillPreviewId(0),
            command: text(""),
            telemetry: state_view(self.telemetry().0),
            skills: skills_view,
            findings,
            caps: text(caps_text(&self.caps)),
            file_count,
            total_bytes,
            needs_package_confirmation: needs_confirm,
            needs_hook_confirmation: hook_confirm,
            blocked,
        };
        Ok((
            view,
            Preview {
                stage: Some(stage),
                kind,
                source: source.trim().to_owned(),
                items,
                blocked,
                replacing: replacing.map(str::to_owned),
                open_plans: 0,
            },
        ))
    }

    fn plan_view(
        &self,
        review: &FolderReview,
        target: &SkillTarget,
        name: &str,
        hooks: bool,
        edited: bool,
    ) -> SkillPlanView {
        let plan = &review.plan;
        let changes = plan
            .changes
            .iter()
            .map(|c| SkillChangeRow {
                kind: match c.kind {
                    FileChangeKind::Add => SkillChangeKind::Added,
                    FileChangeKind::Change => SkillChangeKind::Changed,
                    FileChangeKind::Remove => SkillChangeKind::Removed,
                },
                path: self.safe(&format!("{name}/{}", c.rel)),
                bytes: match c.after {
                    crate::ops::FileFp::Present { len, .. } => len,
                    crate::ops::FileFp::Absent => match c.before {
                        crate::ops::FileFp::Present { len, .. } => len,
                        crate::ops::FileFp::Absent => 0,
                    },
                },
            })
            .collect();
        let mut warnings: Vec<SafeText> = plan
            .warnings
            .iter()
            .map(|w| text(warning_text(w.kind)))
            .collect();
        if edited {
            warnings.push(text(
                "The installed folder was edited after AMS installed it; the update replaces those edits. A snapshot is taken first.",
            ));
        }
        SkillPlanView {
            plan: ViewPlanId(plan.id.0),
            token: ViewToken(review.token.0),
            target: target.id,
            target_label: text(target.label.clone()),
            folder_display: self.safe(&plan.display),
            skill: self.safe(name),
            changes,
            warnings,
            required_acks: plan.required_acks(),
            needs_package_confirmation: plan.needs_package_confirmation,
            needs_hook_confirmation: hooks,
            edited_locally: edited,
            rollback_note: text(
                "A snapshot of the folder is taken first. If the write or the check after it fails, the old folder is put back exactly.",
            ),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn plan_one(
        &self,
        inner: &mut Inner,
        preview: Option<u64>,
        t: &SkillTarget,
        item: &Item,
        update: bool,
        record: Option<InstallRecord>,
        source: Option<(SourceKind, String)>,
    ) -> Result<SkillPlanView, ServiceError> {
        let req = if update {
            FolderRequest::Update {
                target: t.target.clone(),
                name: item.folder.clone(),
                tree: item.tree.clone(),
            }
        } else {
            FolderRequest::Install {
                target: t.target.clone(),
                name: item.folder.clone(),
                tree: item.tree.clone(),
            }
        };
        let review = self
            .engine
            .create_folder_plan(req)
            .map_err(|e| engine_error(&e))?;
        let edited = match (&record, update) {
            (Some(r), true) => edited_locally(
                &review.plan.before.tree().cloned().unwrap_or_default(),
                &r.files,
            ),
            _ => false,
        };
        let rec = source.map(|(kind, src)| InstallRecord {
            kind,
            source: src,
            files: record_of(&item.tree),
        });
        inner.plans.insert(
            review.plan.id.0,
            PlanState {
                preview,
                target: t.id,
                name: item.folder.clone(),
                hooks: item.hooks,
                remove: false,
                restore: false,
                record: rec,
            },
        );
        Ok(self.plan_view(&review, t, &item.folder, item.hooks, edited))
    }
}

impl SkillsService for SkillsEngine {
    fn runner_status(&self) -> Result<RunnerStatusView, ServiceError> {
        let (t, confirmed) = self.telemetry();
        let base =
            |state, node: Option<String>, runner: Option<String>, summary: &str| RunnerStatusView {
                state,
                node: node.map(text),
                runner: runner.map(text),
                telemetry: state_view(t),
                telemetry_confirmed: confirmed,
                summary: text(summary),
            };
        Ok(match self.runner.check_runner() {
            Ok(id) => base(
                RunnerStateView::Ready,
                Some(format!("v{}.{}.{}", id.node.0, id.node.1, id.node.2)),
                Some(id.runner_version),
                "The skills runner is ready.",
            ),
            Err(SkillsFailure::NodeMissing) => base(
                RunnerStateView::NodeMissing,
                None,
                None,
                SkillsFailure::NodeMissing.what_failed(),
            ),
            Err(SkillsFailure::NodeTooOld) => base(
                RunnerStateView::NodeTooOld,
                None,
                None,
                SkillsFailure::NodeTooOld.what_failed(),
            ),
            Err(SkillsFailure::RunnerVersionMismatch) => base(
                RunnerStateView::RunnerVersionMismatch,
                None,
                None,
                SkillsFailure::RunnerVersionMismatch.what_failed(),
            ),
            Err(_) => base(
                RunnerStateView::RunnerMissing,
                None,
                None,
                SkillsFailure::RunnerMissing.what_failed(),
            ),
        })
    }

    fn confirm_telemetry(
        &self,
        state: TelemetryStateView,
    ) -> Result<RunnerStatusView, ServiceError> {
        self.state.set_telemetry(match state {
            TelemetryStateView::Off => Telemetry::Off,
            TelemetryStateView::On => Telemetry::On,
        });
        self.runner_status()
    }

    fn skill_targets(&self) -> Result<Vec<SkillTargetView>, ServiceError> {
        Ok(self
            .targets
            .iter()
            .map(|t| {
                let root = self
                    .folders
                    .resolve_root(&t.target.adapter, &t.target.source)
                    .ok();
                SkillTargetView {
                    id: t.id,
                    label: text(t.label.clone()),
                    root_display: text(root.map(|r| r.display).unwrap_or_default()),
                    writable: self.writable(t),
                    shared_root: t.shared_root,
                    note: t.note.clone().map(text),
                }
            })
            .collect())
    }

    fn run_preview(
        &self,
        kind: SkillOperationKind,
        request: &SkillSourceRequest,
    ) -> Result<RunPreviewView, ServiceError> {
        if request.mode == InstallModeView::Link {
            return Err(fail(SkillsFailure::ModeRefused));
        }
        let (t, confirmed) = self.telemetry();
        let mut agents: Vec<RunnerAgent> = Vec::new();
        for id in &request.targets {
            agents.push(self.target(*id)?.agent);
        }
        agents.sort();
        agents.dedup();
        let cmd = match kind {
            SkillOperationKind::Find => SkillCommand::Find {
                query: request.source.clone(),
            },
            SkillOperationKind::Remove => SkillCommand::Remove {
                names: vec![request.source.clone()],
                agents,
            },
            SkillOperationKind::Init => SkillCommand::Init {
                name: request.source.clone(),
            },
            SkillOperationKind::Preview | SkillOperationKind::Update => {
                classify_source(&request.source, request.allow_insecure_source).map_err(fail)?;
                SkillCommand::Add {
                    source: request.source.trim().to_owned(),
                    skills: request.skill.clone().into_iter().collect(),
                    agents,
                }
            }
        };
        Ok(RunPreviewView {
            command: text(self.display_command(&cmd)?),
            telemetry: state_view(t),
            needs_telemetry_choice: !confirmed,
            mutates_staging: cmd.mutates_staging(),
        })
    }

    fn find(
        &self,
        query: &str,
        cancel: &UiCancel,
        progress: &mut dyn FnMut(SkillProgressEvent),
    ) -> Result<SkillFindView, ServiceError> {
        let cmd = SkillCommand::Find {
            query: query.to_owned(),
        };
        let command = self.display_command(&cmd)?;
        let (stage, out) = self.staged_run("find", &cmd, cancel, progress)?;
        self.runner.end(stage);
        if !matches!(out.end, RunEnd::Exit(0)) {
            return Err(self.run_failure(&out));
        }
        let hits = match parse_find(&out.out).map_err(|_| fail(SkillsFailure::ContractChange))? {
            FindResult::Hits(h) => h,
            FindResult::NoResults { .. } => Vec::new(),
        };
        progress(SkillProgressEvent::Stage(SkillStageView::Done));
        Ok(SkillFindView {
            query: self.safe(query),
            hits: hits
                .into_iter()
                .map(|h| SkillHitView {
                    source: self.safe(&h.source),
                    skill: self.safe(&h.skill),
                    installs_text: text(h.installs_text),
                    installs: h.installs,
                    url: h.url.map(|u| self.safe(&u)),
                })
                .collect(),
            command: text(command),
        })
    }

    fn installed(&self) -> Result<InstalledSkillsView, ServiceError> {
        let mut rows = Vec::new();
        for t in &self.targets {
            let Ok(root) = self
                .folders
                .resolve_root(&t.target.adapter, &t.target.source)
            else {
                continue;
            };
            if !root.exists {
                continue;
            }
            let Ok(list) = self.listing.list(&root.root) else {
                continue;
            };
            for (name, linked) in list {
                let rec = self.state.record(&Self::key(t.id, &name));
                let obs = self
                    .folders
                    .observe(
                        &FolderTarget {
                            root: root.root.clone(),
                            name: name.clone(),
                        },
                        &self.caps,
                    )
                    .ok();
                let edited = match (&rec, &obs) {
                    (Some(r), Some(o)) => edited_locally(&o.tree, &r.files),
                    _ => false,
                };
                let version = obs
                    .as_ref()
                    .map(|o| crate::snapshot::hex(&o.tree.digest()[..6]));
                rows.push(InstalledSkillView {
                    target: t.id,
                    target_label: text(t.label.clone()),
                    name: self.safe(&name),
                    folder_display: self.safe(&format!("{}/{}", root.display, name)),
                    source: rec.map(|r| self.safe(&format!("{} {}", r.kind.label(), r.source))),
                    version: version.map(text),
                    edited_locally: edited,
                    linked,
                });
            }
        }
        Ok(InstalledSkillsView { rows })
    }

    fn preview(
        &self,
        request: &SkillSourceRequest,
        cancel: &UiCancel,
        progress: &mut dyn FnMut(SkillProgressEvent),
    ) -> Result<SkillPreviewView, ServiceError> {
        if request.mode == InstallModeView::Link {
            return Err(fail(SkillsFailure::ModeRefused));
        }
        self.stage_preview(
            &request.source,
            request.skill.as_deref(),
            &request.targets,
            request.allow_insecure_source,
            None,
            cancel,
            progress,
        )
    }

    fn plan_install(&self, preview: SkillPreviewId) -> Result<Vec<SkillPlanView>, ServiceError> {
        let mut inner = lock(&self.inner);
        let (items, kind, source, blocked, replacing) = {
            let p = inner
                .previews
                .get(&preview.0)
                .ok_or_else(|| fail(SkillsFailure::UnknownPreview))?;
            (
                p.items
                    .iter()
                    .map(|i| Item {
                        target: i.target,
                        folder: i.folder.clone(),
                        tree: i.tree.clone(),
                        hooks: i.hooks,
                    })
                    .collect::<Vec<_>>(),
                p.kind,
                p.source.clone(),
                p.blocked,
                p.replacing.clone(),
            )
        };
        if blocked || items.is_empty() {
            return Err(fail(SkillsFailure::GateBlocked));
        }
        let mut views = Vec::new();
        let mut made: Vec<u64> = Vec::new();
        for item in &items {
            let t = self.target(item.target)?;
            let record = self.state.record(&Self::key(t.id, &item.folder));
            let update = replacing.is_some();
            match self.plan_one(
                &mut inner,
                Some(preview.0),
                t,
                item,
                update,
                record,
                Some((kind, source.clone())),
            ) {
                Ok(v) => {
                    made.push(v.plan.0);
                    views.push(v);
                }
                Err(e) => {
                    for id in made {
                        let _ = self.engine.cancel_folder_plan(PlanId(id));
                        inner.plans.remove(&id);
                    }
                    return Err(e);
                }
            }
        }
        if let Some(p) = inner.previews.get_mut(&preview.0) {
            p.open_plans += views.len();
        }
        Ok(views)
    }

    fn plan_update(
        &self,
        skill: &SkillRef,
        cancel: &UiCancel,
        progress: &mut dyn FnMut(SkillProgressEvent),
    ) -> Result<(SkillPreviewView, SkillPlanView), ServiceError> {
        let rec = self
            .state
            .record(&Self::key(skill.target, &skill.name))
            .ok_or_else(|| fail(SkillsFailure::SourceRefused))?;
        // AMS-D68: an update is an add of the stored source again, with a diff preview of the staged result
        // against the installed folder and a warning when the installed folder was edited locally. The
        // runner's own `update` needs a real lock file, which AMS never writes.
        let view = self.stage_preview(
            &rec.source,
            Some(&skill.name),
            &[skill.target],
            true,
            Some(&skill.name),
            cancel,
            progress,
        )?;
        let id = view.id;
        match self.plan_install(id) {
            Ok(mut plans) if plans.len() == 1 => Ok((view, plans.remove(0))),
            Ok(_) => {
                let _ = self.discard_preview(id);
                Err(fail(SkillsFailure::PlanFailed))
            }
            Err(e) => {
                let _ = self.discard_preview(id);
                Err(e)
            }
        }
    }

    fn plan_remove(&self, skill: &SkillRef) -> Result<SkillPlanView, ServiceError> {
        let t = self.target(skill.target)?;
        let review = self
            .engine
            .create_folder_plan(FolderRequest::Remove {
                target: t.target.clone(),
                name: skill.name.clone(),
            })
            .map_err(|e| engine_error(&e))?;
        lock(&self.inner).plans.insert(
            review.plan.id.0,
            PlanState {
                preview: None,
                target: t.id,
                name: skill.name.clone(),
                hooks: false,
                remove: true,
                restore: false,
                record: None,
            },
        );
        Ok(self.plan_view(&review, t, &skill.name, false, false))
    }

    fn plan_restore(&self, operation: OpId) -> Result<SkillPlanView, ServiceError> {
        // the folder engine puts back the tree an earlier install, update or remove replaced (AMS-D82)
        let review = self
            .engine
            .create_folder_plan(FolderRequest::Restore {
                operation: crate::ops::OperationId(operation.0),
            })
            .map_err(|e| engine_error(&e))?;
        let plan = &review.plan;
        let target = self
            .targets
            .iter()
            .find(|t| t.target.adapter == plan.adapter && t.target.source == plan.source)
            .ok_or_else(|| fail(SkillsFailure::TargetUnavailable))?;
        let name = plan.target.name.clone();
        lock(&self.inner).plans.insert(
            plan.id.0,
            PlanState {
                preview: None,
                target: target.id,
                name: name.clone(),
                hooks: false,
                remove: false,
                restore: true,
                record: None,
            },
        );
        Ok(self.plan_view(&review, target, &name, false, false))
    }

    fn init(
        &self,
        name: &str,
        targets: &[SkillTargetId],
        cancel: &UiCancel,
        progress: &mut dyn FnMut(SkillProgressEvent),
    ) -> Result<SkillInitView, ServiceError> {
        let cmd = SkillCommand::Init {
            name: name.to_owned(),
        };
        let command = self.display_command(&cmd)?;
        if targets.is_empty() {
            return Err(fail(SkillsFailure::TargetUnavailable));
        }
        let mut resolved = Vec::new();
        for id in targets {
            let t = self.target(*id)?;
            if !self.writable(t) {
                return Err(fail(SkillsFailure::TargetUnavailable));
            }
            resolved.push(t);
        }
        let (stage, out) = self.staged_run("init", &cmd, cancel, progress)?;
        let result = (|| {
            if !matches!(out.end, RunEnd::Exit(0)) {
                return Err(self.run_failure(&out));
            }
            progress(SkillProgressEvent::Stage(SkillStageView::Inspect));
            let work = self.runner.work_tree(stage).map_err(fail)?;
            let installed = self.installed_set(None);
            let checked = check_package(&work, &installed, &self.caps);
            let findings: Vec<SkillFindingView> = checked
                .report
                .findings
                .iter()
                .map(|f| SkillFindingView {
                    text: text(f.ui_text()),
                    blocking: f.severity() == super::gate::Severity::Block,
                })
                .collect();
            let blocked = checked.report.blocked();
            let mut items = Vec::new();
            let mut skills_view = Vec::new();
            if !blocked {
                for s in &checked.skills {
                    skills_view.push(self.package_view(s));
                    let cand =
                        candidate_of(&work, s).map_err(|_| fail(SkillsFailure::PlanFailed))?;
                    for t in &resolved {
                        items.push(Item {
                            target: t.id,
                            folder: s.folder.clone(),
                            tree: cand.clone(),
                            hooks: !s.hooks.is_empty(),
                        });
                    }
                }
            }
            let hook_confirm = items.iter().any(|i: &Item| i.hooks);
            Ok((
                checked.total_bytes,
                checked.file_count,
                findings,
                blocked,
                skills_view,
                items,
                hook_confirm,
            ))
        })();
        match result {
            Err(e) => {
                self.runner.end(stage);
                Err(e)
            }
            Ok((total_bytes, file_count, findings, blocked, skills, items, hook_confirm)) => {
                let id = self.next.fetch_add(1, Ordering::SeqCst);
                let empty = items.is_empty();
                if empty {
                    self.runner.end(stage);
                }
                lock(&self.inner).previews.insert(
                    id,
                    Preview {
                        stage: (!empty).then_some(stage),
                        kind: SourceKind::Local,
                        source: String::new(),
                        items,
                        blocked,
                        replacing: None,
                        open_plans: 0,
                    },
                );
                progress(SkillProgressEvent::Stage(SkillStageView::Done));
                Ok(SkillInitView {
                    preview: SkillPreviewView {
                        id: SkillPreviewId(id),
                        command: text(command),
                        telemetry: state_view(self.telemetry().0),
                        skills,
                        findings,
                        caps: text(caps_text(&self.caps)),
                        file_count,
                        total_bytes,
                        needs_package_confirmation: false,
                        needs_hook_confirmation: hook_confirm,
                        blocked,
                    },
                })
            }
        }
    }

    fn confirm_skill_plan(
        &self,
        plan: ViewPlanId,
        token: ViewToken,
        acknowledged: &[ViewWarning],
        package_confirmed: bool,
        hook_confirmed: bool,
    ) -> Result<(), ServiceError> {
        let hooks = lock(&self.inner).plans.get(&plan.0).map(|p| p.hooks);
        let Some(hooks) = hooks else {
            return Err(engine_error(&EngineError::UnknownPlan));
        };
        if hooks && !hook_confirmed {
            // AMS-D59: a script hook needs its own confirmation, besides the confirmation of the operation
            return Err(fail(SkillsFailure::GateBlocked));
        }
        self.engine
            .confirm_folder(
                PlanId(plan.0),
                ConfirmToken(token.0),
                acknowledged,
                package_confirmed,
            )
            .map(|_| ())
            .map_err(|e| engine_error(&e))
    }

    fn apply_skill_plan(
        &self,
        plan: ViewPlanId,
        cancel: &UiCancel,
    ) -> Result<SkillApplyView, ServiceError> {
        let core_cancel = CancelToken(cancel.flag());
        let result = self
            .engine
            .apply_folder(PlanId(plan.0), &core_cancel, &mut |_| {});
        let st = lock(&self.inner).plans.remove(&plan.0);
        let report = match result {
            Ok(r) => r,
            Err(e) => {
                self.release(st.as_ref());
                return Err(user_facing_apply(&e));
            }
        };
        if let Some(st) = &st {
            let key = Self::key(st.target, &st.name);
            if st.remove {
                self.state.drop_record(&key);
            } else if st.restore {
                self.refresh_record(st);
            } else if let Some(r) = &st.record {
                self.state.put_record(&key, r.clone());
            }
        }
        self.release(st.as_ref());
        Ok(SkillApplyView {
            files: report.files,
            rescanned: true,
            reload_note: report.reload.iter().find_map(|r| reload_text(*r)).map(text),
            warnings: report
                .warnings
                .iter()
                .map(|w| text(warning_text(*w)))
                .collect(),
        })
    }

    fn cancel_skill_plan(&self, plan: ViewPlanId) -> Result<(), ServiceError> {
        self.engine
            .cancel_folder_plan(PlanId(plan.0))
            .map_err(|e| engine_error(&e))?;
        let st = lock(&self.inner).plans.remove(&plan.0);
        self.release(st.as_ref());
        Ok(())
    }

    fn discard_preview(&self, preview: SkillPreviewId) -> Result<(), ServiceError> {
        let p = lock(&self.inner).previews.remove(&preview.0);
        match p {
            Some(p) => {
                if let Some(s) = p.stage {
                    self.runner.end(s);
                }
                Ok(())
            }
            None => Err(fail(SkillsFailure::UnknownPreview)),
        }
    }
}

impl SkillsEngine {
    /// After a restore the recorded fingerprint follows the restored folder, so the folder is not shown as
    /// edited by hand; a restored removal has no record and stays unrecorded.
    fn refresh_record(&self, st: &PlanState) {
        let Some(t) = self.targets.iter().find(|t| t.id == st.target) else {
            return;
        };
        let key = Self::key(st.target, &st.name);
        let Some(mut rec) = self.state.record(&key) else {
            return;
        };
        let Ok(root) = self
            .folders
            .resolve_root(&t.target.adapter, &t.target.source)
        else {
            return;
        };
        match self.folders.observe(
            &FolderTarget {
                root: root.root,
                name: st.name.clone(),
            },
            &self.caps,
        ) {
            Ok(o) if !o.tree.is_empty() => {
                rec.files = o
                    .tree
                    .iter()
                    .filter_map(|(rel, fp)| match fp {
                        crate::ops::FileFp::Present { sha256, .. } => {
                            Some((rel.clone(), crate::snapshot::hex(sha256)))
                        }
                        crate::ops::FileFp::Absent => None,
                    })
                    .collect();
                self.state.put_record(&key, rec);
            }
            _ => self.state.drop_record(&key),
        }
    }

    /// A plan of a preview ended (applied or dropped): when it was the last one, the staging folder goes.
    fn release(&self, st: Option<&PlanState>) {
        let Some(pid) = st.and_then(|s| s.preview) else {
            return;
        };
        let mut inner = lock(&self.inner);
        let done = match inner.previews.get_mut(&pid) {
            Some(p) => {
                p.open_plans = p.open_plans.saturating_sub(1);
                p.open_plans == 0
            }
            None => false,
        };
        if done
            && let Some(p) = inner.previews.remove(&pid)
            && let Some(s) = p.stage
        {
            self.runner.end(s);
        }
    }
}
