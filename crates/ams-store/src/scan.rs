//! Scan run repository: records a scan and everything it observed in one transaction, reads the
//! latest observation set, lists runs and diagnostics, and prunes old runs (AMS-D30, AMS-D43).
//!
//! An observation is information, not a second live configuration: rows hold fingerprints, states
//! and names, never source bytes or values (INV-11, INV-31). A run is written once and never
//! updated; its rows are deleted only by [`prune_scan_runs`].

use std::collections::BTreeMap;

use rusqlite::{Connection, OptionalExtension, Row, TransactionBehavior};

use crate::observation::{
    ArtefactKind, ClientRecord, Confidence, DetectionState, DiagnosticRecord, Format, Id,
    ItemRecord, ObservationError, ParseState, ReadState, RunState, ScanRecord, ScanRunSummary,
    Scope, SourceRecord, validate,
};

const DAY_MS: i64 = 86_400_000;

/// Retention of scan runs: the rule of AMS-D30 applied to runs.
///
/// A run is kept when it started within `keep_days`, or is among the newest `keep_last` runs, or
/// is the newest completed run (the last known-good observation set is never removed).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Retention {
    /// Every run younger than this many days is kept.
    pub keep_days: u32,
    /// At least this many of the newest runs are kept.
    pub keep_last: u32,
}

impl Retention {
    /// 30 days and at least the last 20 (AMS-D30).
    pub const DEFAULT: Retention = Retention {
        keep_days: 30,
        keep_last: 20,
    };
}

/// What [`prune_scan_runs`] removed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PruneReport {
    /// Scan runs deleted.
    pub runs: u64,
    /// Sources deleted with them.
    pub sources: u64,
    /// Observed items deleted with them.
    pub items: u64,
}

fn blob<const N: usize>(v: Vec<u8>) -> Result<[u8; N], ObservationError> {
    v.try_into().map_err(|_| ObservationError::Corrupt)
}

fn parsed<T>(v: Option<T>) -> Result<T, ObservationError> {
    v.ok_or(ObservationError::Corrupt)
}

fn rows_u64(n: usize) -> u64 {
    u64::try_from(n).unwrap_or(0)
}

fn count(n: i64) -> u64 {
    u64::try_from(n).unwrap_or(0)
}

/// Records a scan run with its clients, sources, items, aliases and diagnostics in one
/// `BEGIN IMMEDIATE` transaction. Fields are validated first; a conflict or a database failure
/// rolls the whole run back, so a run is either fully stored or absent.
pub fn record_scan_run(c: &mut Connection, r: &ScanRecord) -> Result<(), ObservationError> {
    validate(r)?;
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute(
        "INSERT INTO scan_run (id, state, reason_code, started_at, finished_at)
         VALUES (?1,?2,?3,?4,?5)",
        (
            &r.id[..],
            r.state.as_str(),
            &r.reason_code,
            r.started_at,
            r.finished_at,
        ),
    )?;
    {
        let mut client = tx.prepare_cached(
            "INSERT INTO detected_client (scan_run_id, surface_id, version, detection_state)
             VALUES (?1,?2,?3,?4)",
        )?;
        for cl in &r.clients {
            client.execute((&r.id[..], &cl.surface_id, &cl.version, cl.state.as_str()))?;
        }
        let mut source = tx.prepare_cached(
            "INSERT INTO source (scan_run_id, source_key, surface_id, path_token, scope, ownership,
               format, confidence, read_state, parse_state, byte_length, algo, fingerprint,
               adapter_version)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
        )?;
        let mut item = tx.prepare_cached(
            "INSERT INTO observed_item (source_seq, artefact_kind, identity, fingerprint)
             VALUES (?1,?2,?3,?4)",
        )?;
        let mut alias =
            tx.prepare_cached("INSERT INTO observed_item_alias (item_seq, alias) VALUES (?1,?2)")?;
        let mut diag = tx.prepare_cached(
            "INSERT INTO source_diagnostic (source_seq, code, line, column_no) VALUES (?1,?2,?3,?4)",
        )?;
        for s in &r.sources {
            source.execute((
                &r.id[..],
                &s.key,
                &s.surface_id,
                &s.path_token,
                s.scope.as_str(),
                &s.ownership,
                s.format.as_str(),
                s.confidence.as_str(),
                s.read_state.as_str(),
                s.parse_state.as_str(),
                s.byte_length.and_then(|n| i64::try_from(n).ok()),
                s.fingerprint.as_ref().map(|_| "sha256"),
                s.fingerprint.as_ref().map(|f| &f[..]),
                &s.adapter_version,
            ))?;
            let source_seq = tx.last_insert_rowid();
            for i in &s.items {
                item.execute((source_seq, i.kind.as_str(), &i.identity, &i.fingerprint[..]))?;
                let item_seq = tx.last_insert_rowid();
                for a in &i.aliases {
                    alias.execute((item_seq, a))?;
                }
            }
            for d in &s.diagnostics {
                diag.execute((source_seq, &d.code, d.line, d.column))?;
            }
        }
    }
    tx.commit()?;
    Ok(())
}

type RunHead = (Vec<u8>, String, Option<String>, i64, i64);

fn run_row(row: &Row<'_>) -> rusqlite::Result<RunHead> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
    ))
}

/// Reads one run with everything it observed. Clients come ordered by surface, sources, items and
/// diagnostics in write order, aliases sorted.
pub fn read_scan_run(c: &Connection, id: Id) -> Result<Option<ScanRecord>, ObservationError> {
    let head = c
        .query_row(
            "SELECT id, state, reason_code, started_at, finished_at FROM scan_run WHERE id = ?1",
            [&id[..]],
            run_row,
        )
        .optional()?;
    let Some((rid, state, reason_code, started_at, finished_at)) = head else {
        return Ok(None);
    };
    let mut rec = ScanRecord {
        id: blob(rid)?,
        state: parsed(RunState::parse(&state))?,
        reason_code,
        started_at,
        finished_at,
        clients: Vec::new(),
        sources: Vec::new(),
    };
    let mut st = c.prepare_cached(
        "SELECT surface_id, version, detection_state FROM detected_client
         WHERE scan_run_id = ?1 ORDER BY surface_id",
    )?;
    let rows = st.query_map([&id[..]], |r| {
        Ok((r.get::<_, String>(0)?, r.get(1)?, r.get::<_, String>(2)?))
    })?;
    for row in rows {
        let (surface_id, version, ds) = row?;
        rec.clients.push(ClientRecord {
            surface_id,
            version,
            state: parsed(DetectionState::parse(&ds))?,
        });
    }
    let mut by_seq: BTreeMap<i64, usize> = BTreeMap::new();
    let mut st = c.prepare_cached(
        "SELECT seq, source_key, surface_id, path_token, scope, ownership, format, confidence,
                read_state, parse_state, byte_length, fingerprint, adapter_version
         FROM source WHERE scan_run_id = ?1 ORDER BY seq",
    )?;
    let rows = st.query_map([&id[..]], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            [
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, String>(7)?,
                r.get::<_, String>(8)?,
                r.get::<_, String>(9)?,
            ],
            r.get::<_, Option<i64>>(10)?,
            r.get::<_, Option<Vec<u8>>>(11)?,
            r.get::<_, Option<String>>(12)?,
        ))
    })?;
    for row in rows {
        let (seq, key, surface_id, path_token, e, len, fp, adapter_version) = row?;
        by_seq.insert(seq, rec.sources.len());
        rec.sources.push(SourceRecord {
            key,
            surface_id,
            path_token,
            scope: parsed(Scope::parse(&e[0]))?,
            ownership: e[1].clone(),
            format: parsed(Format::parse(&e[2]))?,
            confidence: parsed(Confidence::parse(&e[3]))?,
            read_state: parsed(ReadState::parse(&e[4]))?,
            parse_state: parsed(ParseState::parse(&e[5]))?,
            byte_length: len.map(count),
            fingerprint: fp.map(blob::<32>).transpose()?,
            adapter_version,
            items: Vec::new(),
            diagnostics: Vec::new(),
        });
    }
    let mut item_at: BTreeMap<i64, (usize, usize)> = BTreeMap::new();
    let mut st = c.prepare_cached(
        "SELECT i.seq, i.source_seq, i.artefact_kind, i.identity, i.fingerprint
         FROM observed_item i JOIN source s ON s.seq = i.source_seq
         WHERE s.scan_run_id = ?1 ORDER BY i.seq",
    )?;
    let rows = st.query_map([&id[..]], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, Vec<u8>>(4)?,
        ))
    })?;
    for row in rows {
        let (seq, source_seq, kind, identity, fp) = row?;
        let si = *parsed(by_seq.get(&source_seq))?;
        let items = &mut rec.sources[si].items;
        item_at.insert(seq, (si, items.len()));
        items.push(ItemRecord {
            kind: parsed(ArtefactKind::parse(&kind))?,
            identity,
            fingerprint: blob(fp)?,
            aliases: Vec::new(),
        });
    }
    let mut st = c.prepare_cached(
        "SELECT a.item_seq, a.alias
         FROM observed_item_alias a
         JOIN observed_item i ON i.seq = a.item_seq
         JOIN source s ON s.seq = i.source_seq
         WHERE s.scan_run_id = ?1 ORDER BY a.item_seq, a.alias",
    )?;
    let rows = st.query_map([&id[..]], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
    })?;
    for row in rows {
        let (item_seq, alias) = row?;
        let (si, ii) = *parsed(item_at.get(&item_seq))?;
        rec.sources[si].items[ii].aliases.push(alias);
    }
    let mut st = c.prepare_cached(
        "SELECT d.source_seq, d.code, d.line, d.column_no
         FROM source_diagnostic d JOIN source s ON s.seq = d.source_seq
         WHERE s.scan_run_id = ?1 ORDER BY d.seq",
    )?;
    let rows = st.query_map([&id[..]], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, Option<u32>>(2)?,
            r.get::<_, Option<u32>>(3)?,
        ))
    })?;
    for row in rows {
        let (source_seq, code, line, column) = row?;
        let si = *parsed(by_seq.get(&source_seq))?;
        rec.sources[si]
            .diagnostics
            .push(DiagnosticRecord { code, line, column });
    }
    Ok(Some(rec))
}

/// The latest observation set: the newest run that completed. Partial runs (cancelled or failed)
/// are listed by [`list_scan_runs`] and never returned here.
pub fn latest_observation_set(c: &Connection) -> Result<Option<ScanRecord>, ObservationError> {
    let id: Option<Vec<u8>> = c
        .query_row(
            "SELECT id FROM scan_run WHERE state = 'completed' ORDER BY seq DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()?;
    match id {
        Some(v) => read_scan_run(c, blob(v)?),
        None => Ok(None),
    }
}

/// The diagnostics of one source of one run, in write order. An unknown run or source gives an
/// empty list.
pub fn list_diagnostics(
    c: &Connection,
    run_id: Id,
    source_key: &str,
) -> Result<Vec<DiagnosticRecord>, ObservationError> {
    let mut st = c.prepare_cached(
        "SELECT d.code, d.line, d.column_no
         FROM source_diagnostic d JOIN source s ON s.seq = d.source_seq
         WHERE s.scan_run_id = ?1 AND s.source_key = ?2 ORDER BY d.seq",
    )?;
    let rows = st.query_map((&run_id[..], source_key), |r| {
        Ok(DiagnosticRecord {
            code: r.get(0)?,
            line: r.get(1)?,
            column: r.get(2)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// The newest `limit` runs, newest first, with row counts.
pub fn list_scan_runs(c: &Connection, limit: u32) -> Result<Vec<ScanRunSummary>, ObservationError> {
    let mut st = c.prepare_cached(
        "SELECT r.id, r.state, r.reason_code, r.started_at, r.finished_at,
           (SELECT count(*) FROM detected_client d WHERE d.scan_run_id = r.id),
           (SELECT count(*) FROM source s WHERE s.scan_run_id = r.id),
           (SELECT count(*) FROM observed_item i JOIN source s ON s.seq = i.source_seq
              WHERE s.scan_run_id = r.id)
         FROM scan_run r ORDER BY r.seq DESC LIMIT ?1",
    )?;
    let rows = st.query_map([limit], |r| {
        Ok((
            r.get::<_, Vec<u8>>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, Option<String>>(2)?,
            r.get::<_, i64>(3)?,
            r.get::<_, i64>(4)?,
            r.get::<_, i64>(5)?,
            r.get::<_, i64>(6)?,
            r.get::<_, i64>(7)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (id, state, reason_code, started_at, finished_at, clients, sources, items) = row?;
        out.push(ScanRunSummary {
            id: blob(id)?,
            state: parsed(RunState::parse(&state))?,
            reason_code,
            started_at,
            finished_at,
            clients: count(clients),
            sources: count(sources),
            items: count(items),
        });
    }
    Ok(out)
}

/// Deletes the runs outside the retention rule, children first, in one transaction. `now_ms` is
/// passed in (no clock read here).
pub fn prune_scan_runs(
    c: &mut Connection,
    now_ms: i64,
    keep: Retention,
) -> Result<PruneReport, ObservationError> {
    let cutoff = now_ms.saturating_sub(i64::from(keep.keep_days).saturating_mul(DAY_MS));
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let doomed: Vec<Vec<u8>> = {
        let mut st = tx.prepare(
            "SELECT id FROM scan_run
             WHERE started_at < ?1
               AND seq NOT IN (SELECT seq FROM scan_run ORDER BY seq DESC LIMIT ?2)
               AND seq IS NOT (SELECT max(seq) FROM scan_run WHERE state = 'completed')",
        )?;
        let rows = st.query_map((cutoff, keep.keep_last), |r| r.get(0))?;
        rows.collect::<Result<_, _>>()?
    };
    let mut report = PruneReport::default();
    for id in &doomed {
        tx.execute(
            "DELETE FROM source_diagnostic WHERE source_seq IN
               (SELECT seq FROM source WHERE scan_run_id = ?1)",
            [id],
        )?;
        tx.execute(
            "DELETE FROM observed_item_alias WHERE item_seq IN
               (SELECT i.seq FROM observed_item i JOIN source s ON s.seq = i.source_seq
                WHERE s.scan_run_id = ?1)",
            [id],
        )?;
        report.items += rows_u64(tx.execute(
            "DELETE FROM observed_item WHERE source_seq IN (SELECT seq FROM source WHERE scan_run_id = ?1)",
            [id],
        )?);
        report.sources += rows_u64(tx.execute("DELETE FROM source WHERE scan_run_id = ?1", [id])?);
        tx.execute("DELETE FROM detected_client WHERE scan_run_id = ?1", [id])?;
        tx.execute("DELETE FROM scan_run WHERE id = ?1", [id])?;
        report.runs += 1;
    }
    tx.commit()?;
    Ok(report)
}
