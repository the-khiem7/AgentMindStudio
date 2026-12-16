//! The ports the application service takes, as trait objects, so the same service runs against
//! the real Windows ports in the product and against spies and fakes in tests (AMS-D48). Every
//! way the service reaches outside its own memory is one of these fields: reading the roots, the
//! metadata probe, the network of the update check, the browser and the clock. `run` is the
//! process port: Phase 1 never calls it, and a test holds a spy on it to prove that.

use std::sync::Arc;

use ams_core::link::{LinkPort, NodeKind};
use ams_core::ports::{FsPort, LockGuard, PortResult, RunPort};
use ams_platform::update::{UpdateError, UpdateReport};
use ams_registry::detect::MetadataProbe;

/// A bounded file system that can also show linked sources: the pair of ports the read service takes.
pub trait ScanFs: FsPort + LinkPort + Send + Sync + 'static {}
impl<T: FsPort + LinkPort + Send + Sync + 'static> ScanFs for T {}

/// A shared handle to a [`ScanFs`] that is itself an `FsPort` and a `LinkPort`.
#[derive(Clone)]
pub struct SharedFs(pub Arc<dyn ScanFs>);

impl std::fmt::Debug for SharedFs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SharedFs")
    }
}

impl FsPort for SharedFs {
    fn read(&self, rel: &str, max: usize) -> PortResult<Vec<u8>> {
        self.0.read(rel, max)
    }
    fn write_new(&self, rel: &str, bytes: &[u8]) -> PortResult<()> {
        self.0.write_new(rel, bytes)
    }
    fn replace(&self, rel: &str, bytes: &[u8]) -> PortResult<()> {
        self.0.replace(rel, bytes)
    }
    fn list(&self, rel: &str) -> PortResult<Vec<String>> {
        self.0.list(rel)
    }
    fn lock_exclusive(&self, rel: &str) -> PortResult<Box<dyn LockGuard>> {
        self.0.lock_exclusive(rel)
    }
    fn digest(&self) -> PortResult<String> {
        self.0.digest()
    }
}

impl LinkPort for SharedFs {
    fn node_kind(&self, rel: &str) -> PortResult<NodeKind> {
        self.0.node_kind(rel)
    }
    fn read_linked(&self, rel: &str, max: usize) -> PortResult<Vec<u8>> {
        self.0.read_linked(rel, max)
    }
    fn list_linked(&self, rel: &str) -> PortResult<Vec<String>> {
        self.0.list_linked(rel)
    }
}

/// Opens the bounded file system of one absolute folder; `None` when it cannot be opened.
pub type OpenRoot = Arc<dyn Fn(&str) -> Option<SharedFs> + Send + Sync>;
/// Expands 8.3 short names of an absolute path.
pub type LongPath = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;
/// One update check against the running version; the user triggers it (AMS-D25).
pub type CheckUpdate = Arc<dyn Fn(&str) -> Result<UpdateReport, UpdateError> + Send + Sync>;
/// Opens an `https` page in the browser after the user confirmed.
pub type OpenUrl = Arc<dyn Fn(&str) -> std::io::Result<()> + Send + Sync>;
/// UTC milliseconds.
pub type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;

/// Everything the service uses from the outside world.
#[derive(Clone)]
pub struct Ports {
    pub open_root: OpenRoot,
    pub probe: Arc<dyn MetadataProbe + Send + Sync>,
    pub long_path: LongPath,
    /// Not used in Phase 1: AMS starts no process. Held so a test can prove it.
    pub run: Arc<dyn RunPort + Send + Sync>,
    pub check_update: CheckUpdate,
    pub open_url: OpenUrl,
    pub now_ms: Clock,
}

impl std::fmt::Debug for Ports {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Ports")
    }
}
