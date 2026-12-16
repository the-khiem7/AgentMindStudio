-- Phase 2: the operation journal, per-path progress, snapshot restore points and the audit history.
-- Hashes, lengths, states, tokens and stable codes only: no file content and no secret value.

-- 1. the state machine of introduction 3.7 as the engine runs it: an idempotent reapply
--    (confirmed -> succeeded), an in-process failure after side effects began (snapshotting,
--    applying, verifying -> recovering) and a recovery that cannot start (recovery_required -> failed)
INSERT OR IGNORE INTO operation_transition VALUES
 ('confirmed','succeeded'),
 ('snapshotting','recovering'),('applying','recovering'),('verifying','recovering'),
 ('recovery_required','failed');

-- 2. the operation row learns its kind, its snapshot and the operation it restores
ALTER TABLE operation ADD COLUMN kind TEXT NOT NULL DEFAULT 'raw_edit' CHECK (kind IN
  ('add_binding','update_binding','disable_binding','remove_binding','uninstall_content',
   'remove_everywhere','restore_snapshot','raw_edit'));
ALTER TABLE operation ADD COLUMN snapshot_id BLOB CHECK (snapshot_id IS NULL OR length(snapshot_id) = 16);
ALTER TABLE operation ADD COLUMN restores_id BLOB CHECK (restores_id IS NULL OR length(restores_id) = 16);
CREATE INDEX operation_by_created ON operation (created_at, seq);
CREATE INDEX operation_by_state ON operation (state);

-- 3. per-path progress of one operation: the target as a token, the hashes before and after
--    (both columns null when the file is absent) and how far the path got
CREATE TABLE operation_path (
  operation_id  BLOB    NOT NULL REFERENCES operation(id) ON DELETE RESTRICT,
  idx           INTEGER NOT NULL CHECK (idx >= 0),
  path_token    TEXT    NOT NULL CHECK (length(path_token) BETWEEN 1 AND 1024),
  adapter_id    TEXT    NOT NULL CHECK (length(adapter_id) BETWEEN 1 AND 64),
  source_id     TEXT    NOT NULL CHECK (length(source_id) BETWEEN 1 AND 128),
  display       TEXT    NOT NULL CHECK (length(display) <= 400),
  before_length INTEGER CHECK (before_length IS NULL OR before_length >= 0),
  before_digest BLOB    CHECK (before_digest IS NULL OR length(before_digest) = 32),
  after_length  INTEGER CHECK (after_length IS NULL OR after_length >= 0),
  after_digest  BLOB    CHECK (after_digest IS NULL OR length(after_digest) = 32),
  progress      TEXT    NOT NULL CHECK (progress IN
    ('pending','snapshotted','written','verified','rolled_back','rollback_failed')),
  PRIMARY KEY (operation_id, idx),
  CHECK ((before_length IS NULL) = (before_digest IS NULL)),
  CHECK ((after_length IS NULL) = (after_digest IS NULL))
) STRICT, WITHOUT ROWID;

-- 4. a restore point knows whether it is known good (set after the operation was verified)
ALTER TABLE snapshot ADD COLUMN known_good INTEGER NOT NULL DEFAULT 0 CHECK (known_good IN (0,1));
CREATE INDEX snapshot_entry_by_target ON snapshot_entry (target_token, snapshot_id);
CREATE INDEX snapshot_by_created ON snapshot (created_at, seq);

-- 5. the audit history the Activity screen shows: one row per audit record, paths in a child table
CREATE TABLE audit_history (
  seq          INTEGER PRIMARY KEY,
  operation_id BLOB    NOT NULL REFERENCES operation(id) ON DELETE RESTRICT,
  plan_id      BLOB    NOT NULL CHECK (length(plan_id) = 16),
  kind         TEXT    NOT NULL CHECK (kind IN
    ('add_binding','update_binding','disable_binding','remove_binding','uninstall_content',
     'remove_everywhere','restore_snapshot','raw_edit')),
  adapters     TEXT    NOT NULL CHECK (length(adapters) <= 400),
  snapshot_id  BLOB    CHECK (snapshot_id IS NULL OR length(snapshot_id) = 16),
  restores_id  BLOB    CHECK (restores_id IS NULL OR length(restores_id) = 16),
  result       TEXT    NOT NULL CHECK (result IN
    ('succeeded','no_change','failed','recovered','partial_recovery')),
  codes        TEXT    NOT NULL CHECK (length(codes) <= 400),
  recorded_at  INTEGER NOT NULL
) STRICT;
CREATE INDEX audit_history_by_operation ON audit_history (operation_id, seq);

CREATE TABLE audit_path (
  audit_seq     INTEGER NOT NULL REFERENCES audit_history(seq) ON DELETE RESTRICT,
  idx           INTEGER NOT NULL CHECK (idx >= 0),
  path_token    TEXT    NOT NULL CHECK (length(path_token) BETWEEN 1 AND 1024),
  before_length INTEGER CHECK (before_length IS NULL OR before_length >= 0),
  before_digest BLOB    CHECK (before_digest IS NULL OR length(before_digest) = 32),
  after_length  INTEGER CHECK (after_length IS NULL OR after_length >= 0),
  after_digest  BLOB    CHECK (after_digest IS NULL OR length(after_digest) = 32),
  PRIMARY KEY (audit_seq, idx),
  CHECK ((before_length IS NULL) = (before_digest IS NULL)),
  CHECK ((after_length IS NULL) = (after_digest IS NULL))
) STRICT, WITHOUT ROWID;
