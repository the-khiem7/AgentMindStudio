//! A fake skills service for the headless tests. It keeps a planted secret, a planted user path and a
//! script hook in its own domain data and redacts them before anything becomes a `SafeText`, the way the
//! real skills gateway does. It records every call and holds the telemetry choice, the runner state and the
//! installed list, so a test can look at what the page asked for and in which order.

use super::fake::{PLANTED, redact_line, t};
use ams_service_api::{CancelToken, ServiceError, SkillsService};
use ams_view::*;
use std::sync::Mutex;

/// A user path the fake plants in its raw data. It must never reach a rendered string.
pub(crate) const PLANTED_PATH: &str = r"C:\Users\planted-user\AppData\Local\skills";

pub(crate) const PREVIEW: SkillPreviewId = SkillPreviewId(41);

#[derive(Clone, Debug)]
pub(crate) struct SkBehavior {
    pub runner: RunnerStateView,
    pub hook: bool,
    pub large: bool,
    pub blocked: bool,
    pub long_names: bool,
    pub fail_find: bool,
    pub many_hits: usize,
    pub none_installed: bool,
}

impl Default for SkBehavior {
    fn default() -> Self {
        SkBehavior {
            runner: RunnerStateView::Ready,
            hook: false,
            large: false,
            blocked: false,
            long_names: false,
            fail_find: false,
            many_hits: 3,
            none_installed: false,
        }
    }
}

#[derive(Debug)]
pub(crate) struct FakeSkills {
    pub b: Mutex<SkBehavior>,
    pub calls: Mutex<Vec<String>>,
    pub telemetry: Mutex<Option<TelemetryStateView>>,
    pub installed: Mutex<Vec<(u32, String)>>,
    pub confirmed: Mutex<Vec<(PlanId, bool, bool)>>,
    pub cancelled_plans: Mutex<Vec<PlanId>>,
    pub last_targets: Mutex<Vec<SkillTargetId>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn err(code: &'static str, what: &str) -> ServiceError {
    UserFacingError {
        code,
        what_failed: t(what),
        what_was_protected: t("Nothing was written to a client folder."),
        cause: Some(t("The runner reported SKILL_FAILED.")),
        next_action: t("Try again, or choose another source."),
    }
}

impl FakeSkills {
    pub(crate) fn with(b: SkBehavior) -> Self {
        FakeSkills {
            b: Mutex::new(b),
            calls: Mutex::new(Vec::new()),
            telemetry: Mutex::new(None),
            installed: Mutex::new(vec![
                (1, "meeting-notes".into()),
                (3, "read-only-skill".into()),
            ]),
            confirmed: Mutex::new(Vec::new()),
            cancelled_plans: Mutex::new(Vec::new()),
            last_targets: Mutex::new(vec![SkillTargetId(1)]),
        }
    }

    pub(crate) fn called(&self, what: &str) -> usize {
        lock(&self.calls)
            .iter()
            .filter(|c| c.starts_with(what))
            .count()
    }

    fn note(&self, what: &str) {
        lock(&self.calls).push(what.to_owned());
    }

    fn plan(&self, target: u32, name: &str, update: bool) -> SkillPlanView {
        let b = lock(&self.b).clone();
        SkillPlanView {
            plan: PlanId(100 + u64::from(target)),
            token: ConfirmToken(0xB0B0_0000 + u128::from(target)),
            target: SkillTargetId(target),
            target_label: t(if target == 1 { "Codex CLI" } else { "Kiro CLI" }),
            folder_display: t(&format!(
                "{}/{name}",
                if target == 1 {
                    "$HOME/.agents/skills"
                } else {
                    "$KIRO_HOME/skills"
                }
            )),
            skill: t(name),
            changes: vec![
                SkillChangeRow {
                    kind: if update {
                        SkillChangeKind::Changed
                    } else {
                        SkillChangeKind::Added
                    },
                    path: t(&format!("{name}/SKILL.md")),
                    bytes: 210,
                },
                SkillChangeRow {
                    kind: SkillChangeKind::Added,
                    path: t(&format!("{name}/references/style.md")),
                    bytes: 24,
                },
            ],
            warnings: if target == 1 {
                vec![t("Other clients read this skill folder too.")]
            } else {
                Vec::new()
            },
            required_acks: if target == 1 {
                vec![WarningKind::SharedSource]
            } else {
                Vec::new()
            },
            needs_package_confirmation: b.large,
            needs_hook_confirmation: b.hook,
            edited_locally: update,
            rollback_note: t(
                "A snapshot of the folder is taken first. If the write or the check after it fails, the old folder is put back exactly.",
            ),
        }
    }

    fn preview_view(&self, name: &str) -> SkillPreviewView {
        let b = lock(&self.b).clone();
        let desc = if b.long_names {
            "A skill whose description is long enough to wrap over several lines at the largest text size and the spacing of WCAG 1.4.12, so the card has to grow with it."
        } else {
            "Summarize meeting notes."
        };
        let mut files = vec![
            SkillFileView {
                path: t("SKILL.md"),
                bytes: 210,
                executable: false,
            },
            SkillFileView {
                path: t("references/style.md"),
                bytes: 24,
                executable: false,
            },
        ];
        if b.hook {
            files.push(SkillFileView {
                path: t("scripts/run.ps1"),
                bytes: 33,
                executable: true,
            });
        }
        if b.large {
            for i in 0..70 {
                files.push(SkillFileView {
                    path: t(&format!("data/part-{i}.txt")),
                    bytes: 4096,
                    executable: false,
                });
            }
        }
        let hook_raw = format!("hooks: PreToolUse: run (token = {PLANTED}) from {PLANTED_PATH}");
        SkillPreviewView {
            id: PREVIEW,
            command: t("skills add <source> -g -y --copy --agent codex"),
            telemetry: TelemetryStateView::Off,
            skills: vec![SkillPackageView {
                index: 1,
                name: t(name),
                description: t(&redact_line(desc)),
                total_bytes: files.iter().map(|f| f.bytes).sum(),
                hooks: if b.hook {
                    vec![SkillHookView {
                        file: t("SKILL.md"),
                        content: t(&redact_line(&hook_raw.replace(PLANTED_PATH, "<path>"))),
                    }]
                } else {
                    Vec::new()
                },
                files,
            }],
            findings: if b.blocked {
                vec![SkillFindingView {
                    text: t("The package contains a link, which AgentMindStudio never installs."),
                    blocking: true,
                }]
            } else if b.hook {
                vec![SkillFindingView {
                    text: t("A script file is part of the package and is shown, never run."),
                    blocking: false,
                }]
            } else {
                Vec::new()
            },
            caps: t(
                "160 MiB total, 8 MiB per file, 7000 files, depth 12; a package above 32 MiB or 1000 files needs a confirmation",
            ),
            file_count: if b.large { 72 } else { 2 },
            total_bytes: 234,
            needs_package_confirmation: b.large,
            needs_hook_confirmation: b.hook,
            blocked: b.blocked,
        }
    }
}

impl SkillsService for FakeSkills {
    fn runner_status(&self) -> Result<RunnerStatusView, ServiceError> {
        self.note("runner_status");
        let b = lock(&self.b).clone();
        let tel = *lock(&self.telemetry);
        Ok(RunnerStatusView {
            state: b.runner,
            node: Some(t("v22.20.0")),
            runner: (b.runner == RunnerStateView::Ready).then(|| t("skills 1.11.0")),
            telemetry: tel.unwrap_or(TelemetryStateView::Off),
            telemetry_confirmed: tel.is_some(),
            summary: t(if b.runner == RunnerStateView::Ready {
                "Node and the pinned runner are ready."
            } else {
                "The pinned runner is not installed. Install it from this page."
            }),
        })
    }

    fn runner_install_preview(&self) -> Result<RunPreviewView, ServiceError> {
        self.note("runner_install_preview");
        let tel = *lock(&self.telemetry);
        Ok(RunPreviewView {
            command: t(
                "npm install --prefix $AMS_DATA/skills/runner skills@1.11.0 --ignore-scripts --no-audit --no-fund",
            ),
            telemetry: tel.unwrap_or(TelemetryStateView::Off),
            needs_telemetry_choice: tel.is_none(),
            mutates_staging: false,
        })
    }

    fn install_runner(
        &self,
        progress: &mut dyn FnMut(SkillProgressEvent),
    ) -> Result<RunnerStatusView, ServiceError> {
        self.note("install_runner");
        progress(SkillProgressEvent::Stage(SkillStageView::Fetch));
        progress(SkillProgressEvent::Line(t("added 1 package")));
        lock(&self.b).runner = RunnerStateView::Ready;
        self.runner_status()
    }

    fn confirm_telemetry(
        &self,
        state: TelemetryStateView,
    ) -> Result<RunnerStatusView, ServiceError> {
        self.note(&format!("confirm_telemetry {state:?}"));
        *lock(&self.telemetry) = Some(state);
        self.runner_status()
    }

    fn skill_targets(&self) -> Result<Vec<SkillTargetView>, ServiceError> {
        self.note("skill_targets");
        let row = |id: u32, label: &str, root: &str, writable: bool, note: Option<&str>| {
            SkillTargetView {
                id: SkillTargetId(id),
                label: t(label),
                root_display: t(root),
                writable,
                shared_root: false,
                note: note.map(t),
            }
        };
        Ok(vec![
            row(
                1,
                "Codex CLI",
                "$HOME/.agents/skills",
                true,
                Some("Other surfaces of this client read the same folder."),
            ),
            row(2, "Kiro CLI", "$KIRO_HOME/skills", true, None),
            row(
                3,
                "Copilot CLI",
                "$COPILOT_HOME/skills",
                false,
                Some(
                    "No Copilot client is installed on the reference host, so no skill write is proven for this surface.",
                ),
            ),
            row(
                4,
                "Kilo CLI",
                "$HOME/.config/kilo/skills",
                false,
                Some(
                    "The layout is the same as the verified surface of this client, but no version of this surface was read on the reference host.",
                ),
            ),
        ])
    }

    fn run_preview(
        &self,
        kind: SkillOperationKind,
        request: &SkillSourceRequest,
    ) -> Result<RunPreviewView, ServiceError> {
        self.note(&format!("run_preview {kind:?} {}", request.source));
        let tel = *lock(&self.telemetry);
        let command = match kind {
            SkillOperationKind::Find => format!("skills find {}", request.source),
            SkillOperationKind::Init => format!("skills init {}", request.source),
            _ => format!("skills add {} -g -y --copy --agent codex", request.source),
        };
        Ok(RunPreviewView {
            command: t(&command),
            telemetry: tel.unwrap_or(TelemetryStateView::Off),
            needs_telemetry_choice: tel.is_none(),
            mutates_staging: kind != SkillOperationKind::Find,
        })
    }

    fn find(
        &self,
        query: &str,
        cancel: &CancelToken,
        progress: &mut dyn FnMut(SkillProgressEvent),
    ) -> Result<SkillFindView, ServiceError> {
        self.note(&format!("find {query}"));
        if lock(&self.telemetry).is_none() {
            return Err(err(
                "AMS-SKL-018",
                "The telemetry choice has not been confirmed yet.",
            ));
        }
        progress(SkillProgressEvent::Stage(SkillStageView::Fetch));
        let b = lock(&self.b).clone();
        if b.fail_find || cancel.is_cancelled() {
            return Err(err(
                "AMS-SKL-014",
                "The skills directory could not be reached.",
            ));
        }
        Ok(SkillFindView {
            query: t(query),
            hits: (0..b.many_hits)
                .map(|i| SkillHitView {
                    source: t(&format!("owner{i}/skills")),
                    skill: t(&format!("note-skill-{i}")),
                    installs_text: t("218.1K"),
                    installs: 218_100,
                    url: Some(t("https://skills.sh/owner/skills")),
                })
                .collect(),
            command: t("skills find x"),
        })
    }

    fn installed(&self) -> Result<InstalledSkillsView, ServiceError> {
        self.note("installed");
        let b = lock(&self.b).clone();
        if b.none_installed {
            return Ok(InstalledSkillsView { rows: Vec::new() });
        }
        let rows = lock(&self.installed)
            .iter()
            .map(|(target, name)| InstalledSkillView {
                target: SkillTargetId(*target),
                target_label: t(match target {
                    1 => "Codex CLI",
                    2 => "Kiro CLI",
                    _ => "Copilot CLI",
                }),
                name: t(name),
                folder_display: t(&format!("$HOME/.agents/skills/{name}")),
                source: (*target != 3).then(|| t("git http://127.0.0.1:9/repo.git")),
                version: Some(t("a1b2c3d4e5f6")),
                edited_locally: *target == 1,
                linked: false,
            })
            .collect();
        Ok(InstalledSkillsView { rows })
    }

    fn preview(
        &self,
        request: &SkillSourceRequest,
        cancel: &CancelToken,
        progress: &mut dyn FnMut(SkillProgressEvent),
    ) -> Result<SkillPreviewView, ServiceError> {
        self.note(&format!("preview {}", request.source));
        progress(SkillProgressEvent::Stage(SkillStageView::Fetch));
        progress(SkillProgressEvent::Line(t(
            "cloning into the staging folder",
        )));
        if cancel.is_cancelled() {
            return Err(err("AMS-SKL-009", "The run was cancelled."));
        }
        *lock(&self.last_targets) = request.targets.clone();
        Ok(self.preview_view("meeting-notes"))
    }

    fn plan_install(&self, preview: SkillPreviewId) -> Result<Vec<SkillPlanView>, ServiceError> {
        self.note(&format!("plan_install {}", preview.0));
        let targets = lock(&self.last_targets).clone();
        Ok(targets
            .iter()
            .map(|t| self.plan(t.0, "meeting-notes", false))
            .collect())
    }

    fn plan_update(
        &self,
        skill: &SkillRef,
        _cancel: &CancelToken,
        _progress: &mut dyn FnMut(SkillProgressEvent),
    ) -> Result<(SkillPreviewView, SkillPlanView), ServiceError> {
        self.note(&format!("plan_update {}", skill.name));
        Ok((
            self.preview_view(&skill.name),
            self.plan(skill.target.0, &skill.name, true),
        ))
    }

    fn plan_remove(&self, skill: &SkillRef) -> Result<SkillPlanView, ServiceError> {
        self.note(&format!("plan_remove {}", skill.name));
        let mut p = self.plan(skill.target.0, &skill.name, false);
        for c in &mut p.changes {
            c.kind = SkillChangeKind::Removed;
        }
        p.required_acks.clear();
        p.warnings.clear();
        p.needs_hook_confirmation = false;
        p.needs_package_confirmation = false;
        Ok(p)
    }

    fn plan_restore(&self, operation: OpId) -> Result<SkillPlanView, ServiceError> {
        self.note(&format!("plan_restore {}", operation.0));
        let mut p = self.plan(1, "meeting-notes", true);
        p.required_acks.clear();
        p.warnings.clear();
        p.needs_hook_confirmation = false;
        p.needs_package_confirmation = false;
        Ok(p)
    }

    fn init(
        &self,
        name: &str,
        targets: &[SkillTargetId],
        _cancel: &CancelToken,
        progress: &mut dyn FnMut(SkillProgressEvent),
    ) -> Result<SkillInitView, ServiceError> {
        self.note(&format!("init {name}"));
        progress(SkillProgressEvent::Stage(SkillStageView::Stage));
        *lock(&self.last_targets) = targets.to_vec();
        Ok(SkillInitView {
            preview: self.preview_view(name),
        })
    }

    fn confirm_skill_plan(
        &self,
        plan: PlanId,
        _token: ConfirmToken,
        _acknowledged: &[WarningKind],
        package_confirmed: bool,
        hook_confirmed: bool,
    ) -> Result<(), ServiceError> {
        self.note(&format!("confirm_skill_plan {}", plan.0));
        lock(&self.confirmed).push((plan, package_confirmed, hook_confirmed));
        let b = lock(&self.b).clone();
        if b.hook && !hook_confirmed {
            return Err(err(
                "AMS-SKL-016",
                "A script hook needs its own confirmation.",
            ));
        }
        Ok(())
    }

    fn apply_skill_plan(
        &self,
        plan: PlanId,
        _cancel: &CancelToken,
    ) -> Result<SkillApplyView, ServiceError> {
        self.note(&format!("apply_skill_plan {}", plan.0));
        Ok(SkillApplyView {
            files: 2,
            rescanned: true,
            reload_note: Some(t("Restart the client so it sees the change.")),
            warnings: Vec::new(),
        })
    }

    fn cancel_skill_plan(&self, plan: PlanId) -> Result<(), ServiceError> {
        self.note(&format!("cancel_skill_plan {}", plan.0));
        lock(&self.cancelled_plans).push(plan);
        Ok(())
    }

    fn discard_preview(&self, preview: SkillPreviewId) -> Result<(), ServiceError> {
        self.note(&format!("discard_preview {}", preview.0));
        Ok(())
    }
}
