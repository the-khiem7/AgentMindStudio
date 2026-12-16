# Metadata store: entity-relationship diagram of the first schema steps (SPK-4)

Status: drafted on 2026-12-16 from the step files `spikes/platform-store/crates/metadata-store/steps/0001_core.sql`, `0002_note_count.sql` and `0003_content_reference.sql` (the proof crate of SPK-4; SQLite 3.55.0 through `rusqlite` 0.44.0). This file is folded into the baseline pack later (GT-05 limitation: the diagram of the first schema step). It adds one recommended column that is not yet in the step files: `snapshot_entry.ordinal` (AMS-D54).

## Diagram

Notation: `PK` primary key, `FK` foreign key, `UK` unique. Solid lines are foreign keys (all `ON DELETE RESTRICT`). The dotted line is a trigger-enforced rule with no foreign key. Every table is `STRICT`.

```mermaid
erDiagram
    ams_schema_steps {
        INTEGER step PK "step number"
        TEXT name
        TEXT algo "CHECK = sha256"
        BLOB checksum "CHECK length 32, SHA-256 of the step text with LF line endings"
        INTEGER applied_at "UTC milliseconds"
        TEXT product "product version that applied the step"
    }

    operation_transition {
        TEXT from_state PK
        TEXT to_state PK
    }

    operation {
        INTEGER seq PK "order authority"
        BLOB id UK "CHECK length 16, UUID v7"
        BLOB plan_id "CHECK length 16, no foreign key in step 1"
        TEXT state "CHECK in 11 states"
        TEXT reason_code "nullable, stable code"
        INTEGER recovery_attempts "default 0"
        INTEGER created_at
        INTEGER updated_at
    }

    snapshot {
        INTEGER seq PK "order authority"
        BLOB id UK "CHECK length 16"
        BLOB operation_id FK "operation(id) RESTRICT"
        INTEGER created_at
        INTEGER verified "CHECK 0 or 1"
    }

    snapshot_entry {
        BLOB snapshot_id PK, FK "snapshot(id) RESTRICT"
        TEXT entry_key PK "opaque name of the stored file"
        INTEGER ordinal UK "RECOMMENDED, AMS-D54: creation order; UNIQUE with snapshot_id; not in step 0001"
        TEXT target_token "path token, never an absolute path"
        TEXT kind "CHECK file or link"
        INTEGER byte_length "CHECK >= 0"
        TEXT algo "CHECK = sha256"
        BLOB digest "CHECK length 32"
    }

    setting {
        TEXT key PK
        TEXT kind "CHECK bool, int, enum, path_token"
        TEXT value "typed by kind, never a secret"
    }

    note_count {
        INTEGER id PK
        INTEGER n
    }

    installed_content {
        INTEGER seq PK "order authority"
        BLOB id UK "CHECK length 16"
        BLOB fingerprint "CHECK length 32"
        TEXT kind "CHECK = skill"
        INTEGER created_at
    }

    binding {
        INTEGER seq PK "order authority"
        BLOB id UK "CHECK length 16"
        TEXT target_token "path token"
        INTEGER created_at
    }

    content_reference {
        BLOB installed_id PK, FK "installed_content(id) RESTRICT"
        BLOB binding_id PK, FK "binding(id) RESTRICT"
    }

    operation ||--o{ snapshot : "operation_id"
    snapshot ||--o{ snapshot_entry : "snapshot_id"
    installed_content ||--o{ content_reference : "installed_id"
    binding ||--o{ content_reference : "binding_id"
    operation_transition ||..o{ operation : "trigger operation_state_guard on state"
```

`ams_schema_steps` and `setting` have no relationship to another table. `ams_schema_steps` is created by the runner before step 1 and holds one row per applied step.

## Tables and their purpose

| Table | Step | Purpose |
|---|---|---|
| `ams_schema_steps` | runner (before step 1) | One row per applied schema step: number, name, SHA-256 of the step text, time and product version. A changed step text, or a step number the product does not know, stops the open (`SchemaChecksumMismatch`, `SchemaNewerThanProduct`). |
| `operation_transition` | 0001 | The 18 allowed state changes of an operation (`from_state`, `to_state`). Read by the trigger `operation_state_guard`. |
| `operation` | 0001 | The journal of one mutation operation: state (11 values), stable `reason_code`, recovery attempts, times. At startup the states `snapshotting`, `applying`, `verifying` and `recovering` become `recovery_required` with reason `process_interrupted`. |
| `snapshot` | 0001 | One snapshot per operation: its id, owning operation and whether it was verified. The files live outside the database in a per-operation folder. |
| `snapshot_entry` | 0001 | The index of a snapshot: one row per stored file or recorded link, with a path token, length and SHA-256 digest. It holds no file content. |
| `setting` | 0001 | Non-secret settings with a kind (`bool`, `int`, `enum`, `path_token`) that restricts the value. Values needed before the database opens (data root, portable marker) are not stored here. |
| `note_count` | 0002 | A one-column test table that gives the runner a second step to apply. Product steps do not need it. |
| `installed_content` | 0003 | Installed content (kind `skill`) identified by id and a 32-byte fingerprint. It is what the deletion guard protects. |
| `binding` | 0003 | A place that uses installed content, identified by a path token. |
| `content_reference` | 0003 | One row per binding that retains installed content. Both sides are `RESTRICT`, so a reference is released by deleting its row before either side can be deleted. |

## Keys, constraints and triggers

- Row identity: tables that hold domain rows have `seq INTEGER PRIMARY KEY` (the order authority, because a UUID v7 across restarts is not an order authority, SPK-4 H10) and `id BLOB NOT NULL UNIQUE CHECK (length(id) = 16)` (the identifier other tables refer to). Foreign keys point at `id`, not at `seq`.
- Foreign keys: `snapshot.operation_id` to `operation.id`, `snapshot_entry.snapshot_id` to `snapshot.id`, `content_reference.installed_id` to `installed_content.id`, `content_reference.binding_id` to `binding.id`. All are `ON DELETE RESTRICT`. They hold only while `PRAGMA foreign_keys` is on, so every connection goes through the `configure` step of the runner; `PRAGMA foreign_key_check` is the detector.
- Trigger `operation_state_guard` (before update of `operation.state`): a changed state must exist as a pair in `operation_transition`, otherwise the update aborts with `invalid_operation_transition`. A same-state update is allowed.
- Trigger `installed_content_retained` (before delete on `installed_content`): aborts with `content_retained` while any `content_reference` row names the content. It holds even when `foreign_keys` is off on the connection.
- `CHECK` constraints: id and plan id are 16 bytes; digest and fingerprint are 32 bytes; `algo` is `sha256`; `verified` is 0 or 1; `byte_length >= 0`; `snapshot_entry.kind` is `file` or `link`; `operation.state` is one of the 11 states; `setting.kind` is one of four non-secret kinds.
- No column holds a credential value or snapshot content. The reviewed exceptions of the deny-list scan are `snapshot_entry.target_token` and `binding.target_token` (path tokens) and `setting.value` (restricted by `kind`); the suite in `docs/spikes/spk-12-security-suite/README.md` re-runs that scan (part S7-10).
- `PRAGMA application_id` is `0x414D5301` on a database that AMS created. Pragmas on every connection: WAL, `synchronous` FULL, `foreign_keys` ON, `trusted_schema` OFF, `busy_timeout` 5000 ms.

## Recommendation: ordinal column for snapshot index ordering (AMS-D54)

Step 0001 has no ordering column in `snapshot_entry`; the proof code orders rows by the numeric part of `entry_key`. The production step adds the column below, so restore and verification read entries in creation order and never derive order from key text:

```sql
-- in the snapshot_entry definition of the first production step
ordinal INTEGER NOT NULL CHECK (ordinal >= 0),
UNIQUE (snapshot_id, ordinal)
-- restore and verification: SELECT ... FROM snapshot_entry WHERE snapshot_id = ?1 ORDER BY ordinal
```

Evidence: with keys `e0001`, `e0002` and so on, text order differs from creation order from the 10,000th entry (`e10000` sorts before `e2000`), and the first restore of a 100,000-file snapshot failed with `IndexMismatch` (SPK-4 H8). The manifest lists entries in the same creation order, so the ordinal in the index and the position in the manifest must agree; the restore cross-check compares both.
