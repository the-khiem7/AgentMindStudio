//! The write side of the application service: `WriteApp` implements the UI's `WriteService` over
//! the engine. It turns the opaque item keys of a request into engine targets through an
//! `ItemResolver` (the application owns the inventory), runs the engine, and returns redacted view
//! data only. Every failure is the four-part text of INV-15; no raw error crosses this boundary.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use ams_adapter_api::model::{BindingChange, McpArtifactSpec, Transport};
use ams_service_api::{CancelToken as UiCancel, ServiceError, WriteService};
use ams_view::{
    ApplyEvent as ViewEvent, ApplyOutcome, BindingEdit, ClientId, ConfirmToken as ViewToken,
    ConflictChoice, EndpointEdit, HistoryView, ItemKey, OpId, PlanId as ViewPlanId, PlanReview,
    WarningKind, WritePlanRequest,
};

use crate::conflict::{CarryNote, ConflictAction};
use crate::engine::Engine;
use crate::error::{ApplyError, EngineError, Recovery};
use crate::ops::{ConfirmToken, OperationId, PlanId, PlanKind};
use crate::plan::{Request, TargetRef};
use crate::present;
use crate::process::CancelToken;
use crate::redact::Redactor;

/// A binding as the last scan saw it: where it is written through and its portable definition.
#[derive(Clone, Debug)]
pub struct ResolvedItem {
    pub target: TargetRef,
    pub name: String,
    /// The portable fields, used when the item is the source of an add. No credential value.
    pub artifact: McpArtifactSpec,
    pub carried: CarryNote,
}

/// The application's view of its inventory, for the write side.
pub trait ItemResolver: Send + Sync {
    /// The binding behind an item key, `None` when the key is stale.
    fn resolve(&self, item: ItemKey) -> Option<ResolvedItem>;
    /// Every binding behind an item key: a logical item that several clients hold resolves to one
    /// binding per file. Empty when the key is stale. Used by "remove everywhere", which lists every file.
    fn resolve_all(&self, item: ItemKey) -> Vec<ResolvedItem> {
        self.resolve(item).into_iter().collect()
    }
    /// The target a client's MCP configuration is written through, `None` when the client has none.
    fn target_for(&self, client: ClientId) -> Option<TargetRef>;
}

pub struct WriteApp<R> {
    engine: Arc<Engine>,
    resolver: R,
    redactor: Redactor,
    generation: AtomicU64,
}

impl<R> std::fmt::Debug for WriteApp<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("WriteApp")
    }
}

fn conflict(c: &ConflictChoice) -> ConflictAction {
    match c {
        ConflictChoice::KeepTarget => ConflictAction::KeepTarget,
        ConflictChoice::OverwriteTarget => ConflictAction::OverwriteTarget,
        ConflictChoice::CreateRenamedCopy { new_name } => ConflictAction::CreateRenamedCopy {
            new_name: new_name.clone(),
        },
        ConflictChoice::MergeSupportedFields => ConflictAction::MergeSupportedFields,
        ConflictChoice::Skip => ConflictAction::Skip,
    }
}

fn change(e: &BindingEdit) -> BindingChange {
    BindingChange {
        set_enabled: e.enabled,
        set_transport: e.endpoint.as_ref().map(|t| match t {
            EndpointEdit::Remote { url } => Transport::Remote { url: url.clone() },
            EndpointEdit::Local { command, args } => Transport::Local {
                command: command.clone(),
                args: args.clone(),
            },
        }),
    }
}

impl<R: ItemResolver> WriteApp<R> {
    pub fn new(engine: Arc<Engine>, resolver: R) -> Self {
        Self {
            engine,
            resolver,
            redactor: Redactor::new(),
            generation: AtomicU64::new(0),
        }
    }

    /// The engine behind the service, for the writes that have no request on the service yet
    /// (skill folders, until the skills screens of a later phase).
    pub fn engine(&self) -> &Arc<Engine> {
        &self.engine
    }

    fn stale(&self) -> ServiceError {
        present::user_facing(&EngineError::TargetNotFound, Recovery::NotNeeded)
    }

    fn item(&self, key: ItemKey) -> Result<ResolvedItem, ServiceError> {
        self.resolver.resolve(key).ok_or_else(|| self.stale())
    }

    fn request(&self, r: WritePlanRequest) -> Result<Request, ServiceError> {
        Ok(match r {
            WritePlanRequest::AddBinding {
                from,
                to,
                on_conflict,
            } => {
                let src = self.item(from)?;
                let target = self.resolver.target_for(to).ok_or_else(|| self.stale())?;
                Request::AddBinding {
                    target,
                    artifact: src.artifact,
                    on_conflict: Some(conflict(&on_conflict)),
                    carried: src.carried,
                }
            }
            WritePlanRequest::UpdateBinding { item, edit } => {
                let i = self.item(item)?;
                Request::UpdateBinding {
                    target: i.target,
                    name: i.name,
                    change: change(&edit),
                }
            }
            WritePlanRequest::DisableBinding { item } => {
                let i = self.item(item)?;
                Request::DisableBinding {
                    target: i.target,
                    name: i.name,
                }
            }
            WritePlanRequest::RemoveBinding { item } => {
                let i = self.item(item)?;
                Request::RemoveBinding {
                    target: i.target,
                    name: i.name,
                }
            }
            WritePlanRequest::RemoveEverywhere { items } => {
                let mut targets: Vec<(TargetRef, String)> = Vec::new();
                for k in items {
                    let all = self.resolver.resolve_all(k);
                    if all.is_empty() {
                        return Err(self.stale());
                    }
                    for i in all {
                        if !targets.iter().any(|(t, _)| *t == i.target) {
                            targets.push((i.target, i.name));
                        }
                    }
                }
                Request::RemoveEverywhere { targets }
            }
            WritePlanRequest::UninstallContent { item } => Request::UninstallContent {
                content: self.item(item)?.name,
            },
            WritePlanRequest::RawEdit { item, text } => Request::RawEdit {
                target: self.item(item)?.target,
                bytes: text.into_bytes(),
            },
            // an import of a setup file is planned by the setup service of the application, which
            // turns it into an Add request; this service has no file to read
            WritePlanRequest::AddFromSetup { .. } => {
                return Err(present::user_facing(
                    &EngineError::Unsupported,
                    Recovery::NotNeeded,
                ));
            }
        })
    }

    fn review(&self, request: Request) -> Result<PlanReview, ServiceError> {
        let r = self
            .engine
            .create_plan(request)
            .map_err(|e| present::user_facing(&e, Recovery::NotNeeded))?;
        Ok(present::review(
            &r.plan,
            r.token,
            &self.engine.snapshot_location(),
            self.engine.snapshot_cap_bytes(),
            &self.redactor,
        ))
    }

    fn run(
        &self,
        plan: ViewPlanId,
        cancel: &UiCancel,
        progress: &mut dyn FnMut(ViewEvent),
    ) -> Result<ApplyOutcome, ServiceError> {
        let id = PlanId(plan.0);
        let token = CancelToken(cancel.flag());
        let mut sink = |e: crate::plan::ApplyEvent| {
            progress(present::event_view(plan, &e, &self.redactor));
        };
        match self.engine.apply(id, &token, &mut sink) {
            Ok(r) => Ok(present::outcome(&r, &self.redactor)),
            Err(e) => Err(self.failure(&e)),
        }
    }

    fn failure(&self, e: &ApplyError) -> ServiceError {
        present::user_facing_apply(e)
    }
}

impl<R: ItemResolver + 'static> WriteService for WriteApp<R> {
    fn create_plan(&self, request: WritePlanRequest) -> Result<PlanReview, ServiceError> {
        let r = self.request(request)?;
        self.review(r)
    }

    fn confirm(
        &self,
        plan: ViewPlanId,
        token: ViewToken,
        acknowledged: &[WarningKind],
    ) -> Result<(), ServiceError> {
        self.engine
            .confirm(PlanId(plan.0), ConfirmToken(token.0), acknowledged)
            .map(|_| ())
            .map_err(|e| present::user_facing(&e, Recovery::NotNeeded))
    }

    fn apply(
        &self,
        plan: ViewPlanId,
        cancel: &UiCancel,
        progress: &mut dyn FnMut(ViewEvent),
    ) -> Result<ApplyOutcome, ServiceError> {
        if self
            .engine
            .plan(PlanId(plan.0))
            .is_some_and(|p| p.kind == PlanKind::Domain(crate::ops::Operation::RestoreSnapshot))
        {
            // a restore has its own entry so the UI cannot run one by accident
            return Err(present::user_facing(
                &EngineError::BadRequest,
                Recovery::NotNeeded,
            ));
        }
        self.run(plan, cancel, progress)
    }

    fn cancel_plan(&self, plan: ViewPlanId) -> Result<(), ServiceError> {
        self.engine
            .cancel_plan(PlanId(plan.0))
            .map_err(|e| present::user_facing(&e, Recovery::NotNeeded))
    }

    fn history(&self) -> Result<HistoryView, ServiceError> {
        let rows = self
            .engine
            .history()
            .map_err(|e| present::user_facing(&e, Recovery::NotNeeded))?;
        let g = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        Ok(present::history_with(&rows, g, &self.redactor, &|op| {
            self.engine.is_folder_operation(op)
        }))
    }

    fn restore_preview(&self, operation: OpId) -> Result<PlanReview, ServiceError> {
        self.review(Request::RestoreSnapshot {
            operation: OperationId(operation.0),
        })
    }

    fn restore(
        &self,
        plan: ViewPlanId,
        cancel: &UiCancel,
        progress: &mut dyn FnMut(ViewEvent),
    ) -> Result<ApplyOutcome, ServiceError> {
        let is_restore = self
            .engine
            .plan(PlanId(plan.0))
            .is_some_and(|p| p.kind == PlanKind::Domain(crate::ops::Operation::RestoreSnapshot));
        if !is_restore {
            return Err(present::user_facing(
                &EngineError::BadRequest,
                Recovery::NotNeeded,
            ));
        }
        self.run(plan, cancel, progress)
    }

    fn recover(&self, operation: OpId) -> Result<ApplyOutcome, ServiceError> {
        self.engine
            .recover(OperationId(operation.0))
            .map(|r| present::recovery_outcome(&r, &self.redactor))
            .map_err(|e| present::user_facing(&e, Recovery::NotNeeded))
    }
}
