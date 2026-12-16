#![allow(dead_code)]
//! Shared helpers for the proof tests: fixture access and observation builders.
use ams_adapter_api::model::{ObservationSet, ObservedSource, ReadState, SourceId};
use ams_adapter_api::tokens::EnvSnapshot;
use sha2::{Digest, Sha256};
use std::path::PathBuf;

/// `fixtures/clients` of the repository, found from the crate manifest directory.
pub fn fixtures() -> PathBuf {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .map(PathBuf::from);
    root.unwrap_or_default().join("fixtures").join("clients")
}

pub fn fixture_bytes(rel: &str) -> Vec<u8> {
    std::fs::read(fixtures().join(rel)).unwrap_or_default()
}

pub fn env() -> EnvSnapshot {
    EnvSnapshot::new(
        Some(r"C:\Users\test"),
        Some(r"C:\Users\test\AppData\Roaming"),
        &[],
    )
}

pub fn present(id: &str, bytes: &[u8]) -> ObservedSource {
    ObservedSource {
        source: SourceId(id.to_owned()),
        state: ReadState::Present,
        bytes: bytes.to_vec(),
        sha256: Sha256::digest(bytes).into(),
    }
}

pub fn obs(id: &str, bytes: &[u8]) -> ObservationSet {
    ObservationSet {
        sources: vec![present(id, bytes)],
        env: env(),
    }
}

pub mod edit;
