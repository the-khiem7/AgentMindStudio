//! The detected client versions the plan-time gate reads (INV-7, AMS-D10): a write is planned only
//! when the version of the target surface lies inside the verified range of its row. The source of
//! the versions is injected (the application passes the last detection), so the engine stays pure.

use std::collections::BTreeMap;

use ams_adapter_api::model::{AdapterId, SurfaceId};
use ams_registry::Registry;

/// The detected version text of one surface, `None` when nobody could read it.
pub trait DetectedVersions: Send + Sync {
    fn version(&self, adapter: &AdapterId, surface: &SurfaceId) -> Option<String>;
}

/// No version is known: every write is blocked.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoVersions;

impl DetectedVersions for NoVersions {
    fn version(&self, _: &AdapterId, _: &SurfaceId) -> Option<String> {
        None
    }
}

/// A fixed table of versions, for the tests and for a detection snapshot.
#[derive(Clone, Debug, Default)]
pub struct StaticVersions(BTreeMap<(String, String), String>);

impl StaticVersions {
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn with(mut self, adapter: &str, surface: &str, version: &str) -> Self {
        self.0
            .insert((adapter.to_owned(), surface.to_owned()), version.to_owned());
        self
    }

    /// For every row that declares a verified range (MCP write tables and skill declarations),
    /// the lowest version of that range: a client that sits inside its row.
    pub fn inside(registry: &Registry) -> Self {
        let mut s = Self::new();
        for e in registry.entries() {
            let d = &e.descriptor;
            for r in &d.rows {
                if let Some(range) = r
                    .write
                    .as_ref()
                    .and_then(|w| w.verified_client_range.as_ref())
                {
                    s = s.with(&d.id.0, &r.surface.0, &range.min);
                }
            }
            for k in &d.skill_writes {
                if let Some(range) = &k.verified_client_range {
                    s = s.with(&d.id.0, &k.surface.0, &range.min);
                }
            }
        }
        s
    }
}

impl DetectedVersions for StaticVersions {
    fn version(&self, adapter: &AdapterId, surface: &SurfaceId) -> Option<String> {
        self.0.get(&(adapter.0.clone(), surface.0.clone())).cloned()
    }
}
