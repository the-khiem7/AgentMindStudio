//! The write side of the application service (Phase 2). It is a separate trait from the read-only
//! [`crate::Service`], so a screen that only reads cannot call it and the Phase 1 implementors stay
//! as they are. Every method is blocking and returns redacted view data only; the UI calls them off
//! the UI thread. A secret value never appears in a request or a reply.
//!
//! Order of a write (INV-2, INV-3, INV-4): `create_plan` shows the review and mints the confirm
//! token, `confirm` consumes the token (and the acknowledged warnings), `apply` runs the pipeline of
//! sourcecode section 2 and reports progress events. `cancel_plan` works until the first write.
use crate::{CancelToken, ServiceError};
use ams_view::{
    ApplyEvent, ApplyOutcome, ArtifactKind, CompareView, ConfirmToken, CoverageActionsView,
    HistoryView, ItemKey, OpId, PlanId, PlanReview, ReloadGuidanceView, SafeText, UserFacingError,
    WarningKind, WritePlanRequest,
};
use std::sync::Arc;

pub trait WriteService: Send + Sync + 'static {
    /// Builds the plan for one chosen domain operation (or a Raw Config edit) and returns its
    /// review. Nothing is written. The review holds the confirm token.
    fn create_plan(&self, request: WritePlanRequest) -> Result<PlanReview, ServiceError>;

    /// Consumes the token of the review the user saw. `acknowledged` must cover every warning of
    /// the review that needs acknowledgement. A wrong, used or missing token is refused.
    fn confirm(
        &self,
        plan: PlanId,
        token: ConfirmToken,
        acknowledged: &[WarningKind],
    ) -> Result<(), ServiceError>;

    /// Runs a confirmed plan. `progress` receives stage and per-path events in pipeline order.
    /// `cancel` is honoured until the first file is written; after that the run completes or
    /// recovers.
    fn apply(
        &self,
        plan: PlanId,
        cancel: &CancelToken,
        progress: &mut dyn FnMut(ApplyEvent),
    ) -> Result<ApplyOutcome, ServiceError>;

    /// Drops a plan that was not applied. Nothing was written.
    fn cancel_plan(&self, plan: PlanId) -> Result<(), ServiceError>;

    /// The audit list of operations, newest first, with the operations that need recovery.
    fn history(&self) -> Result<HistoryView, ServiceError>;

    /// The restore preview of one earlier operation: the diff from the current files to its
    /// snapshot, the fingerprints and any external change. It is a normal plan; `confirm` and
    /// `restore` follow.
    fn restore_preview(&self, operation: OpId) -> Result<PlanReview, ServiceError>;

    /// Runs a confirmed restore plan (a plan made by `restore_preview`). It is itself
    /// fingerprint-checked, re-parsed, verified and audited, and the record it restores from stays.
    fn restore(
        &self,
        plan: PlanId,
        cancel: &CancelToken,
        progress: &mut dyn FnMut(ApplyEvent),
    ) -> Result<ApplyOutcome, ServiceError>;

    /// Recovers an operation that an interrupted run left in `recovery_required`.
    fn recover(&self, operation: OpId) -> Result<ApplyOutcome, ServiceError>;

    // ---- Phase 3 ---------------------------------------------------------------------------------
    // Each method below has a default body that answers `AMS-SVC-010`, so an implementation written
    // before Phase 3 keeps compiling and the screens show their empty state.

    /// What the Coverage matrix of one artifact family may offer on each cell, with the capability of
    /// every client row (INV-7). Read only: nothing is written.
    fn coverage_actions(&self, kind: ArtifactKind) -> Result<CoverageActionsView, ServiceError> {
        let _ = kind;
        Err(not_available())
    }

    /// The portable structure of one item apart from the per-client credential overrides, with its
    /// compatibility with each target. Read only.
    fn compare_view(&self, item: ItemKey) -> Result<CompareView, ServiceError> {
        let _ = item;
        Err(not_available())
    }

    /// Restart or reload guidance per client for an operation that was applied.
    fn reload_guidance(&self, operation: OpId) -> Result<ReloadGuidanceView, ServiceError> {
        let _ = operation;
        Err(not_available())
    }
}

/// Code of the answer a service gives for a Phase 3 method it does not implement.
pub const CODE_NOT_AVAILABLE: &str = "AMS-SVC-010";

/// The four-part error of a method this service does not provide (INV-15).
pub fn not_available() -> ServiceError {
    UserFacingError {
        code: CODE_NOT_AVAILABLE,
        what_failed: SafeText::from_catalogue("This information is not available."),
        what_was_protected: SafeText::from_catalogue("No file was read or changed."),
        cause: Some(SafeText::from_catalogue(
            "This version of the application does not provide it.",
        )),
        next_action: SafeText::from_catalogue("Nothing to do. The rest of the page still works."),
    }
}

impl<S: WriteService + ?Sized> WriteService for Arc<S> {
    fn create_plan(&self, request: WritePlanRequest) -> Result<PlanReview, ServiceError> {
        (**self).create_plan(request)
    }
    fn confirm(
        &self,
        plan: PlanId,
        token: ConfirmToken,
        acknowledged: &[WarningKind],
    ) -> Result<(), ServiceError> {
        (**self).confirm(plan, token, acknowledged)
    }
    fn apply(
        &self,
        plan: PlanId,
        cancel: &CancelToken,
        progress: &mut dyn FnMut(ApplyEvent),
    ) -> Result<ApplyOutcome, ServiceError> {
        (**self).apply(plan, cancel, progress)
    }
    fn cancel_plan(&self, plan: PlanId) -> Result<(), ServiceError> {
        (**self).cancel_plan(plan)
    }
    fn history(&self) -> Result<HistoryView, ServiceError> {
        (**self).history()
    }
    fn restore_preview(&self, operation: OpId) -> Result<PlanReview, ServiceError> {
        (**self).restore_preview(operation)
    }
    fn restore(
        &self,
        plan: PlanId,
        cancel: &CancelToken,
        progress: &mut dyn FnMut(ApplyEvent),
    ) -> Result<ApplyOutcome, ServiceError> {
        (**self).restore(plan, cancel, progress)
    }
    fn recover(&self, operation: OpId) -> Result<ApplyOutcome, ServiceError> {
        (**self).recover(operation)
    }
    fn coverage_actions(&self, kind: ArtifactKind) -> Result<CoverageActionsView, ServiceError> {
        (**self).coverage_actions(kind)
    }
    fn compare_view(&self, item: ItemKey) -> Result<CompareView, ServiceError> {
        (**self).compare_view(item)
    }
    fn reload_guidance(&self, operation: OpId) -> Result<ReloadGuidanceView, ServiceError> {
        (**self).reload_guidance(operation)
    }
}

const _: fn(&dyn WriteService) = |_| {};

#[cfg(test)]
mod tests {
    use super::*;

    /// An implementation that predates Phase 3: it supplies only the Phase 2 methods.
    struct Old;

    fn refuse<T>() -> Result<T, ServiceError> {
        Err(not_available())
    }

    impl WriteService for Old {
        fn create_plan(&self, _: WritePlanRequest) -> Result<PlanReview, ServiceError> {
            refuse()
        }
        fn confirm(
            &self,
            _: PlanId,
            _: ConfirmToken,
            _: &[WarningKind],
        ) -> Result<(), ServiceError> {
            refuse()
        }
        fn apply(
            &self,
            _: PlanId,
            _: &CancelToken,
            _: &mut dyn FnMut(ApplyEvent),
        ) -> Result<ApplyOutcome, ServiceError> {
            refuse()
        }
        fn cancel_plan(&self, _: PlanId) -> Result<(), ServiceError> {
            refuse()
        }
        fn history(&self) -> Result<HistoryView, ServiceError> {
            refuse()
        }
        fn restore_preview(&self, _: OpId) -> Result<PlanReview, ServiceError> {
            refuse()
        }
        fn restore(
            &self,
            _: PlanId,
            _: &CancelToken,
            _: &mut dyn FnMut(ApplyEvent),
        ) -> Result<ApplyOutcome, ServiceError> {
            refuse()
        }
        fn recover(&self, _: OpId) -> Result<ApplyOutcome, ServiceError> {
            refuse()
        }
    }

    #[test]
    fn the_phase_3_methods_answer_not_available_by_default_and_through_an_arc() {
        let w = Old;
        assert_eq!(
            w.coverage_actions(ArtifactKind::Mcp).err().map(|e| e.code),
            Some(CODE_NOT_AVAILABLE)
        );
        assert_eq!(
            w.compare_view(ItemKey(1)).err().map(|e| e.code),
            Some("AMS-SVC-010")
        );
        let shared = Arc::new(Old);
        assert_eq!(
            shared.reload_guidance(OpId(1)).err().map(|e| e.code),
            Some("AMS-SVC-010")
        );
    }

    #[test]
    fn the_not_available_error_has_four_parts_and_no_value() {
        let e = not_available();
        assert!(e.what_failed.as_str().len() > 10);
        assert!(e.what_was_protected.as_str().len() > 10);
        assert!(e.cause.is_some());
        assert!(e.next_action.as_str().len() > 10);
    }
}
