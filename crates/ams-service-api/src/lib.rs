//! Message vocabulary between the Slint UI thread and the core service thread.
//! The UI holds a `ServiceHandle` and nothing else. It has no filesystem, process or network API.
#![forbid(unsafe_code)]

use ams_view::{ConfirmToken, InventoryView, ItemKey, OpId, PlanId, PlanView, UserFacingError};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};

/// UI to service. Closed set; every variant is an intent, never an effect.
#[derive(Debug)]
pub enum Command {
    ScanAll {
        op: OpId,
    },
    Cancel {
        op: OpId,
    },
    OpenDetail {
        item: ItemKey,
    },
    BuildPlan {
        op: OpId,
        intent: PlanIntent,
    },
    /// Needs the token that came with the `PlanView` the user reviewed.
    ConfirmApply {
        op: OpId,
        plan: PlanId,
        token: ConfirmToken,
    },
    /// Raw Config goes through the same pipeline: the text is user input, not a file path.
    SubmitRawEdit {
        op: OpId,
        item: ItemKey,
        text: String,
    },
    Shutdown,
}

#[derive(Debug)]
pub enum PlanIntent {
    AddBinding { from: ItemKey, to_surface: ItemKey },
    Disable { item: ItemKey },
    Remove { item: ItemKey },
}

/// Service to UI. Delivered on the UI thread by `invoke_from_event_loop` (see the doc).
#[derive(Clone, Debug)]
pub enum Event {
    Progress { op: OpId, done: u32, total: u32 }, // coalesced, latest wins
    Inventory(InventoryView),
    PlanReady(PlanView),
    Applied { op: OpId },
    Failed { op: OpId, error: UserFacingError },
}

#[derive(Clone, Debug)]
pub struct ServiceHandle {
    tx: mpsc::SyncSender<Command>,
} // bounded: back pressure, not an unbounded queue

impl ServiceHandle {
    pub fn new(tx: mpsc::SyncSender<Command>) -> Self {
        Self { tx }
    }
    /// Non-blocking: the UI thread must never wait on the service. `false` means busy; show it.
    pub fn try_send(&self, c: Command) -> bool {
        self.tx.try_send(c).is_ok()
    }
}

/// Cooperative cancellation shared by the service and its workers (AMS-Q5 decides the final shape).
#[derive(Clone, Default, Debug)]
pub struct CancelToken(Arc<AtomicBool>);
impl CancelToken {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}
