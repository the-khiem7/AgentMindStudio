//! The skills command center of Phase 4 (FR-MKT-1 to FR-MKT-13). A separate trait from [`crate::Service`]
//! and [`crate::WriteService`], so a screen that does not use skills cannot call it and the earlier
//! implementors stay as they are. Every method is blocking and returns redacted view data only; the UI calls
//! them off the UI thread. Every method has a default body that answers `AMS-SVC-010`.
//!
//! Order of an install: `run_preview` shows the exact command and the telemetry state, `confirm_telemetry`
//! records the user's choice before the first runner run, `preview` fetches the package into a staged
//! profile and inspects it (nothing is written to a real root), `plan_install` converts the staged result
//! into one reviewed folder plan per target, and `confirm_skill_plan` and `apply_skill_plan` run the
//! write pipeline of the folder engine. `update`, `remove` and `init` follow the same two steps.

use crate::{CancelToken, ServiceError, not_available};
use ams_view::{
    ConfirmToken, InstalledSkillsView, OpId, PlanId, RunPreviewView, RunnerStatusView,
    SkillApplyView, SkillFindView, SkillInitView, SkillOperationKind, SkillPlanView,
    SkillPreviewId, SkillPreviewView, SkillProgressEvent, SkillRef, SkillSourceRequest,
    SkillTargetId, SkillTargetView, TelemetryStateView, WarningKind,
};
use std::sync::Arc;

pub trait SkillsService: Send + Sync + 'static {
    /// Node and runner identity (FR-MKT-1) and the telemetry state. Runs `node --version` and
    /// `--version` of the pinned runner only; no skill command.
    fn runner_status(&self) -> Result<RunnerStatusView, ServiceError> {
        Err(not_available())
    }

    /// The exact command that installs the pinned runner into the AMS runner folder, and the telemetry
    /// state. The runner is installed only when the user asks for it (AMS-D100); nothing runs here.
    fn runner_install_preview(&self) -> Result<RunPreviewView, ServiceError> {
        Err(not_available())
    }

    /// Installs the pinned runner after the user confirmed `runner_install_preview`, and returns the
    /// status that follows. The events are the steps of the install; there is no cancel once the
    /// package manager runs.
    fn install_runner(
        &self,
        progress: &mut dyn FnMut(SkillProgressEvent),
    ) -> Result<RunnerStatusView, ServiceError> {
        let _ = progress;
        Err(not_available())
    }

    /// The user's telemetry choice, recorded before the first runner run (INV-16, AMS-D100). The
    /// default is off; `On` is a setting the user sets.
    fn confirm_telemetry(
        &self,
        state: TelemetryStateView,
    ) -> Result<RunnerStatusView, ServiceError> {
        let _ = state;
        Err(not_available())
    }

    /// The skill targets the user may pick, each with its verified-row state.
    fn skill_targets(&self) -> Result<Vec<SkillTargetView>, ServiceError> {
        Err(not_available())
    }

    /// The exact command a skills operation will run and the telemetry state, before it runs.
    fn run_preview(
        &self,
        kind: SkillOperationKind,
        request: &SkillSourceRequest,
    ) -> Result<RunPreviewView, ServiceError> {
        let _ = (kind, request);
        Err(not_available())
    }

    /// `skills find`: search results. Needs the telemetry choice to be confirmed first.
    fn find(
        &self,
        query: &str,
        cancel: &CancelToken,
        progress: &mut dyn FnMut(SkillProgressEvent),
    ) -> Result<SkillFindView, ServiceError> {
        let _ = (query, cancel, progress);
        Err(not_available())
    }

    /// The installed skills per surface with their source and version.
    fn installed(&self) -> Result<InstalledSkillsView, ServiceError> {
        Err(not_available())
    }

    /// Fetches the package into a staged profile and inspects it: files, manifest, flags, hooks and
    /// caps. Nothing is written to a real root. A cancel in the middle of the fetch leaves no folder.
    fn preview(
        &self,
        request: &SkillSourceRequest,
        cancel: &CancelToken,
        progress: &mut dyn FnMut(SkillProgressEvent),
    ) -> Result<SkillPreviewView, ServiceError> {
        let _ = (request, cancel, progress);
        Err(not_available())
    }

    /// Converts the staged result of `preview` into one reviewed folder plan per target.
    fn plan_install(&self, preview: SkillPreviewId) -> Result<Vec<SkillPlanView>, ServiceError> {
        let _ = preview;
        Err(not_available())
    }

    /// `update` of an installed skill: for local and git sources an add of the stored source again
    /// with a diff preview of the staged result against the installed folder (AMS-D68).
    fn plan_update(
        &self,
        skill: &SkillRef,
        cancel: &CancelToken,
        progress: &mut dyn FnMut(SkillProgressEvent),
    ) -> Result<(SkillPreviewView, SkillPlanView), ServiceError> {
        let _ = (skill, cancel, progress);
        Err(not_available())
    }

    /// The plan that removes an installed skill folder.
    fn plan_remove(&self, skill: &SkillRef) -> Result<SkillPlanView, ServiceError> {
        let _ = skill;
        Err(not_available())
    }

    /// `init`: stages a new skill folder with the runner and returns its preview; `plan_install`
    /// then converts it like any other staged result.
    fn init(
        &self,
        name: &str,
        targets: &[SkillTargetId],
        cancel: &CancelToken,
        progress: &mut dyn FnMut(SkillProgressEvent),
    ) -> Result<SkillInitView, ServiceError> {
        let _ = (name, targets, cancel, progress);
        Err(not_available())
    }

    /// Consumes the token of the plan the user saw. `hook_confirmed` is the separate confirmation of a
    /// script hook (AMS-D59); `package_confirmed` is the confirmation of a large package (AMS-D58).
    fn confirm_skill_plan(
        &self,
        plan: PlanId,
        token: ConfirmToken,
        acknowledged: &[WarningKind],
        package_confirmed: bool,
        hook_confirmed: bool,
    ) -> Result<(), ServiceError> {
        let _ = (plan, token, acknowledged, package_confirmed, hook_confirmed);
        Err(not_available())
    }

    /// Runs a confirmed plan: snapshot, staged write, re-scan and validation, rollback on failure.
    fn apply_skill_plan(
        &self,
        plan: PlanId,
        cancel: &CancelToken,
    ) -> Result<SkillApplyView, ServiceError> {
        let _ = (plan, cancel);
        Err(not_available())
    }

    /// Drops a plan that was not applied and removes its staged folder.
    fn cancel_skill_plan(&self, plan: PlanId) -> Result<(), ServiceError> {
        let _ = plan;
        Err(not_available())
    }

    /// Drops a previewed package and removes its staged folder.
    fn discard_preview(&self, preview: SkillPreviewId) -> Result<(), ServiceError> {
        let _ = preview;
        Err(not_available())
    }

    /// The reviewed plan that puts back the skill folder an earlier operation of the Activity list
    /// replaced or removed. It is confirmed and applied like any skill plan.
    fn plan_restore(&self, operation: OpId) -> Result<SkillPlanView, ServiceError> {
        let _ = operation;
        Err(not_available())
    }
}

impl<S: SkillsService + ?Sized> SkillsService for Arc<S> {
    fn runner_status(&self) -> Result<RunnerStatusView, ServiceError> {
        (**self).runner_status()
    }
    fn runner_install_preview(&self) -> Result<RunPreviewView, ServiceError> {
        (**self).runner_install_preview()
    }
    fn install_runner(
        &self,
        progress: &mut dyn FnMut(SkillProgressEvent),
    ) -> Result<RunnerStatusView, ServiceError> {
        (**self).install_runner(progress)
    }
    fn confirm_telemetry(
        &self,
        state: TelemetryStateView,
    ) -> Result<RunnerStatusView, ServiceError> {
        (**self).confirm_telemetry(state)
    }
    fn skill_targets(&self) -> Result<Vec<SkillTargetView>, ServiceError> {
        (**self).skill_targets()
    }
    fn run_preview(
        &self,
        kind: SkillOperationKind,
        request: &SkillSourceRequest,
    ) -> Result<RunPreviewView, ServiceError> {
        (**self).run_preview(kind, request)
    }
    fn find(
        &self,
        query: &str,
        cancel: &CancelToken,
        progress: &mut dyn FnMut(SkillProgressEvent),
    ) -> Result<SkillFindView, ServiceError> {
        (**self).find(query, cancel, progress)
    }
    fn installed(&self) -> Result<InstalledSkillsView, ServiceError> {
        (**self).installed()
    }
    fn preview(
        &self,
        request: &SkillSourceRequest,
        cancel: &CancelToken,
        progress: &mut dyn FnMut(SkillProgressEvent),
    ) -> Result<SkillPreviewView, ServiceError> {
        (**self).preview(request, cancel, progress)
    }
    fn plan_install(&self, preview: SkillPreviewId) -> Result<Vec<SkillPlanView>, ServiceError> {
        (**self).plan_install(preview)
    }
    fn plan_update(
        &self,
        skill: &SkillRef,
        cancel: &CancelToken,
        progress: &mut dyn FnMut(SkillProgressEvent),
    ) -> Result<(SkillPreviewView, SkillPlanView), ServiceError> {
        (**self).plan_update(skill, cancel, progress)
    }
    fn plan_remove(&self, skill: &SkillRef) -> Result<SkillPlanView, ServiceError> {
        (**self).plan_remove(skill)
    }
    fn init(
        &self,
        name: &str,
        targets: &[SkillTargetId],
        cancel: &CancelToken,
        progress: &mut dyn FnMut(SkillProgressEvent),
    ) -> Result<SkillInitView, ServiceError> {
        (**self).init(name, targets, cancel, progress)
    }
    fn confirm_skill_plan(
        &self,
        plan: PlanId,
        token: ConfirmToken,
        acknowledged: &[WarningKind],
        package_confirmed: bool,
        hook_confirmed: bool,
    ) -> Result<(), ServiceError> {
        (**self).confirm_skill_plan(plan, token, acknowledged, package_confirmed, hook_confirmed)
    }
    fn apply_skill_plan(
        &self,
        plan: PlanId,
        cancel: &CancelToken,
    ) -> Result<SkillApplyView, ServiceError> {
        (**self).apply_skill_plan(plan, cancel)
    }
    fn cancel_skill_plan(&self, plan: PlanId) -> Result<(), ServiceError> {
        (**self).cancel_skill_plan(plan)
    }
    fn discard_preview(&self, preview: SkillPreviewId) -> Result<(), ServiceError> {
        (**self).discard_preview(preview)
    }
    fn plan_restore(&self, operation: OpId) -> Result<SkillPlanView, ServiceError> {
        (**self).plan_restore(operation)
    }
}

const _: fn(&dyn SkillsService) = |_| {};

#[cfg(test)]
mod tests {
    use super::*;
    use ams_view::{InstallModeView, SkillScopeView};

    /// An implementation that supplies nothing: every method answers `AMS-SVC-010`.
    struct Empty;
    impl SkillsService for Empty {}

    fn request() -> SkillSourceRequest {
        SkillSourceRequest {
            source: "a/b".into(),
            skill: None,
            targets: Vec::new(),
            scope: SkillScopeView::User,
            mode: InstallModeView::Copy,
            allow_insecure_source: false,
        }
    }

    #[test]
    fn every_method_answers_not_available_by_default_and_through_an_arc() {
        let s = Arc::new(Empty);
        let c = CancelToken::default();
        assert_eq!(s.runner_status().err().map(|e| e.code), Some("AMS-SVC-010"));
        assert_eq!(s.skill_targets().err().map(|e| e.code), Some("AMS-SVC-010"));
        assert_eq!(s.installed().err().map(|e| e.code), Some("AMS-SVC-010"));
        assert_eq!(
            s.runner_install_preview().err().map(|e| e.code),
            Some("AMS-SVC-010")
        );
        assert_eq!(
            s.install_runner(&mut |_| {}).err().map(|e| e.code),
            Some("AMS-SVC-010")
        );
        assert_eq!(
            s.run_preview(SkillOperationKind::Preview, &request())
                .err()
                .map(|e| e.code),
            Some("AMS-SVC-010")
        );
        assert_eq!(
            s.preview(&request(), &c, &mut |_| {}).err().map(|e| e.code),
            Some("AMS-SVC-010")
        );
        assert_eq!(
            s.find("x", &c, &mut |_| {}).err().map(|e| e.code),
            Some("AMS-SVC-010")
        );
        assert_eq!(
            s.plan_install(SkillPreviewId(1)).err().map(|e| e.code),
            Some("AMS-SVC-010")
        );
        assert_eq!(
            s.cancel_skill_plan(PlanId(1)).err().map(|e| e.code),
            Some("AMS-SVC-010")
        );
    }
}
