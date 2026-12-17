//! Phase 4 view models of the skills command center (FR-MKT-1 to FR-MKT-13): runner status, the exact
//! command and the telemetry state shown before a run, find results, the installed list, the preview of a
//! staged package, the reviewed folder plan and the progress of a run.
//!
//! The same rules as the other view modules hold: every text is a [`SafeText`] that passed the redaction
//! of the skills gateway, sizes and counts are numbers, and no raw package name, lock key or path crosses
//! this boundary (a package file is shown as a relative display name, never as an absolute path).

use crate::{ConfirmToken, PlanId, SafeText, WarningKind};

/// An opaque handle for a skill target (one client skill root). The UI echoes it back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SkillTargetId(pub u32);

/// An opaque handle for a staged package that was previewed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SkillPreviewId(pub u64);

/// Where a skill is installed. Only the user scope exists (AMS-D3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkillScopeView {
    User,
}

/// How an install is written. Only `Copy` is offered (AMS-D99); a request for `Link` is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstallModeView {
    Copy,
    Link,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TelemetryStateView {
    Off,
    On,
}

/// What the runner check found (FR-MKT-1: Node 22.20 or later, the exact `skills` version).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunnerStateView {
    Ready,
    NodeMissing,
    NodeTooOld,
    RunnerMissing,
    RunnerVersionMismatch,
}

#[derive(Clone, Debug)]
pub struct RunnerStatusView {
    pub state: RunnerStateView,
    /// `v22.20.0`, when Node was found.
    pub node: Option<SafeText>,
    /// The pinned runner version that was found, when any.
    pub runner: Option<SafeText>,
    pub telemetry: TelemetryStateView,
    /// The user has seen the telemetry choice (INV-16). No runner run happens before it is true.
    pub telemetry_confirmed: bool,
    pub summary: SafeText,
}

/// One skill target the user can pick (a verified client skill root).
#[derive(Clone, Debug)]
pub struct SkillTargetView {
    pub id: SkillTargetId,
    pub label: SafeText,
    /// The tokenized root, such as `$HOME/.agents/skills`.
    pub root_display: SafeText,
    /// True when the row is verified and the app may write it.
    pub writable: bool,
    /// Other clients read the same root (the shared agents folder).
    pub shared_root: bool,
    pub note: Option<SafeText>,
}

/// The exact command and the telemetry state, shown before a run (FR-MKT-6, INV-16).
#[derive(Clone, Debug)]
pub struct RunPreviewView {
    /// For example `skills add <source> -g -y --json --copy --agent codex`. Paths are tokens.
    pub command: SafeText,
    pub telemetry: TelemetryStateView,
    /// The telemetry choice has not been shown yet; the UI shows it before the run.
    pub needs_telemetry_choice: bool,
    /// The run changes files in the staging profile (it never changes a real root).
    pub mutates_staging: bool,
}

#[derive(Clone, Debug)]
pub struct SkillHitView {
    /// `owner/repo`, or a host.
    pub source: SafeText,
    pub skill: SafeText,
    /// As printed, for example `218.1K`.
    pub installs_text: SafeText,
    pub installs: u64,
    pub url: Option<SafeText>,
}

#[derive(Clone, Debug)]
pub struct SkillFindView {
    pub query: SafeText,
    pub hits: Vec<SkillHitView>,
    pub command: SafeText,
}

#[derive(Clone, Debug)]
pub struct InstalledSkillView {
    pub target: SkillTargetId,
    pub target_label: SafeText,
    pub name: SafeText,
    /// Tokenized folder, such as `$HOME/.agents/skills/my-skill`.
    pub folder_display: SafeText,
    /// Source kind and the stored source as AMS recorded it at install time, without user info.
    pub source: Option<SafeText>,
    /// The content hash AMS recorded at install time (first 12 hex digits).
    pub version: Option<SafeText>,
    /// The installed folder no longer matches what AMS installed.
    pub edited_locally: bool,
    /// The folder is a link, not a copy.
    pub linked: bool,
}

#[derive(Clone, Debug)]
pub struct InstalledSkillsView {
    pub rows: Vec<InstalledSkillView>,
}

/// A source the user typed or picked, with the targets it is installed to.
#[derive(Clone, Debug)]
pub struct SkillSourceRequest {
    /// A folder, a git URL, an archive or a well-known URL, `owner/repo`. User input.
    pub source: String,
    /// Install only this skill of the source; `None` takes the one skill of the package or asks.
    pub skill: Option<String>,
    pub targets: Vec<SkillTargetId>,
    pub scope: SkillScopeView,
    pub mode: InstallModeView,
    /// An `http` source or a private address was confirmed by the user (AMS-D62).
    pub allow_insecure_source: bool,
}

/// What the gate found, as fixed sentences.
#[derive(Clone, Debug)]
pub struct SkillFindingView {
    pub text: SafeText,
    /// Blocks the plan; otherwise the user reviews it and continues.
    pub blocking: bool,
}

#[derive(Clone, Debug)]
pub struct SkillFileView {
    /// Relative display name inside the skill folder.
    pub path: SafeText,
    pub bytes: u64,
    /// An executable or script file (flagged for review, never run).
    pub executable: bool,
}

/// A script hook declared in the manifest. It is shown and confirmed, never run (AMS-D59).
#[derive(Clone, Debug)]
pub struct SkillHookView {
    pub file: SafeText,
    /// The redacted text of the hook declaration.
    pub content: SafeText,
}

#[derive(Clone, Debug)]
pub struct SkillPackageView {
    /// 1-based position in the package; the label shown instead of a raw name.
    pub index: u32,
    pub name: SafeText,
    pub description: SafeText,
    pub files: Vec<SkillFileView>,
    pub hooks: Vec<SkillHookView>,
    pub total_bytes: u64,
}

/// The inspection of a staged result (FR-MKT-4, AMS-D51).
#[derive(Clone, Debug)]
pub struct SkillPreviewView {
    pub id: SkillPreviewId,
    pub command: SafeText,
    pub telemetry: TelemetryStateView,
    pub skills: Vec<SkillPackageView>,
    pub findings: Vec<SkillFindingView>,
    /// The caps in words, for example `160 MiB, 8 MiB per file, 7,000 files, depth 12`.
    pub caps: SafeText,
    pub file_count: u64,
    pub total_bytes: u64,
    /// The package passes a review threshold (AMS-D58): confirm it in the apply review.
    pub needs_package_confirmation: bool,
    /// A manifest declares a hook: it needs its own confirmation (AMS-D59).
    pub needs_hook_confirmation: bool,
    /// A finding blocks the plan.
    pub blocked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkillChangeKind {
    Added,
    Changed,
    Removed,
}

#[derive(Clone, Debug)]
pub struct SkillChangeRow {
    pub kind: SkillChangeKind,
    pub path: SafeText,
    pub bytes: u64,
}

/// One reviewed folder plan for one skill and one target (AMS-D91).
#[derive(Clone, Debug)]
pub struct SkillPlanView {
    pub plan: PlanId,
    pub token: ConfirmToken,
    pub target: SkillTargetId,
    pub target_label: SafeText,
    pub folder_display: SafeText,
    pub skill: SafeText,
    pub changes: Vec<SkillChangeRow>,
    pub warnings: Vec<SafeText>,
    /// Warnings the user must acknowledge in `confirm_skill_plan`.
    pub required_acks: Vec<WarningKind>,
    pub needs_package_confirmation: bool,
    pub needs_hook_confirmation: bool,
    /// The installed folder was edited by the user since AMS installed it (update only).
    pub edited_locally: bool,
    pub rollback_note: SafeText,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkillOperationKind {
    Find,
    Preview,
    Update,
    Remove,
    Init,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkillStageView {
    CheckRunner,
    Stage,
    Fetch,
    Inspect,
    Plan,
    Done,
    Cancelled,
}

/// A progress event of a runner run: a stage, or one sanitized output line (no path, no credential).
#[derive(Clone, Debug)]
pub enum SkillProgressEvent {
    Stage(SkillStageView),
    Line(SafeText),
}

/// The result of an `init`: a new skill folder written to a plan the user reviews (never a real root).
#[derive(Clone, Debug)]
pub struct SkillInitView {
    pub preview: SkillPreviewView,
}

/// What a remove or update asks for.
#[derive(Clone, Debug)]
pub struct SkillRef {
    pub target: SkillTargetId,
    /// The skill folder name as listed in `InstalledSkillView::name`.
    pub name: String,
}

/// The outcome of applying a skill plan.
#[derive(Clone, Debug)]
pub struct SkillApplyView {
    pub files: u64,
    pub rescanned: bool,
    pub reload_note: Option<SafeText>,
    pub warnings: Vec<SafeText>,
}
