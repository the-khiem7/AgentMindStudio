//! Database half of the snapshot store: the index rows of a snapshot (`snapshot` and
//! `snapshot_entry`). The filesystem half, which copies the files and restores them, is in
//! `ams_platform::snapshot`. Rows are written with an explicit `ordinal` and read ordered by it
//! (AMS-D54); the entry key text is never used for ordering.

use ams_core::snapshot::{Entry, EntryKind};
use rusqlite::Connection;

pub use ams_core::snapshot::{SnapErr, hex};

/// Records a verified snapshot and its entries in one `BEGIN IMMEDIATE` transaction.
pub fn record(
    c: &mut Connection,
    op_id: [u8; 16],
    snap_id: [u8; 16],
    entries: &[Entry],
    now_ms: i64,
) -> rusqlite::Result<()> {
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    tx.execute(
        "INSERT INTO snapshot (id, operation_id, created_at, verified) VALUES (?1,?2,?3,1)",
        (&snap_id[..], &op_id[..], now_ms),
    )?;
    for e in entries {
        tx.execute(
            "INSERT INTO snapshot_entry
               (snapshot_id, entry_key, target_token, kind, byte_length, algo, digest, ordinal)
             VALUES (?1,?2,?3,?4,?5,'sha256',?6,?7)",
            (
                &snap_id[..],
                &e.key,
                &e.token,
                e.kind.as_str(),
                e.len as i64,
                &e.digest[..],
                e.ordinal as i64,
            ),
        )?;
    }
    tx.commit()
}

/// The index rows of a snapshot ordered by `ordinal`, which is the order restore verifies and
/// writes them in.
pub fn read_index(c: &Connection, snap_id: [u8; 16]) -> Result<Vec<Entry>, SnapErr> {
    let io = |e: rusqlite::Error| SnapErr::Io(e.to_string());
    let mut st = c
        .prepare(
            "SELECT entry_key, ordinal, target_token, kind, byte_length, digest
             FROM snapshot_entry WHERE snapshot_id = ?1 ORDER BY ordinal",
        )
        .map_err(io)?;
    let rows = st
        .query_map([&snap_id[..]], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, i64>(4)?,
                r.get::<_, Vec<u8>>(5)?,
            ))
        })
        .map_err(io)?;
    let mut out = Vec::new();
    for row in rows {
        let (key, ordinal, token, kind, len, digest) = row.map_err(io)?;
        let kind = EntryKind::parse(&kind).ok_or_else(|| SnapErr::Corrupt(key.clone()))?;
        let digest: [u8; 32] = digest
            .try_into()
            .map_err(|_| SnapErr::Corrupt(key.clone()))?;
        out.push(Entry {
            key,
            ordinal: u64::try_from(ordinal).map_err(|_| SnapErr::IndexMismatch)?,
            token,
            kind,
            len: u64::try_from(len).map_err(|_| SnapErr::IndexMismatch)?,
            digest,
        });
    }
    Ok(out)
}
