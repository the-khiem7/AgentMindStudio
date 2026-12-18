//! A fake `WriteService` for the headless tests. Its data has the shapes of the Phase 2 view models and
//! of `fixtures/clients/` (the primary-alias remote server with a bearer-token binding, the local-tool
//! command server, a comment above an entry). It keeps a planted secret in its own "file" text and
//! passes every line through the test redactor before a row becomes a `SafeText`, the way the real
//! service redacts before a diff exists. It also enforces the contract the real engine enforces: a wrong
//! token or a missing acknowledgement is refused, so a test of the UI proves what the UI sends.

use super::fake::{PLANTED, redact_line, t};
use ams_service_api::{CancelToken, ServiceError, WriteService};
use ams_view::*;
use std::sync::Mutex;

pub(crate) const PLAN: PlanId = PlanId(7);
pub(crate) const TOKEN: ConfirmToken = ConfirmToken(0xA11C_E000_0000_0001);

/// What `apply` and `restore` do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ApplyMode {
    Applied,
    NoChange,
    /// A file changed after the plan: AMS-ENG-005, nothing written.
    External,
    /// A write failed and the engine's own recovery is not part of the reply.
    Fails,
    Recovered,
    PartialRecovery,
}

#[derive(Clone, Debug)]
pub(crate) struct WBehavior {
    pub targets: usize,
    /// Extra context lines per target, around the real change (the 5,000-line diff).
    pub diff_lines: usize,
    pub warnings: Vec<(WarningKind, bool)>,
    /// The new snapshot would pass the total cap.
    pub cap: bool,
    pub plan_error: Option<&'static str>,
    pub apply: ApplyMode,
    pub long_names: bool,
    /// The restore preview carries a "file changed since" warning.
    pub restore_changed: bool,
    pub history_error: bool,
    /// The Phase 3 methods answer `AMS-SVC-010`, as a service that does not provide them does.
    pub no_p3: bool,
    /// The history has one more row, a skill folder operation (it restores through a skill plan).
    pub skill_history: bool,
}

impl Default for WBehavior {
    fn default() -> Self {
        WBehavior {
            targets: 2,
            diff_lines: 4,
            warnings: vec![
                (WarningKind::FieldsNotCarried, true),
                (WarningKind::CommentKept, false),
                (WarningKind::CredentialsNotCopied, false),
            ],
            cap: false,
            plan_error: None,
            apply: ApplyMode::Applied,
            long_names: false,
            restore_changed: false,
            history_error: false,
            no_p3: false,
            skill_history: false,
        }
    }
}

pub(crate) struct FakeWrite {
    pub behavior: Mutex<WBehavior>,
    /// Every call, by name, in order.
    pub calls: Mutex<Vec<String>>,
    /// The warnings the last `confirm` was given.
    pub acknowledged: Mutex<Vec<WarningKind>>,
    /// The request of the last `create_plan`.
    pub last_request: Mutex<Option<WritePlanRequest>>,
    /// Replaces the coverage actions the fake would answer (a service that mis-states a capability).
    pub actions_override: Mutex<Option<CoverageActionsView>>,
    recovered: Mutex<bool>,
    confirmed: Mutex<bool>,
}

fn err(code: &'static str, what: &str, protected: &str) -> ServiceError {
    UserFacingError {
        code,
        what_failed: t(what),
        what_was_protected: t(protected),
        cause: Some(t("The adapter reported a change it could not accept.")),
        next_action: t("Rescan the target, then review a new plan."),
    }
}

fn row(kind: DiffKind, old: Option<u32>, new: Option<u32>, raw: &str, kept: bool) -> DiffRow {
    DiffRow {
        kind,
        old_line: old,
        new_line: new,
        text: t(&redact_line(raw)),
        comment_kept: kept,
    }
}

/// The raw text of the file before the change. The planted secret is in it; no row below carries it.
fn old_file() -> Vec<String> {
    vec![
        "{".into(),
        "  // comment above the entry that is removed".into(),
        "  \"old-tool\": { \"command\": \"ams-old-tool\" },".into(),
        "  \"primary-alias\": {".into(),
        "    \"url\": \"https://shared.example.invalid/mcp\",".into(),
        format!("    \"bearer_token_env_var\": \"{PLANTED}\""),
        "  }".into(),
        "}".into(),
    ]
}

/// The service's own file text, before any redaction: it holds the planted value.
pub(crate) fn domain_text() -> String {
    old_file().join("\n")
}

impl FakeWrite {
    pub(crate) fn new() -> Self {
        Self::with(WBehavior::default())
    }

    pub(crate) fn with(b: WBehavior) -> Self {
        FakeWrite {
            behavior: Mutex::new(b),
            calls: Mutex::new(vec![]),
            acknowledged: Mutex::new(vec![]),
            last_request: Mutex::new(None),
            actions_override: Mutex::new(None),
            recovered: Mutex::new(false),
            confirmed: Mutex::new(false),
        }
    }

    fn b(&self) -> WBehavior {
        self.behavior
            .lock()
            .map(|b| b.clone())
            .unwrap_or_else(|p| p.into_inner().clone())
    }

    fn note(&self, what: &str) {
        if let Ok(mut c) = self.calls.lock() {
            c.push(what.to_owned());
        }
    }

    pub(crate) fn called(&self, what: &str) -> usize {
        self.calls
            .lock()
            .map(|c| c.iter().filter(|x| x.as_str() == what).count())
            .unwrap_or(0)
    }

    /// The diff of one target: the comment above a removed entry stays (AMS-D28), a value that differs
    /// only in a secret is one redacted row, and `extra` context lines surround the change.
    fn diff(&self, extra: usize) -> Vec<DiffRow> {
        let old = old_file();
        let mut rows = Vec::new();
        let mut n = 1u32;
        for i in 0..extra {
            // every 250th context line is a credential line, which the redactor turns into "Redacted value"
            let raw = if i % 250 == 0 {
                format!("  \"api_key_{i}\": \"{PLANTED}\",")
            } else {
                format!("  \"context-{i}\": \"value-{i}\",")
            };
            rows.push(row(DiffKind::Context, Some(n), Some(n), &raw, false));
            n += 1;
        }
        rows.push(row(DiffKind::Context, Some(n), Some(n), &old[0], false));
        n += 1;
        // the comment stays, its entry goes
        rows.push(row(DiffKind::Context, Some(n), Some(n), &old[1], true));
        n += 1;
        rows.push(row(DiffKind::Removed, Some(n), None, &old[2], false));
        rows.push(row(DiffKind::Context, Some(n + 1), Some(n), &old[3], false));
        rows.push(row(
            DiffKind::Context,
            Some(n + 2),
            Some(n + 1),
            &old[4],
            false,
        ));
        // a changed credential line: the difference is in redacted text
        let new_secret = format!("    \"bearer_token_env_var\": \"{PLANTED}-other\"");
        rows.push(DiffRow {
            kind: DiffKind::Redacted,
            old_line: Some(n + 3),
            new_line: Some(n + 2),
            text: t(&redact_line(&new_secret)),
            comment_kept: false,
        });
        rows.push(row(
            DiffKind::Added,
            None,
            Some(n + 3),
            "  \"local-tool\": { \"command\": \"ams-fake-tool\" }",
            false,
        ));
        rows.push(row(
            DiffKind::Context,
            Some(n + 4),
            Some(n + 4),
            &old[6],
            false,
        ));
        rows.push(row(
            DiffKind::Context,
            Some(n + 5),
            Some(n + 5),
            &old[7],
            false,
        ));
        rows
    }

    fn review(&self, kind: ReviewKind, operation: &str) -> PlanReview {
        let b = self.b();
        let names = ["Kiro", "Kilo", "Codex"];
        let targets: Vec<TargetReview> = (0..b.targets)
            .map(|i| TargetReview {
                surfaces: vec![t(names[i % 3])],
                layer: t("User layer"),
                display_path: t(&format!(
                    "$HOME/.{}/settings/mcp.json",
                    names[i % 3].to_lowercase()
                )),
                resolved_path: t(&format!(
                    "C:\\Users\\test\\.{}\\settings\\mcp.json",
                    names[i % 3].to_lowercase()
                )),
                digest_before: t("1f3c0a99e2b1"),
                digest_after: t("8be1c2d7f410"),
                diff: self.diff(b.diff_lines),
                diff_truncated: false,
                reload: t("Start a new session in the client."),
            })
            .collect();
        let long = if b.long_names {
            " with a long description that wraps over several lines to show that long names do not collide"
        } else {
            ""
        };
        let mut warnings: Vec<ReviewWarning> = b
            .warnings
            .iter()
            .map(|(k, ack)| ReviewWarning {
                kind: *k,
                text: t(&format!(
                    "{}{long}",
                    match k {
                        WarningKind::CommentKept =>
                            "A comment above the removed entry old-tool stays in the file.",
                        WarningKind::FieldsNotCarried =>
                            "The Copilot CLI tool policy has no Kilo equivalent and is not carried over.",
                        WarningKind::CredentialsNotCopied =>
                            "The new entry has no credential binding. Add one in the target client.",
                        WarningKind::SnapshotCap => "The new snapshot would pass the total size cap.",
                        WarningKind::UnverifiedVersion => "The client version is not verified for this source.",
                        WarningKind::RawEdit => "Raw Config bypasses the guided forms.",
                        WarningKind::MultiTarget => "The operation changes every listed file.",
                        WarningKind::ChangedSincePlan => "A file changed after the operation. Restoring overwrites that change.",
                        WarningKind::SharedSource => "Other surfaces of this client read this file too.",
                    }
                )),
                needs_ack: *ack,
            })
            .collect();
        if kind == ReviewKind::Restore && b.restore_changed {
            warnings.push(ReviewWarning {
                kind: WarningKind::ChangedSincePlan,
                text: t("A target changed after this operation. Restoring overwrites that change."),
                needs_ack: true,
            });
        }
        let prune = b.cap.then_some(PruneNote {
            snapshots: 3,
            freed_bytes: 3 * 1024 * 1024,
            still_over_cap: false,
        });
        PlanReview {
            plan: PLAN,
            kind,
            operation: t(operation),
            targets,
            changes: vec![
                ChangeRow {
                    entry: t("local-tool"),
                    field: t("command"),
                    before: t("(absent)"),
                    after: t("ams-fake-tool"),
                },
                ChangeRow {
                    entry: t("primary-alias"),
                    field: t("bearer_token_env_var"),
                    before: t(&redact_line("bearer_token_env_var = x")),
                    after: t("Redacted value"),
                },
            ],
            drift: vec![DriftKind::MissingBinding],
            preserved: vec![PreservedBinding {
                entry: t("primary-alias"),
                binding: CredentialBinding {
                    name: t("AMS_FAKE_TOKEN_ONE"),
                    client: None,
                    value: RedactedValue::hidden(),
                    differs: false,
                },
                form: t("environment variable name"),
            }],
            warnings,
            compat: CompatView::Partial,
            snapshot: SnapshotNote {
                location: t("$AMS_DATA/snapshots"),
                wording: t("A snapshot will be created immediately before the change."),
                bytes: 2048,
                cap_bytes: 5 * 1024 * 1024 * 1024,
                prune,
            },
            rollback: t(
                "If a write or the check after it fails, every written file is restored from the snapshot and verified.",
            ),
            reload: t("Start a new session in the client."),
            steps: [
                "Recheck that every file is unchanged since this plan was made.",
                "Create and verify the snapshot.",
                "Write each file through a temporary file and an atomic replace.",
                "Read each file back through the adapter and check the change.",
                "Record the operation in the audit history.",
            ]
            .into_iter()
            .map(t)
            .collect(),
            confirm_token: TOKEN,
        }
    }

    fn outcome(&self, result: ApplyResultView) -> ApplyOutcome {
        let b = self.b();
        let progress = match result {
            ApplyResultView::Applied | ApplyResultView::NoChange => PathProgressView::Verified,
            ApplyResultView::Recovered => PathProgressView::RolledBack,
            ApplyResultView::PartialRecovery => PathProgressView::RollbackFailed,
        };
        ApplyOutcome {
            operation: OpId(11),
            result,
            paths: (0..b.targets)
                .map(|i| PathOutcome {
                    path: t(&format!("$HOME/.target{i}/settings/mcp.json")),
                    progress,
                })
                .collect(),
            verification: t(match result {
                ApplyResultView::NoChange => "Nothing changed: the files already hold this result.",
                ApplyResultView::Applied => {
                    "Every file was read back through its adapter and holds the planned change."
                }
                ApplyResultView::Recovered => {
                    "Every written file was restored from the snapshot and verified."
                }
                ApplyResultView::PartialRecovery => {
                    "Some files could not be restored. They are listed with their state."
                }
            }),
            reload: t("Start a new session in the client."),
        }
    }

    fn run(
        &self,
        plan: PlanId,
        cancel: &CancelToken,
        progress: &mut dyn FnMut(ApplyEvent),
    ) -> Result<ApplyOutcome, ServiceError> {
        let b = self.b();
        if plan != PLAN
            || !*self
                .confirmed
                .lock()
                .map_err(|_| err("AMS-ENG-001", "x", "y"))?
        {
            return Err(err(
                "AMS-ENG-002",
                "The plan was not confirmed",
                "Nothing was written.",
            ));
        }
        if cancel.is_cancelled() {
            return Err(err(
                "AMS-ENG-013",
                "The change was cancelled",
                "Nothing was written.",
            ));
        }
        let stage = |s| ApplyEvent::Stage { plan, stage: s };
        progress(stage(StageView::Recheck));
        if b.apply == ApplyMode::External {
            return Err(err(
                "AMS-ENG-005",
                "A file changed after this plan was made",
                "Nothing was written.",
            ));
        }
        progress(stage(StageView::Snapshot));
        progress(stage(StageView::AtomicWrite));
        let total = u32::try_from(b.targets).unwrap_or(1);
        for i in 0..total {
            for p in [PathProgressView::Snapshotted, PathProgressView::Written] {
                progress(ApplyEvent::Path {
                    plan,
                    index: i,
                    total,
                    path: t(&format!("$HOME/.target{i}/settings/mcp.json")),
                    progress: p,
                });
            }
        }
        match b.apply {
            ApplyMode::Fails => {
                progress(stage(StageView::Recover));
                Err(err(
                    "AMS-ENG-011",
                    "A file could not be written",
                    "Every written file was restored from the snapshot.",
                ))
            }
            ApplyMode::Recovered => {
                progress(stage(StageView::Recover));
                Ok(self.outcome(ApplyResultView::Recovered))
            }
            ApplyMode::PartialRecovery => {
                progress(stage(StageView::Recover));
                Ok(self.outcome(ApplyResultView::PartialRecovery))
            }
            ApplyMode::NoChange => Ok(self.outcome(ApplyResultView::NoChange)),
            _ => {
                progress(stage(StageView::Reparse));
                progress(stage(StageView::Audit));
                Ok(self.outcome(ApplyResultView::Applied))
            }
        }
    }
}

impl WriteService for FakeWrite {
    fn create_plan(&self, request: WritePlanRequest) -> Result<PlanReview, ServiceError> {
        self.note("create_plan");
        let b = self.b();
        if let Some(code) = b.plan_error {
            return Err(err(
                code,
                if code == "AMS-ENG-005" {
                    "A file changed after you opened it"
                } else {
                    "The plan could not be built"
                },
                "Nothing was written.",
            ));
        }
        let (kind, op) = match &request {
            WritePlanRequest::RawEdit { .. } => (ReviewKind::RawEdit, "Raw Config edit"),
            WritePlanRequest::AddBinding { .. } => (ReviewKind::Operation, "Add binding"),
            WritePlanRequest::UpdateBinding { .. } => (ReviewKind::Operation, "Update binding"),
            WritePlanRequest::DisableBinding { .. } => (ReviewKind::Operation, "Disable binding"),
            WritePlanRequest::RemoveBinding { .. } => (ReviewKind::Operation, "Remove binding"),
            WritePlanRequest::RemoveEverywhere { .. } => {
                (ReviewKind::Operation, "Remove everywhere")
            }
            WritePlanRequest::UninstallContent { .. } => {
                (ReviewKind::Operation, "Uninstall content")
            }
            WritePlanRequest::AddFromSetup { .. } => (ReviewKind::Operation, "Add from setup file"),
        };
        if let Ok(mut r) = self.last_request.lock() {
            *r = Some(request);
        }
        if let Ok(mut c) = self.confirmed.lock() {
            *c = false;
        }
        Ok(self.review(kind, op))
    }

    fn confirm(
        &self,
        plan: PlanId,
        token: ConfirmToken,
        acknowledged: &[WarningKind],
    ) -> Result<(), ServiceError> {
        self.note("confirm");
        if let Ok(mut a) = self.acknowledged.lock() {
            *a = acknowledged.to_vec();
        }
        if plan != PLAN || token != TOKEN {
            return Err(err(
                "AMS-ENG-003",
                "The confirmation is wrong",
                "Nothing was written.",
            ));
        }
        for (k, ack) in self.b().warnings {
            if ack && !acknowledged.contains(&k) {
                return Err(err(
                    "AMS-ENG-004",
                    "A warning was not acknowledged",
                    "Nothing was written.",
                ));
            }
        }
        if let Ok(mut c) = self.confirmed.lock() {
            *c = true;
        }
        Ok(())
    }

    fn apply(
        &self,
        plan: PlanId,
        cancel: &CancelToken,
        progress: &mut dyn FnMut(ApplyEvent),
    ) -> Result<ApplyOutcome, ServiceError> {
        self.note("apply");
        self.run(plan, cancel, progress)
    }

    fn cancel_plan(&self, _plan: PlanId) -> Result<(), ServiceError> {
        self.note("cancel_plan");
        Ok(())
    }

    fn history(&self) -> Result<HistoryView, ServiceError> {
        self.note("history");
        if self.b().history_error {
            return Err(err(
                "AMS-ENG-015",
                "The operation history could not be read",
                "No file was changed.",
            ));
        }
        let recovered = self.recovered.lock().map(|r| *r).unwrap_or(false);
        let row = |id: u64, what: &str, state, code, restore, attempts| OperationRow {
            operation: OpId(id),
            when: t("2026-12-17 09:14"),
            what: t(what),
            state,
            targets: vec![t("Kiro"), t("Kilo")],
            code,
            can_restore: restore,
            recovery_attempts: attempts,
            skill: false,
        };
        let mut rows = vec![
            row(
                3,
                "Add primary-alias to Kiro and Kilo",
                OperationStateView::Succeeded,
                None,
                true,
                0,
            ),
            row(
                2,
                "Disable local-tool in Codex",
                if recovered {
                    OperationStateView::Recovered
                } else {
                    OperationStateView::RecoveryRequired
                },
                Some("AMS-ENG-016"),
                true,
                u32::from(!recovered),
            ),
            row(
                1,
                "Remove old-tool from Kiro",
                OperationStateView::Failed,
                Some("AMS-ENG-011"),
                false,
                0,
            ),
        ];
        if self.b().skill_history {
            rows.insert(
                0,
                OperationRow {
                    skill: true,
                    ..row(
                        4,
                        "Update skill",
                        OperationStateView::Succeeded,
                        None,
                        true,
                        0,
                    )
                },
            );
        }
        Ok(HistoryView {
            generation: 1,
            rows,
            recovery_required: u32::from(!recovered),
        })
    }

    fn restore_preview(&self, _operation: OpId) -> Result<PlanReview, ServiceError> {
        self.note("restore_preview");
        if let Some(code) = self.b().plan_error {
            return Err(err(
                code,
                "The restore could not be prepared",
                "Nothing was changed.",
            ));
        }
        if let Ok(mut c) = self.confirmed.lock() {
            *c = false;
        }
        Ok(self.review(ReviewKind::Restore, "Restore snapshot"))
    }

    fn restore(
        &self,
        plan: PlanId,
        cancel: &CancelToken,
        progress: &mut dyn FnMut(ApplyEvent),
    ) -> Result<ApplyOutcome, ServiceError> {
        self.note("restore");
        self.run(plan, cancel, progress)
    }

    fn recover(&self, _operation: OpId) -> Result<ApplyOutcome, ServiceError> {
        self.note("recover");
        if let Ok(mut r) = self.recovered.lock() {
            *r = true;
        }
        Ok(self.outcome(ApplyResultView::Recovered))
    }

    fn coverage_actions(&self, kind: ArtifactKind) -> Result<CoverageActionsView, ServiceError> {
        self.note("coverage_actions");
        if self.b().no_p3 {
            return Err(ams_service_api::not_available());
        }
        if let Some(v) = self.actions_override.lock().ok().and_then(|o| o.clone()) {
            return Ok(v);
        }
        Ok(sample_actions(kind))
    }

    fn compare_view(&self, item: ItemKey) -> Result<CompareView, ServiceError> {
        self.note("compare_view");
        if self.b().no_p3 {
            return Err(ams_service_api::not_available());
        }
        Ok(sample_compare(item))
    }

    fn reload_guidance(&self, operation: OpId) -> Result<ReloadGuidanceView, ServiceError> {
        self.note("reload_guidance");
        if self.b().no_p3 {
            return Err(ams_service_api::not_available());
        }
        let c = |client, action: ReloadAction, text: &str| ClientReloadView {
            client,
            action,
            text: t(text),
        };
        Ok(ReloadGuidanceView {
            operation,
            clients: vec![
                c(
                    ClientId::Codex,
                    ReloadAction::NewSession,
                    "Codex reads its config when a session starts. Start a new session to use the change.",
                ),
                c(
                    ClientId::Kiro,
                    ReloadAction::RestartClient,
                    "Kiro reads its MCP file at start. Quit Kiro and start it again.",
                ),
                c(
                    ClientId::Kilo,
                    ReloadAction::ReloadWindow,
                    "Kilo runs in VS Code. Run Developer: Reload Window to use the change.",
                ),
            ],
        })
    }
}

fn act_cell(state: CoverageState, binding: Option<u64>, enabled: Option<bool>) -> CellActionView {
    CellActionView {
        state,
        binding: binding.map(ItemKey),
        enabled,
        read_only: None,
    }
}

/// The matrix of the fake: Copilot CLI and Copilot in VS Code are unverified, Codex and Kiro are
/// writable, Kilo is read only. `primary-alias` is missing in three clients, `local-tool` is present
/// in four with each enabled state.
pub(crate) fn sample_actions(kind: ArtifactKind) -> CoverageActionsView {
    use CoverageState::{Missing, Present};
    let all = vec![RowOp::Add, RowOp::Enable, RowOp::Disable, RowOp::Remove];
    CoverageActionsView {
        generation: 1,
        kind,
        capabilities: [
            ClientCapabilityView::closed(ClientId::CopilotCli, RowWrite::Unverified),
            ClientCapabilityView::closed(ClientId::CopilotVsCode, RowWrite::Unverified),
            ClientCapabilityView::writable(ClientId::Codex, all.clone()),
            ClientCapabilityView::writable(ClientId::Kiro, all),
            ClientCapabilityView::closed(ClientId::Kilo, RowWrite::ReadOnly),
            ClientCapabilityView::closed(ClientId::ClaudeCode, RowWrite::ReadOnly),
            ClientCapabilityView::closed(ClientId::Cursor, RowWrite::ReadOnly),
            ClientCapabilityView::closed(ClientId::Cline, RowWrite::ReadOnly),
        ],
        rows: vec![
            CoverageActionRow {
                key: ItemKey(1),
                label: t("primary-alias"),
                cells: [
                    act_cell(Present, Some(11), Some(true)),
                    act_cell(Missing, None, None),
                    act_cell(Present, Some(13), Some(true)),
                    act_cell(Missing, None, None),
                    act_cell(Missing, None, None),
                    act_cell(Present, None, None),
                    act_cell(Present, None, None),
                    act_cell(Present, None, None),
                ],
            },
            CoverageActionRow {
                key: ItemKey(2),
                label: t("local-tool"),
                cells: [
                    act_cell(Missing, None, None),
                    act_cell(Present, Some(22), Some(true)),
                    act_cell(Present, Some(23), Some(false)),
                    act_cell(Present, Some(24), Some(true)),
                    act_cell(Present, Some(25), Some(true)),
                    CellActionView {
                        read_only: Some(t(
                            "Claude Code, local layer: this binding is read-only and is never written",
                        )),
                        ..act_cell(Present, None, None)
                    },
                    act_cell(Present, None, None),
                    act_cell(Present, None, None),
                ],
            },
        ],
    }
}

/// Compare of the fake: the portable structure, the overrides of two clients and one compatibility
/// class of each kind. The planted secret is in the service's own text and goes through the redactor.
pub(crate) fn sample_compare(_item: ItemKey) -> CompareView {
    let field = |name: &str, value: &str, mono: bool| DetailField {
        name: t(name),
        value: t(&redact_line(value)),
        mono,
    };
    let binding = |name: &str, client| CredentialBinding {
        name: t(name),
        client: Some(client),
        value: RedactedValue::hidden(),
        differs: false,
    };
    let compat = |client, class: CompatView, lossy: &[&str]| ClientCompatView {
        client,
        class,
        text: t(class.plain_text()),
        lossy: lossy.iter().map(|l| t(l)).collect(),
    };
    CompareView {
        item: ItemKey(1),
        title: t("primary-alias"),
        portable: vec![
            field("Transport", "Remote, streamable HTTP", false),
            field("Endpoint", "https://shared.example.invalid/mcp", true),
            field("Enabled", "Yes", false),
            field(
                "Authorization header",
                &format!("Authorization: Bearer {PLANTED}"),
                true,
            ),
        ],
        overrides: vec![
            ClientOverrideView {
                client: ClientId::Codex,
                bindings: vec![binding("bearer_token_env_var", ClientId::Codex)],
            },
            ClientOverrideView {
                client: ClientId::Kiro,
                bindings: vec![binding("AMS_FAKE_TOKEN_ONE", ClientId::Kiro)],
            },
        ],
        compat: vec![
            compat(ClientId::Codex, CompatView::Exact, &[]),
            compat(ClientId::Kiro, CompatView::Convertible, &[]),
            compat(
                ClientId::Kilo,
                CompatView::Partial,
                &["The tool policy has no Kilo equivalent and is not carried over."],
            ),
            compat(ClientId::CopilotVsCode, CompatView::Unsupported, &[]),
            compat(ClientId::CopilotCli, CompatView::Blocked, &[]),
        ],
    }
}
