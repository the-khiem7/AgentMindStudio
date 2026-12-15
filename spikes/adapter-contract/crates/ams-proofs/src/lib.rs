//! Reference implementations used by the SPK-5 and SPK-6 proofs: the byte-diff envelope check,
//! the front-matter splitter (rules FM-1) and the endpoint fingerprint (rules R1 to R10, L1 to L7).
//! The integration tests under `tests/` run the proof procedures against them.
#![forbid(unsafe_code)]

pub mod catalogue;
pub mod envelope;
pub mod fingerprint;
pub mod frontmatter;
pub mod service_sim;
