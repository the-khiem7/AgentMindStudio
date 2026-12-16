//! The real Windows ports of the application service.

use std::path::Path;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use ams_platform::ports::RealRun;
use ams_platform::probe::{RealProbe, long_path_prefix};
use ams_platform::update::{RepoRef, UpdateChecker};
use ams_platform::window::open_in_browser;

use super::ports::{Ports, SharedFs};

/// The ports of the product: the bounded real file system, the real metadata probe, the real
/// update check over the user's proxy setting, the browser and the system clock.
pub fn real_ports() -> Ports {
    Ports {
        open_root: Arc::new(|base| {
            ams_platform::ports::RealFs::open(Path::new(base))
                .ok()
                .map(|fs| SharedFs(Arc::new(fs)))
        }),
        probe: Arc::new(RealProbe::from_process_env()),
        long_path: Arc::new(long_path_prefix),
        run: Arc::new(RealRun),
        check_update: Arc::new(|current| {
            UpdateChecker::for_user(RepoRef::from_build())?.check(current)
        }),
        open_url: Arc::new(open_in_browser),
        now_ms: Arc::new(|| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        }),
    }
}
