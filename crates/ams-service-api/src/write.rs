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
    ApplyEvent, ApplyOutcome, ConfirmToken, HistoryView, OpId, PlanId, PlanReview, WarningKind,
    WritePlanRequest,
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
}

const _: fn(&dyn WriteService) = |_| {};
