//! `DiscoverPort` for the real filesystem: resolves the plain-file sources an adapter declares
//! against the session environment and reads each one under the bounded-read rules (INV-23 to
//! INV-25, AMS-D37) with links never followed for a write (AMS-D38). A linked file is read once, for
//! display, and reported as linked. The fingerprint is the length and SHA-256 of the bytes read.
//!
//! The engine calls it again at apply time, so it holds no state between calls.

use std::sync::Arc;

use ams_adapter_api::model::{AdapterId, ObservationSet, ObservedSource, ReadState, SourceShape};
use ams_adapter_api::tokens::{EnvSnapshot, resolve};
use ams_core::ops::TargetPath;
use ams_core::txports::{DiscoverPort, DiscoveredFile, Discovery, PortFailure};
use ams_registry::Registry;
use sha2::{Digest, Sha256};

use crate::txfs::{Bounded, Kind, MAX_FILE_BYTES, clean, open_read, probe, read_bounded};

/// The real `DiscoverPort`.
pub struct FileDiscover {
    registry: Arc<Registry>,
    env: EnvSnapshot,
    max_bytes: usize,
}

impl std::fmt::Debug for FileDiscover {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FileDiscover")
    }
}

impl FileDiscover {
    /// `env` is the session environment captured for this scan (see `hostenv::HostEnv`).
    pub fn new(registry: Arc<Registry>, env: EnvSnapshot) -> Self {
        Self {
            registry,
            env,
            max_bytes: MAX_FILE_BYTES,
        }
    }

    /// A lower read ceiling, for tests.
    #[must_use]
    pub fn with_max_bytes(mut self, max: usize) -> Self {
        self.max_bytes = max;
        self
    }

    fn observe(&self, path: &str) -> (ObservedSource, bool) {
        let mut o = ObservedSource::absent(
            ams_adapter_api::model::SourceId(String::new()),
            ReadState::NotFound,
        );
        let Ok(p) = clean(&TargetPath(path.to_owned())) else {
            o.state = ReadState::Unreadable;
            return (o, false);
        };
        let probed = match probe(&p) {
            Ok(x) => x,
            Err(_) => {
                o.state = ReadState::Unreadable;
                return (o, false);
            }
        };
        o.linked = probed.linked;
        match probed.kind {
            Kind::Missing => {}
            Kind::Dir => o.state = ReadState::Unreadable,
            Kind::File => {
                match open_read(&p, probed.linked).and_then(|f| read_bounded(f, self.max_bytes)) {
                    Ok(Bounded::Bytes(b)) => {
                        o.sha256 = Sha256::digest(&b).into();
                        o.bytes = b;
                        o.state = ReadState::Present;
                    }
                    Ok(Bounded::TooLarge) => o.state = ReadState::TooLarge,
                    Err(e) if crate::txfs::is_missing(&e) => o.state = ReadState::NotFound,
                    Err(_) => o.state = ReadState::Unreadable,
                }
            }
        }
        (o, probed.linked)
    }
}

impl DiscoverPort for FileDiscover {
    fn discover(&self, adapter: &AdapterId) -> Result<Discovery, PortFailure> {
        let entry = self
            .registry
            .adapter(adapter)
            .ok_or(PortFailure::NotFound)?;
        let mut sources = Vec::new();
        let mut files = Vec::new();
        for decl in &entry.descriptor.sources {
            // write-side discovery covers plain-file sources; folder shapes carry no write target
            if decl.shape != SourceShape::File {
                continue;
            }
            let Ok(resolved) = resolve(&decl.template, &self.env, &entry.tokens) else {
                // no value and no safe default: the source is simply not there
                sources.push(ObservedSource::absent(decl.id.clone(), ReadState::NotFound));
                continue;
            };
            let (mut o, linked) = self.observe(&resolved.path);
            o.source = decl.id.clone();
            sources.push(o);
            files.push(DiscoveredFile {
                source: decl.id.clone(),
                path: TargetPath(resolved.path),
                display: decl.template.clone(),
                scope: decl.scope,
                linked,
                surfaces: decl.consumers.clone(),
            });
        }
        Ok(Discovery {
            obs: ObservationSet {
                sources,
                env: self.env.clone(),
            },
            files,
        })
    }
}
