//! Client version against the verified range of a write row (AMS-D10, INV-7). A version outside
//! the range, or one nobody could read, is `version unverified` and blocks the write: the range is
//! the set of versions whose files were read and proven (TST-41). Pure; the version text comes
//! from detection and is only compared here.
use ams_adapter_api::capability::{CapabilityRow, VersionRange};

/// Result of checking one detected client version against one row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RangeStatus {
    /// The version lies inside the verified range.
    Inside,
    /// The version lies outside the verified range: `version unverified`.
    Outside,
    /// No version was detected, or its text has no numeric part: `version unverified`.
    Unknown,
    /// The row declares no write table, so there is no range to check.
    NoWrite,
}

impl RangeStatus {
    /// True when a write through this row must not proceed (error `AMS-ADP-002`).
    pub const fn blocks_write(self) -> bool {
        !matches!(self, Self::Inside)
    }
}

/// Leading numeric dotted part of a version text (`7.8.40-win32-x64` gives `[7, 8, 40]`).
fn key(v: &str) -> Option<Vec<u64>> {
    let v = v.trim().trim_start_matches(['v', 'V']);
    let end = v
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(v.len());
    let head = v[..end].trim_matches('.');
    if head.is_empty() {
        return None;
    }
    head.split('.').map(|p| p.parse::<u64>().ok()).collect()
}

fn cmp(a: &[u64], b: &[u64]) -> std::cmp::Ordering {
    let n = a.len().max(b.len());
    for i in 0..n {
        let (x, y) = (
            a.get(i).copied().unwrap_or(0),
            b.get(i).copied().unwrap_or(0),
        );
        if x != y {
            return x.cmp(&y);
        }
    }
    std::cmp::Ordering::Equal
}

/// True when `version` lies in `range` (both ends included). A range end that does not parse
/// puts every version outside.
pub fn in_range(version: &str, range: &VersionRange) -> bool {
    let (Some(v), Some(lo), Some(hi)) = (key(version), key(&range.min), key(&range.max)) else {
        return false;
    };
    cmp(&v, &lo).is_ge() && cmp(&v, &hi).is_le()
}

/// Checks `version` (as detected, `None` when unknown) against the write table of `row`.
pub fn client_range_status(row: &CapabilityRow, version: Option<&str>) -> RangeStatus {
    range_status(
        row.write
            .as_ref()
            .and_then(|w| w.verified_client_range.as_ref()),
        version,
    )
}

/// Checks `version` against a verified range that may be missing (a skill write declaration).
pub fn range_status(range: Option<&VersionRange>, version: Option<&str>) -> RangeStatus {
    let Some(range) = range else {
        return RangeStatus::NoWrite;
    };
    match version {
        None => RangeStatus::Unknown,
        Some(v) if key(v).is_none() => RangeStatus::Unknown,
        Some(v) if in_range(v, range) => RangeStatus::Inside,
        Some(_) => RangeStatus::Outside,
    }
}
