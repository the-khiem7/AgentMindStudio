//! Message vocabulary between the Slint UI thread and the core service thread.
//! The UI holds a `ServiceHandle` and nothing else. It has no filesystem, process or network API.
#![forbid(unsafe_code)]

mod setup;
mod skills;
mod write;
pub use setup::SetupService;
pub use skills::SkillsService;
pub use write::{CODE_NOT_AVAILABLE, WriteService, not_available};

use ams_view::{
    AboutView, ArtifactKind, ClientsView, ConfirmToken, CoverageView, InventoryQuery,
    InventoryTree, InventoryView, ItemDetail, ItemKey, Mode, OpId, PlanId, PlanView, RawView,
    SettingsView, Theme, UpdateCheck, UserFacingError,
};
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
    /// The shared flag, for a worker that has its own cancellation type over the same flag.
    pub fn flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.0)
    }
}

/// Failure of a service call. It is always the four-part actionable error (INV-15).
pub type ServiceError = UserFacingError;

/// What the Phase 1 screens ask of the application. Every method is blocking and returns redacted
/// view data only; the UI calls them off the UI thread and shows a loading state meanwhile. A
/// method never writes a client file (read-only mode, FR-SAFE-5): the only state it changes is
/// AMS's own settings.
pub trait Service: Send + Sync + 'static {
    /// Last scan result for the Overview and Clients screens (no new scan).
    fn clients(&self) -> Result<ClientsView, ServiceError>;
    /// Scans the known global locations. Honour `cancel` between sources.
    fn scan(&self, cancel: &CancelToken) -> Result<ClientsView, ServiceError>;
    /// The inventory tree of one artifact family.
    fn inventory(
        &self,
        kind: ArtifactKind,
        query: &InventoryQuery,
    ) -> Result<InventoryTree, ServiceError>;
    /// Structured detail of one inventory item.
    fn detail(&self, item: ItemKey) -> Result<ItemDetail, ServiceError>;
    /// Redacted raw text of the source of one item.
    fn raw(&self, item: ItemKey) -> Result<RawView, ServiceError>;
    /// Cross-client presence of one artifact family.
    fn coverage(&self, kind: ArtifactKind) -> Result<CoverageView, ServiceError>;
    /// AMS settings.
    fn settings(&self) -> Result<SettingsView, ServiceError>;
    fn set_mode(&self, mode: Mode) -> Result<SettingsView, ServiceError>;
    fn set_theme(&self, theme: Theme) -> Result<SettingsView, ServiceError>;
    /// Adds a custom global folder. `input` is what the user typed; the service validates it.
    fn add_custom_folder(&self, input: &str) -> Result<SettingsView, ServiceError>;
    fn remove_custom_folder(&self, id: ItemKey) -> Result<SettingsView, ServiceError>;
    /// Version, licence and notices for the About dialog.
    fn about(&self) -> AboutView;
    /// One user-triggered request (AMS-D25). Never called in the background or at start-up.
    fn check_for_updates(&self, cancel: &CancelToken) -> Result<UpdateCheck, ServiceError>;
    /// Opens the release page of the last check in the browser. The UI asks the user first.
    fn open_release_page(&self) -> Result<(), ServiceError>;
}

/// A shared service is a service: the application keeps one `Arc` for the window and for the
/// shell's own use (window geometry) without a wrapper type.
impl<S: Service + ?Sized> Service for Arc<S> {
    fn clients(&self) -> Result<ClientsView, ServiceError> {
        (**self).clients()
    }
    fn scan(&self, cancel: &CancelToken) -> Result<ClientsView, ServiceError> {
        (**self).scan(cancel)
    }
    fn inventory(
        &self,
        kind: ArtifactKind,
        query: &InventoryQuery,
    ) -> Result<InventoryTree, ServiceError> {
        (**self).inventory(kind, query)
    }
    fn detail(&self, item: ItemKey) -> Result<ItemDetail, ServiceError> {
        (**self).detail(item)
    }
    fn raw(&self, item: ItemKey) -> Result<RawView, ServiceError> {
        (**self).raw(item)
    }
    fn coverage(&self, kind: ArtifactKind) -> Result<CoverageView, ServiceError> {
        (**self).coverage(kind)
    }
    fn settings(&self) -> Result<SettingsView, ServiceError> {
        (**self).settings()
    }
    fn set_mode(&self, mode: Mode) -> Result<SettingsView, ServiceError> {
        (**self).set_mode(mode)
    }
    fn set_theme(&self, theme: Theme) -> Result<SettingsView, ServiceError> {
        (**self).set_theme(theme)
    }
    fn add_custom_folder(&self, input: &str) -> Result<SettingsView, ServiceError> {
        (**self).add_custom_folder(input)
    }
    fn remove_custom_folder(&self, id: ItemKey) -> Result<SettingsView, ServiceError> {
        (**self).remove_custom_folder(id)
    }
    fn about(&self) -> AboutView {
        (**self).about()
    }
    fn check_for_updates(&self, cancel: &CancelToken) -> Result<UpdateCheck, ServiceError> {
        (**self).check_for_updates(cancel)
    }
    fn open_release_page(&self) -> Result<(), ServiceError> {
        (**self).open_release_page()
    }
}
