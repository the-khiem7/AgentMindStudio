//! Database half of the operation journal (AMS-D43, AMS-D7): `JournalPort` over the `operation`,
//! `operation_path`, `audit_history` and `audit_path` tables, plus the snapshot index queries the
//! engine and the Activity screen need (restore points per target, the last known-good one, the
//! total bytes the cap rule reads).
//!
//! Every state change is one `BEGIN IMMEDIATE` transaction. The transition table is enforced twice:
//! here through `OpState::can_go` and in the database by the `operation_state_guard` trigger, whose
//! table step 8 brings in line with `can_go`. Rows hold ids, states, tokens, hashes, lengths and
//! stable codes. No file content and no free text is written: codes and adapter ids are checked
//! against a closed character set before they reach a column (INV-31).

use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ams_core::ops::{
    FileFp, OpState, Operation, OperationId, PlanId, PlanKind, SnapshotId, TargetPath,
};
use ams_core::txports::{
    AdapterId, AuditPath, AuditRecord, AuditResult, ClockIds, JournalError, JournalPort,
    OperationRecord, PathProgress, PathRecord, SnapshotInfo, SourceId, TreeRecord,
};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use std::collections::HashMap;

use crate::{STEPS, StoreCode, open_and_prepare};

/// The error code of a journal call that failed in the database: the SQLite extended result code.
fn db(e: rusqlite::Error) -> JournalError {
    JournalError::Io(e.sqlite_error().map_or(5, |x| x.extended_code.get()))
}

/// A value the journal refuses to store because it is not a code or an id (`EINVAL`).
const REFUSED: JournalError = JournalError::Io(22);

// ------------------------------------------------------------------------------------- encodings

/// Ids are 64-bit numbers in the core and 16-byte blobs in the schema: eight zero bytes, then the
/// number in big-endian order.
pub fn id_bytes(n: u64) -> [u8; 16] {
    let mut b = [0u8; 16];
    b[8..].copy_from_slice(&n.to_be_bytes());
    b
}

/// The inverse of [`id_bytes`]. A blob that is not such a number is refused.
pub fn id_number(b: &[u8]) -> Result<u64, JournalError> {
    match <[u8; 16]>::try_from(b) {
        Ok(a) if a[..8].iter().all(|x| *x == 0) => {
            let mut n = [0u8; 8];
            n.copy_from_slice(&a[8..]);
            Ok(u64::from_be_bytes(n))
        }
        _ => Err(REFUSED),
    }
}

fn kind_str(k: PlanKind) -> &'static str {
    match k {
        PlanKind::Domain(Operation::AddBinding) => "add_binding",
        PlanKind::Domain(Operation::UpdateBinding) => "update_binding",
        PlanKind::Domain(Operation::DisableBinding) => "disable_binding",
        PlanKind::Domain(Operation::RemoveBinding) => "remove_binding",
        PlanKind::Domain(Operation::UninstallContent) => "uninstall_content",
        PlanKind::Domain(Operation::RemoveEverywhere) => "remove_everywhere",
        PlanKind::Domain(Operation::RestoreSnapshot) => "restore_snapshot",
        PlanKind::RawEdit => "raw_edit",
    }
}

fn kind_parse(s: &str) -> Result<PlanKind, JournalError> {
    Ok(match s {
        "add_binding" => PlanKind::Domain(Operation::AddBinding),
        "update_binding" => PlanKind::Domain(Operation::UpdateBinding),
        "disable_binding" => PlanKind::Domain(Operation::DisableBinding),
        "remove_binding" => PlanKind::Domain(Operation::RemoveBinding),
        "uninstall_content" => PlanKind::Domain(Operation::UninstallContent),
        "remove_everywhere" => PlanKind::Domain(Operation::RemoveEverywhere),
        "restore_snapshot" => PlanKind::Domain(Operation::RestoreSnapshot),
        "raw_edit" => PlanKind::RawEdit,
        _ => return Err(REFUSED),
    })
}

/// The database name of a state (the values of the `operation.state` CHECK).
pub fn state_str(s: OpState) -> &'static str {
    match s {
        OpState::Planned => "planned",
        OpState::Confirmed => "confirmed",
        OpState::Snapshotting => "snapshotting",
        OpState::Applying => "applying",
        OpState::Verifying => "verifying",
        OpState::Succeeded => "succeeded",
        OpState::Failed => "failed",
        OpState::RecoveryRequired => "recovery_required",
        OpState::Recovering => "recovering",
        OpState::Recovered => "recovered",
        OpState::PartialRecovery => "partial_recovery",
    }
}

/// Every state, in the order of the introduction.
const ALL_STATES: [OpState; 11] = [
    OpState::Planned,
    OpState::Confirmed,
    OpState::Snapshotting,
    OpState::Applying,
    OpState::Verifying,
    OpState::Succeeded,
    OpState::Failed,
    OpState::RecoveryRequired,
    OpState::Recovering,
    OpState::Recovered,
    OpState::PartialRecovery,
];

fn state_parse(s: &str) -> Result<OpState, JournalError> {
    ALL_STATES
        .iter()
        .copied()
        .find(|x| state_str(*x) == s)
        .ok_or(REFUSED)
}

fn progress_str(p: PathProgress) -> &'static str {
    match p {
        PathProgress::Pending => "pending",
        PathProgress::Snapshotted => "snapshotted",
        PathProgress::Written => "written",
        PathProgress::Verified => "verified",
        PathProgress::RolledBack => "rolled_back",
        PathProgress::RollbackFailed => "rollback_failed",
    }
}

fn progress_parse(s: &str) -> Result<PathProgress, JournalError> {
    Ok(match s {
        "pending" => PathProgress::Pending,
        "snapshotted" => PathProgress::Snapshotted,
        "written" => PathProgress::Written,
        "verified" => PathProgress::Verified,
        "rolled_back" => PathProgress::RolledBack,
        "rollback_failed" => PathProgress::RollbackFailed,
        _ => return Err(REFUSED),
    })
}

fn result_str(r: AuditResult) -> &'static str {
    match r {
        AuditResult::Succeeded => "succeeded",
        AuditResult::NoChange => "no_change",
        AuditResult::Failed => "failed",
        AuditResult::Recovered => "recovered",
        AuditResult::PartialRecovery => "partial_recovery",
    }
}

fn result_parse(s: &str) -> Result<AuditResult, JournalError> {
    Ok(match s {
        "succeeded" => AuditResult::Succeeded,
        "no_change" => AuditResult::NoChange,
        "failed" => AuditResult::Failed,
        "recovered" => AuditResult::Recovered,
        "partial_recovery" => AuditResult::PartialRecovery,
        _ => return Err(REFUSED),
    })
}

type FpCols = (Option<i64>, Option<Vec<u8>>);

fn fp_cols(f: &FileFp) -> FpCols {
    match f {
        FileFp::Absent => (None, None),
        FileFp::Present { len, sha256 } => (Some(*len as i64), Some(sha256.to_vec())),
    }
}

fn fp_from(len: Option<i64>, digest: Option<Vec<u8>>) -> Result<FileFp, JournalError> {
    match (len, digest) {
        (None, None) => Ok(FileFp::Absent),
        (Some(l), Some(d)) => Ok(FileFp::Present {
            len: u64::try_from(l).map_err(|_| REFUSED)?,
            sha256: <[u8; 32]>::try_from(d.as_slice()).map_err(|_| REFUSED)?,
        }),
        _ => Err(REFUSED),
    }
}

/// `AMS-XXX-NNN`: the only shape a stored code may have.
fn valid_code(c: &str) -> bool {
    let b = c.as_bytes();
    b.len() == 11
        && b.starts_with(b"AMS-")
        && b[4..7].iter().all(u8::is_ascii_uppercase)
        && b[7] == b'-'
        && b[8..].iter().all(u8::is_ascii_digit)
}

/// `codex@1.0`: letters, digits and `.`, `_`, `@`, `-` only.
fn valid_adapter(a: &str) -> bool {
    !a.is_empty()
        && a.len() <= 64
        && a.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'@' | b'-'))
}

fn check_code(code: Option<&str>) -> Result<(), JournalError> {
    match code {
        Some(c) if !valid_code(c) => Err(REFUSED),
        _ => Ok(()),
    }
}

// ----------------------------------------------------------------------------------------- store

/// The journal over one open database connection.
pub struct SqliteJournal {
    conn: Mutex<Connection>,
    clock: Arc<dyn ClockIds>,
    interrupted_at_open: Vec<OperationId>,
}

impl std::fmt::Debug for SqliteJournal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SqliteJournal")
            .field("interrupted_at_open", &self.interrupted_at_open)
            .finish_non_exhaustive()
    }
}

const OP_COLS: &str = "id, plan_id, kind, state, recovery_attempts, snapshot_id, reason_code, \
                       restores_id, created_at, updated_at";

type OpRow = (
    Vec<u8>,
    Vec<u8>,
    String,
    String,
    i64,
    Option<Vec<u8>>,
    Option<String>,
    Option<Vec<u8>>,
    i64,
    i64,
);

fn op_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<OpRow> {
    Ok((
        r.get(0)?,
        r.get(1)?,
        r.get(2)?,
        r.get(3)?,
        r.get(4)?,
        r.get(5)?,
        r.get(6)?,
        r.get(7)?,
        r.get(8)?,
        r.get(9)?,
    ))
}

fn op_from(row: OpRow, paths: Vec<PathRecord>) -> Result<OperationRecord, JournalError> {
    let (id, plan, kind, state, attempts, snap, code, restores, created, updated) = row;
    Ok(OperationRecord {
        id: OperationId(id_number(&id)?),
        plan: PlanId(id_number(&plan)?),
        kind: kind_parse(&kind)?,
        state: state_parse(&state)?,
        attempts: u32::try_from(attempts).map_err(|_| REFUSED)?,
        paths,
        snapshot: snap.map(|b| id_number(&b).map(SnapshotId)).transpose()?,
        code,
        restores: restores
            .map(|b| id_number(&b).map(OperationId))
            .transpose()?,
        created,
        updated,
    })
}

type PathRow = (
    Vec<u8>,
    String,
    String,
    String,
    String,
    Option<i64>,
    Option<Vec<u8>>,
    Option<i64>,
    Option<Vec<u8>>,
    String,
);

const PATH_COLS: &str = "operation_id, path_token, adapter_id, source_id, display, \
                         before_length, before_digest, after_length, after_digest, progress";

fn path_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<PathRow> {
    Ok((
        r.get(0)?,
        r.get(1)?,
        r.get(2)?,
        r.get(3)?,
        r.get(4)?,
        r.get(5)?,
        r.get(6)?,
        r.get(7)?,
        r.get(8)?,
        r.get(9)?,
    ))
}

fn path_from(row: PathRow) -> Result<PathRecord, JournalError> {
    let (_, token, adapter, source, display, bl, bd, al, ad, progress) = row;
    Ok(PathRecord {
        target: TargetPath(token),
        adapter: AdapterId(adapter),
        source: SourceId(source),
        display,
        before: fp_from(bl, bd)?,
        after: fp_from(al, ad)?,
        progress: progress_parse(&progress)?,
    })
}

fn paths_of(c: &Connection, op: &[u8]) -> Result<Vec<PathRecord>, JournalError> {
    let mut st = c
        .prepare_cached(&format!(
            "SELECT {PATH_COLS} FROM operation_path WHERE operation_id = ?1 ORDER BY idx"
        ))
        .map_err(db)?;
    let rows = st.query_map([op], path_row).map_err(db)?;
    rows.map(|r| path_from(r.map_err(db)?)).collect()
}

/// The page of the history: operations newest first.
const PAGE: &str = "SELECT id FROM operation ORDER BY created_at DESC, seq DESC LIMIT ?1 OFFSET ?2";

impl SqliteJournal {
    /// Wraps an open, prepared connection (every step applied) and classifies the operations a
    /// previous run left in a state with side effects.
    pub fn new(conn: Connection, clock: Arc<dyn ClockIds>) -> Result<Self, JournalError> {
        let mut j = Self {
            conn: Mutex::new(conn),
            clock,
            interrupted_at_open: Vec::new(),
        };
        j.interrupted_at_open = j.classify_interrupted()?;
        Ok(j)
    }

    /// Opens the database file, applies the schema steps and classifies interrupted operations.
    pub fn open(path: &Path, clock: Arc<dyn ClockIds>) -> Result<Self, StoreCode> {
        let c = open_and_prepare(path, STEPS, clock.now().saturating_mul(1000))?;
        Self::new(c, clock).map_err(|e| match e {
            JournalError::Io(n) => StoreCode::Sql(format!("journal start-up failed ({n})")),
            _ => StoreCode::Sql("journal start-up failed".into()),
        })
    }

    /// The operations this open moved from an interrupted state to `RecoveryRequired`.
    pub fn interrupted_at_open(&self) -> &[OperationId] {
        &self.interrupted_at_open
    }

    /// Runs `f` on the shared connection, for the callers that own other tables of the same
    /// database (the snapshot index of the platform snapshot store, maintenance, tests).
    pub fn with_connection<T>(&self, f: impl FnOnce(&mut Connection) -> T) -> T {
        f(&mut self.conn())
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Runs `f` in one `BEGIN IMMEDIATE` transaction and commits when it returns `Ok`.
    fn tx<T>(
        &self,
        f: impl FnOnce(&Transaction<'_>) -> Result<T, JournalError>,
    ) -> Result<T, JournalError> {
        let mut g = self.conn();
        let tx = g
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db)?;
        let v = f(&tx)?;
        tx.commit().map_err(db)?;
        Ok(v)
    }

    // ------------------------------------------------------------------------------ history

    /// One page of the history, newest first: the operation with its paths and its latest audit.
    pub fn history_page(
        &self,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<(OperationRecord, Option<AuditRecord>)>, JournalError> {
        let c = self.conn();
        let (limit, offset) = (
            i64::try_from(limit).unwrap_or(i64::MAX),
            i64::try_from(offset).unwrap_or(i64::MAX),
        );
        let mut by_op: HashMap<Vec<u8>, Vec<PathRecord>> = HashMap::new();
        {
            let mut st = c
                .prepare(&format!(
                    "SELECT {PATH_COLS} FROM operation_path
                     WHERE operation_id IN ({PAGE}) ORDER BY operation_id, idx"
                ))
                .map_err(db)?;
            for r in st.query_map([limit, offset], path_row).map_err(db)? {
                let row = r.map_err(db)?;
                let key = row.0.clone();
                by_op.entry(key).or_default().push(path_from(row)?);
            }
        }
        let audits = audits_of_page(&c, limit, offset)?;
        let mut st = c
            .prepare(&format!(
                "SELECT {OP_COLS} FROM operation ORDER BY created_at DESC, seq DESC LIMIT ?1 OFFSET ?2"
            ))
            .map_err(db)?;
        let mut out = Vec::new();
        for r in st.query_map([limit, offset], op_row).map_err(db)? {
            let row = r.map_err(db)?;
            let paths = by_op.remove(&row.0).unwrap_or_default();
            let id = row.0.clone();
            let rec = op_from(row, paths)?;
            let audit = audits.get(&id).cloned();
            out.push((rec, audit));
        }
        Ok(out)
    }

    /// Number of operations in the journal.
    pub fn operation_count(&self) -> Result<u64, JournalError> {
        let n: i64 = self
            .conn()
            .query_row("SELECT count(*) FROM operation", [], |r| r.get(0))
            .map_err(db)?;
        u64::try_from(n).map_err(|_| REFUSED)
    }

    // ----------------------------------------------------------------------------- snapshots

    /// Indexes a verified snapshot of `operation` and its entries in one transaction. The creation
    /// time is the injected clock, in seconds, like every other time in the journal.
    pub fn record_snapshot(
        &self,
        operation: OperationId,
        snapshot: SnapshotId,
        entries: &[ams_core::snapshot::Entry],
    ) -> Result<(), JournalError> {
        let now = self.clock.now();
        let mut g = self.conn();
        crate::snapshot::record(
            &mut g,
            id_bytes(operation.0),
            id_bytes(snapshot.0),
            entries,
            now,
        )
        .map_err(db)
    }

    /// Indexes a verified snapshot of one skill folder: one row per file (and per recorded link)
    /// and the tree row with the fingerprint, in one transaction.
    pub fn record_snapshot_tree(
        &self,
        operation: OperationId,
        snapshot: SnapshotId,
        entries: &[ams_core::snapshot::Entry],
        tree: &ams_core::folderports::TreeSnapshotInfo,
    ) -> Result<(), JournalError> {
        let now = self.clock.now();
        let mut g = self.conn();
        crate::snapshot::record_tree(
            &mut g,
            id_bytes(operation.0),
            id_bytes(snapshot.0),
            entries,
            now,
            tree,
        )
        .map_err(db)
    }

    /// The tree facts of an indexed snapshot; `None` for a snapshot of single files.
    pub fn snapshot_tree(
        &self,
        snapshot: SnapshotId,
    ) -> Result<Option<ams_core::folderports::TreeSnapshotInfo>, JournalError> {
        crate::snapshot::read_tree(&self.conn(), id_bytes(snapshot.0)).map_err(|e| match e {
            ams_core::snapshot::SnapErr::Io(_) => JournalError::Io(5),
            _ => REFUSED,
        })
    }

    fn snapshots_where(
        &self,
        filter: &str,
        arg: &[&dyn rusqlite::ToSql],
    ) -> Result<Vec<SnapshotInfo>, JournalError> {
        let c = self.conn();
        let mut st = c
            .prepare(&format!(
                "SELECT s.id, s.operation_id, s.created_at, s.known_good,
                        coalesce((SELECT sum(byte_length) FROM snapshot_entry e
                                  WHERE e.snapshot_id = s.id), 0)
                 FROM snapshot s {filter}"
            ))
            .map_err(db)?;
        let rows: Vec<SnapRow> = st
            .query_map(arg, |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })
            .map_err(db)?
            .collect::<Result<_, _>>()
            .map_err(db)?;
        let mut targets = c
            .prepare_cached(
                "SELECT target_token FROM snapshot_entry WHERE snapshot_id = ?1 ORDER BY ordinal",
            )
            .map_err(db)?;
        let mut out = Vec::with_capacity(rows.len());
        for (id, op, created, good, bytes) in rows {
            let t: Vec<TargetPath> = targets
                .query_map([&id], |r| r.get::<_, String>(0))
                .map_err(db)?
                .map(|x| x.map(TargetPath))
                .collect::<Result<_, _>>()
                .map_err(db)?;
            out.push(SnapshotInfo {
                id: SnapshotId(id_number(&id)?),
                operation: OperationId(id_number(&op)?),
                created,
                targets: t,
                bytes: u64::try_from(bytes).map_err(|_| REFUSED)?,
                known_good: good == 1,
            });
        }
        Ok(out)
    }

    /// Every indexed snapshot, newest first. `created` is the value `snapshot::record` was given.
    pub fn list_snapshots(&self) -> Result<Vec<SnapshotInfo>, JournalError> {
        self.snapshots_where("ORDER BY s.created_at DESC, s.seq DESC", &[])
    }

    /// The snapshots that hold `target`, newest first.
    pub fn snapshots_for_target(
        &self,
        target: &TargetPath,
    ) -> Result<Vec<SnapshotInfo>, JournalError> {
        self.snapshots_where(
            "WHERE s.id IN (SELECT snapshot_id FROM snapshot_entry WHERE target_token = ?1)
             ORDER BY s.created_at DESC, s.seq DESC",
            &[&target.0],
        )
    }

    /// The newest snapshot of `target` that is marked known good: the restore point of last resort.
    pub fn last_known_good(
        &self,
        target: &TargetPath,
    ) -> Result<Option<SnapshotInfo>, JournalError> {
        Ok(self
            .snapshots_where(
                "WHERE s.known_good = 1
                   AND s.id IN (SELECT snapshot_id FROM snapshot_entry WHERE target_token = ?1)
                 ORDER BY s.created_at DESC, s.seq DESC LIMIT 1",
                &[&target.0],
            )?
            .into_iter()
            .next())
    }

    /// Marks a snapshot known good, after its operation was verified (AMS-D30).
    pub fn mark_known_good(&self, id: SnapshotId) -> Result<(), JournalError> {
        self.tx(|tx| {
            let n = tx
                .execute(
                    "UPDATE snapshot SET known_good = 1 WHERE id = ?1",
                    [&id_bytes(id.0)[..]],
                )
                .map_err(db)?;
            if n == 0 {
                Err(JournalError::Unknown)
            } else {
                Ok(())
            }
        })
    }

    /// Total bytes of every snapshot copy the index lists: the number the 5 GiB cap compares with.
    pub fn total_snapshot_bytes(&self) -> Result<u64, JournalError> {
        let n: i64 = self
            .conn()
            .query_row(
                "SELECT coalesce(sum(byte_length), 0) FROM snapshot_entry",
                [],
                |r| r.get(0),
            )
            .map_err(db)?;
        u64::try_from(n).map_err(|_| REFUSED)
    }
}

type SnapRow = (Vec<u8>, Vec<u8>, i64, i64, i64);

type AuditRow = (
    i64,
    Vec<u8>,
    Vec<u8>,
    String,
    String,
    Option<Vec<u8>>,
    Option<Vec<u8>>,
    String,
    String,
    i64,
);

/// The latest audit record of each operation on a history page, keyed by operation id bytes.
fn audits_of_page(
    c: &Connection,
    limit: i64,
    offset: i64,
) -> Result<HashMap<Vec<u8>, AuditRecord>, JournalError> {
    let latest = format!(
        "SELECT max(seq) FROM audit_history WHERE operation_id IN ({PAGE}) GROUP BY operation_id"
    );
    let mut st = c
        .prepare(&format!(
            "SELECT seq, operation_id, plan_id, kind, adapters, snapshot_id, restores_id,
                    result, codes, recorded_at
             FROM audit_history WHERE seq IN ({latest})"
        ))
        .map_err(db)?;
    let rows: Vec<AuditRow> = st
        .query_map([limit, offset], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
                r.get(7)?,
                r.get(8)?,
                r.get(9)?,
            ))
        })
        .map_err(db)?
        .collect::<Result<_, _>>()
        .map_err(db)?;
    let mut paths: HashMap<i64, Vec<AuditPath>> = HashMap::new();
    {
        let mut ps = c
            .prepare(&format!(
                "SELECT audit_seq, path_token, before_length, before_digest, after_length, after_digest
                 FROM audit_path WHERE audit_seq IN ({latest}) ORDER BY audit_seq, idx"
            ))
            .map_err(db)?;
        let it = ps
            .query_map([limit, offset], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<i64>>(2)?,
                    r.get::<_, Option<Vec<u8>>>(3)?,
                    r.get::<_, Option<i64>>(4)?,
                    r.get::<_, Option<Vec<u8>>>(5)?,
                ))
            })
            .map_err(db)?;
        for r in it {
            let (seq, token, bl, bd, al, ad) = r.map_err(db)?;
            paths.entry(seq).or_default().push(AuditPath {
                target: TargetPath(token),
                before: fp_from(bl, bd)?,
                after: fp_from(al, ad)?,
            });
        }
    }
    let mut out = HashMap::new();
    for (seq, op, plan, kind, adapters, snap, restores, result, codes, at) in rows {
        let rec = AuditRecord {
            operation: OperationId(id_number(&op)?),
            plan: PlanId(id_number(&plan)?),
            kind: kind_parse(&kind)?,
            adapters: split(&adapters),
            paths: paths.remove(&seq).unwrap_or_default(),
            snapshot: snap.map(|b| id_number(&b).map(SnapshotId)).transpose()?,
            result: result_parse(&result)?,
            codes: split(&codes),
            restores: restores
                .map(|b| id_number(&b).map(OperationId))
                .transpose()?,
            at,
        };
        out.insert(op, rec);
    }
    Ok(out)
}

fn split(s: &str) -> Vec<String> {
    s.split(',')
        .filter(|x| !x.is_empty())
        .map(str::to_owned)
        .collect()
}

fn insert_paths(
    tx: &Transaction<'_>,
    op: &[u8; 16],
    paths: &[PathRecord],
) -> Result<(), JournalError> {
    for (i, p) in paths.iter().enumerate() {
        if !valid_adapter(&p.adapter.0) {
            return Err(REFUSED);
        }
        let (bl, bd) = fp_cols(&p.before);
        let (al, ad) = fp_cols(&p.after);
        tx.execute(
            "INSERT INTO operation_path
               (operation_id, idx, path_token, adapter_id, source_id, display,
                before_length, before_digest, after_length, after_digest, progress)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            params![
                &op[..],
                i as i64,
                p.target.0,
                p.adapter.0,
                p.source.0,
                p.display,
                bl,
                bd,
                al,
                ad,
                progress_str(p.progress)
            ],
        )
        .map_err(db)?;
    }
    Ok(())
}

impl JournalPort for SqliteJournal {
    fn begin(&self, record: OperationRecord) -> Result<(), JournalError> {
        check_code(record.code.as_deref())?;
        self.tx(|tx| {
            let id = id_bytes(record.id.0);
            tx.execute(
                "INSERT INTO operation
                   (id, plan_id, state, reason_code, recovery_attempts, created_at, updated_at,
                    kind, snapshot_id, restores_id)
                 VALUES (?1,?2,'planned',?3,?4,?5,?6,?7,?8,?9)",
                params![
                    &id[..],
                    &id_bytes(record.plan.0)[..],
                    record.code,
                    record.attempts,
                    record.created,
                    record.updated,
                    kind_str(record.kind),
                    record.snapshot.map(|s| id_bytes(s.0).to_vec()),
                    record.restores.map(|o| id_bytes(o.0).to_vec()),
                ],
            )
            .map_err(db)?;
            insert_paths(tx, &id, &record.paths)
        })
    }

    fn transition(
        &self,
        op: OperationId,
        to: OpState,
        code: Option<&str>,
    ) -> Result<(), JournalError> {
        check_code(code)?;
        let now = self.clock.now();
        self.tx(|tx| {
            let id = id_bytes(op.0);
            let cur: Option<String> = tx
                .query_row(
                    "SELECT state FROM operation WHERE id = ?1",
                    [&id[..]],
                    |r| r.get(0),
                )
                .optional()
                .map_err(db)?;
            let from = state_parse(&cur.ok_or(JournalError::Unknown)?)?;
            if !from.can_go(to) {
                return Err(JournalError::IllegalTransition { from, to });
            }
            tx.execute(
                "UPDATE operation
                 SET state = ?2, reason_code = coalesce(?3, reason_code),
                     recovery_attempts = recovery_attempts + ?4, updated_at = ?5
                 WHERE id = ?1",
                params![
                    &id[..],
                    state_str(to),
                    code,
                    i64::from(to == OpState::Recovering),
                    now
                ],
            )
            .map_err(db)?;
            Ok(())
        })
    }

    fn set_snapshot(&self, op: OperationId, snapshot: SnapshotId) -> Result<(), JournalError> {
        let now = self.clock.now();
        self.tx(|tx| {
            let n = tx
                .execute(
                    "UPDATE operation SET snapshot_id = ?2, updated_at = ?3 WHERE id = ?1",
                    params![&id_bytes(op.0)[..], &id_bytes(snapshot.0)[..], now],
                )
                .map_err(db)?;
            if n == 0 {
                Err(JournalError::Unknown)
            } else {
                Ok(())
            }
        })
    }

    fn set_after(&self, op: OperationId, index: usize, after: FileFp) -> Result<(), JournalError> {
        let (l, d) = fp_cols(&after);
        self.tx(|tx| {
            let n = tx
                .execute(
                    "UPDATE operation_path SET after_length = ?3, after_digest = ?4
                     WHERE operation_id = ?1 AND idx = ?2",
                    params![&id_bytes(op.0)[..], index as i64, l, d],
                )
                .map_err(db)?;
            if n == 0 {
                Err(JournalError::Unknown)
            } else {
                Ok(())
            }
        })
    }

    fn set_progress(
        &self,
        op: OperationId,
        index: usize,
        progress: PathProgress,
    ) -> Result<(), JournalError> {
        self.tx(|tx| {
            let n = tx
                .execute(
                    "UPDATE operation_path SET progress = ?3 WHERE operation_id = ?1 AND idx = ?2",
                    params![&id_bytes(op.0)[..], index as i64, progress_str(progress)],
                )
                .map_err(db)?;
            if n == 0 {
                Err(JournalError::Unknown)
            } else {
                Ok(())
            }
        })
    }

    fn set_tree(&self, op: OperationId, tree: TreeRecord) -> Result<(), JournalError> {
        if !valid_adapter(&tree.adapter.0) {
            return Err(REFUSED);
        }
        self.tx(|tx| {
            tx.execute(
                "INSERT INTO operation_tree
                   (operation_id, folder_path, folder_name, adapter_id, source_id,
                    before_digest, after_digest, before_files, after_files)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)
                 ON CONFLICT(operation_id) DO UPDATE SET
                   folder_path = excluded.folder_path, folder_name = excluded.folder_name,
                   adapter_id = excluded.adapter_id, source_id = excluded.source_id,
                   before_digest = excluded.before_digest, after_digest = excluded.after_digest,
                   before_files = excluded.before_files, after_files = excluded.after_files",
                params![
                    &id_bytes(op.0)[..],
                    tree.folder.0,
                    tree.name,
                    tree.adapter.0,
                    tree.source.0,
                    tree.before.map(|d| d.to_vec()),
                    tree.after.map(|d| d.to_vec()),
                    tree.before_files as i64,
                    tree.after_files as i64,
                ],
            )
            .map_err(db)?;
            Ok(())
        })
    }

    fn tree(&self, op: OperationId) -> Result<Option<TreeRecord>, JournalError> {
        let c = self.conn();
        type Row = (
            String,
            String,
            String,
            String,
            Option<Vec<u8>>,
            Option<Vec<u8>>,
            i64,
            i64,
        );
        let row: Option<Row> = c
            .query_row(
                "SELECT folder_path, folder_name, adapter_id, source_id, before_digest,
                        after_digest, before_files, after_files
                 FROM operation_tree WHERE operation_id = ?1",
                [&id_bytes(op.0)[..]],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                    ))
                },
            )
            .optional()
            .map_err(db)?;
        let digest = |d: Option<Vec<u8>>| -> Result<Option<[u8; 32]>, JournalError> {
            d.map(|b| <[u8; 32]>::try_from(b.as_slice()).map_err(|_| REFUSED))
                .transpose()
        };
        row.map(|(folder, name, adapter, source, b, a, bf, af)| {
            Ok(TreeRecord {
                folder: TargetPath(folder),
                name,
                adapter: AdapterId(adapter),
                source: SourceId(source),
                before: digest(b)?,
                after: digest(a)?,
                before_files: u64::try_from(bf).map_err(|_| REFUSED)?,
                after_files: u64::try_from(af).map_err(|_| REFUSED)?,
            })
        })
        .transpose()
    }

    /// One statement for every path of the operation: a folder operation has one row per file.
    fn set_progress_all(
        &self,
        op: OperationId,
        progress: PathProgress,
    ) -> Result<(), JournalError> {
        self.tx(|tx| {
            tx.execute(
                "UPDATE operation_path SET progress = ?2 WHERE operation_id = ?1",
                params![&id_bytes(op.0)[..], progress_str(progress)],
            )
            .map_err(db)?;
            Ok(())
        })
    }

    fn load(&self, op: OperationId) -> Result<OperationRecord, JournalError> {
        let c = self.conn();
        let id = id_bytes(op.0);
        let row = c
            .query_row(
                &format!("SELECT {OP_COLS} FROM operation WHERE id = ?1"),
                [&id[..]],
                op_row,
            )
            .optional()
            .map_err(db)?
            .ok_or(JournalError::Unknown)?;
        op_from(row, paths_of(&c, &id)?)
    }

    fn open_operations(&self) -> Result<Vec<OperationRecord>, JournalError> {
        let c = self.conn();
        let mut st = c
            .prepare(&format!(
                "SELECT {OP_COLS} FROM operation
                 WHERE state NOT IN ('succeeded','failed','recovered','partial_recovery')
                 ORDER BY seq"
            ))
            .map_err(db)?;
        let rows: Vec<OpRow> = st
            .query_map([], op_row)
            .map_err(db)?
            .collect::<Result<_, _>>()
            .map_err(db)?;
        rows.into_iter()
            .map(|row| {
                let paths = paths_of(&c, &row.0)?;
                op_from(row, paths)
            })
            .collect()
    }

    fn audit(&self, record: AuditRecord) -> Result<(), JournalError> {
        if record.codes.iter().any(|c| !valid_code(c))
            || !record.adapters.iter().all(|a| valid_adapter(a))
        {
            return Err(REFUSED);
        }
        self.tx(|tx| {
            tx.execute(
                "INSERT INTO audit_history
                   (operation_id, plan_id, kind, adapters, snapshot_id, restores_id, result,
                    codes, recorded_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                params![
                    &id_bytes(record.operation.0)[..],
                    &id_bytes(record.plan.0)[..],
                    kind_str(record.kind),
                    record.adapters.join(","),
                    record.snapshot.map(|s| id_bytes(s.0).to_vec()),
                    record.restores.map(|o| id_bytes(o.0).to_vec()),
                    result_str(record.result),
                    record.codes.join(","),
                    record.at,
                ],
            )
            .map_err(db)?;
            let seq = tx.last_insert_rowid();
            for (i, p) in record.paths.iter().enumerate() {
                let (bl, bd) = fp_cols(&p.before);
                let (al, ad) = fp_cols(&p.after);
                tx.execute(
                    "INSERT INTO audit_path
                       (audit_seq, idx, path_token, before_length, before_digest,
                        after_length, after_digest)
                     VALUES (?1,?2,?3,?4,?5,?6,?7)",
                    params![seq, i as i64, p.target.0, bl, bd, al, ad],
                )
                .map_err(db)?;
            }
            Ok(())
        })
    }

    fn history(&self) -> Result<Vec<(OperationRecord, Option<AuditRecord>)>, JournalError> {
        self.history_page(usize::MAX, 0)
    }

    /// One transaction: every operation found in snapshotting, applying, verifying or recovering
    /// becomes `RecoveryRequired` with `AMS-ENG-016`. `Planned` and `Confirmed` are left alone.
    fn classify_interrupted(&self) -> Result<Vec<OperationId>, JournalError> {
        let now = self.clock.now();
        self.tx(|tx| {
            let ids: Vec<Vec<u8>> = {
                let mut st = tx
                    .prepare(
                        "SELECT id FROM operation
                         WHERE state IN ('snapshotting','applying','verifying','recovering')
                         ORDER BY seq",
                    )
                    .map_err(db)?;
                st.query_map([], |r| r.get(0))
                    .map_err(db)?
                    .collect::<Result<_, _>>()
                    .map_err(db)?
            };
            let mut out = Vec::with_capacity(ids.len());
            for id in ids {
                tx.execute(
                    "UPDATE operation SET state = 'recovery_required', reason_code = 'AMS-ENG-016',
                         updated_at = ?2 WHERE id = ?1",
                    params![&id[..], now],
                )
                .map_err(db)?;
                out.push(OperationId(id_number(&id)?));
            }
            Ok(out)
        })
    }
}
