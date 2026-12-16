//! Shared helper of the snapshot tests: restore reads the index rows from the database, ordered by
//! ordinal, and hands them to the filesystem half in `ams-platform`.
#![allow(dead_code)]

use std::path::Path;

use ams_core::snapshot::SnapErr;
use ams_store::snapshot::read_index;
use rusqlite::Connection;

pub fn restore(
    snap: &Path,
    c: &Connection,
    snap_id: [u8; 16],
    expected_token: &str,
    dest: &Path,
) -> Result<usize, SnapErr> {
    let rows = read_index(c, snap_id)?;
    ams_platform::snapshot::restore(snap, &rows, expected_token, dest)
}
