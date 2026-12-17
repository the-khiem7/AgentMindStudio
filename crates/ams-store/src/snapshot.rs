//! Database half of the snapshot store: the index rows of a snapshot (`snapshot` and
//! `snapshot_entry`). The filesystem half, which copies the files and restores them, is in
//! `ams_platform::snapshot`. Rows are written with an explicit `ordinal` and read ordered by it
//! (AMS-D54); the entry key text is never used for ordering.

use ams_core::folderports::TreeSnapshotInfo;
use ams_core::ops::TargetPath;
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
    insert_snapshot(&tx, op_id, snap_id, entries, now_ms)?;
    tx.commit()
}

fn insert_snapshot(
    tx: &rusqlite::Transaction<'_>,
    op_id: [u8; 16],
    snap_id: [u8; 16],
    entries: &[Entry],
    now_ms: i64,
) -> rusqlite::Result<()> {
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
    Ok(())
}

/// Records a verified snapshot of one skill folder: the per-file rows of [`record`] and the tree row,
/// in one transaction. `tree.digest` is the fingerprint the copies must have; the rows are the
/// copies, one per file, with links as kind `link`.
pub fn record_tree(
    c: &mut Connection,
    op_id: [u8; 16],
    snap_id: [u8; 16],
    entries: &[Entry],
    now_ms: i64,
    tree: &TreeSnapshotInfo,
) -> rusqlite::Result<()> {
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    insert_snapshot(&tx, op_id, snap_id, entries, now_ms)?;
    tx.execute(
        "INSERT INTO snapshot_tree (snapshot_id, folder_path, digest, file_count, byte_count, link_count)
         VALUES (?1,?2,?3,?4,?5,?6)",
        (
            &snap_id[..],
            &tree.folder.0,
            &tree.digest[..],
            tree.files as i64,
            tree.bytes as i64,
            tree.links.len() as i64,
        ),
    )?;
    tx.commit()
}

/// The tree facts of a snapshot, read from the index: the folder row and the per-file rows. `None`
/// for a snapshot of single files. The relative paths come from the entry rows, so the index and
/// the manifest are compared on the same data.
pub fn read_tree(c: &Connection, snap_id: [u8; 16]) -> Result<Option<TreeSnapshotInfo>, SnapErr> {
    let io = |e: rusqlite::Error| SnapErr::Io(e.to_string());
    let row: Option<(String, Vec<u8>, i64, i64)> = c
        .query_row(
            "SELECT folder_path, digest, file_count, byte_count FROM snapshot_tree WHERE snapshot_id = ?1",
            [&snap_id[..]],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .map(Some)
        .or_else(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            other => Err(other),
        })
        .map_err(io)?;
    let Some((folder, digest, files, bytes)) = row else {
        return Ok(None);
    };
    let digest: [u8; 32] = digest
        .try_into()
        .map_err(|_| SnapErr::Corrupt("tree digest".into()))?;
    let prefix = format!("{folder}\\");
    let (mut rels, mut links) = (Vec::new(), Vec::new());
    for e in read_index(c, snap_id)? {
        let rel = e
            .token
            .get(prefix.len()..)
            .filter(|_| e.token.to_lowercase().starts_with(&prefix.to_lowercase()))
            .ok_or(SnapErr::IndexMismatch)?
            .replace('\\', "/");
        match e.kind {
            EntryKind::File => rels.push(rel),
            EntryKind::Link => links.push(rel),
        }
    }
    rels.sort();
    links.sort();
    Ok(Some(TreeSnapshotInfo {
        folder: TargetPath(folder),
        digest,
        files: u64::try_from(files).map_err(|_| SnapErr::IndexMismatch)?,
        bytes: u64::try_from(bytes).map_err(|_| SnapErr::IndexMismatch)?,
        links,
        rels,
    }))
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
