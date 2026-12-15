//! Probe code. `static_context` is allowed, `formatted_context` must be rejected by clippy.
use anyhow::{Context, Result};

pub fn static_context(v: Option<u32>) -> Result<u32> {
    v.context("value missing")
}

pub fn formatted_context(r: Result<u32, std::num::ParseIntError>, secret: &str) -> Result<u32> {
    r.with_context(|| format!("parsing {secret}"))
}

pub fn big_number_round_trip() -> String {
    let v: serde_json::Value = serde_json::from_str("{\"n\":123456789012345678901234567890}").unwrap_or_default();
    serde_json::to_string(&v).unwrap_or_default()
}
