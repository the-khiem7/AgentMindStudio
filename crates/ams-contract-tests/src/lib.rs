//! Contract tests for the adapter API: reference implementations of the write algorithms (the
//! byte-diff envelope check, the front-matter splitter, the endpoint fingerprint, the error
//! catalogue and a service simulation) and the integration tests that run the adapter contract
//! procedures against the adapters, the registry and the UI boundary types.
//! This crate is a test harness. It is not linked into the application.
#![forbid(unsafe_code)]

pub mod catalogue;
pub mod envelope;
pub mod fingerprint;
pub mod frontmatter;
pub mod service_sim;
