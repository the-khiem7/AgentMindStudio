-- ams_schema_steps is created by the runner before step 1, not by a step file
CREATE TABLE operation_transition (
  from_state TEXT NOT NULL,
  to_state   TEXT NOT NULL,
  PRIMARY KEY (from_state, to_state)
) STRICT;
INSERT INTO operation_transition VALUES
 ('planned','confirmed'),('confirmed','snapshotting'),('snapshotting','applying'),
 ('applying','verifying'),('verifying','succeeded'),
 ('planned','failed'),('confirmed','failed'),('snapshotting','failed'),('applying','failed'),('verifying','failed'),
 ('snapshotting','recovery_required'),('applying','recovery_required'),
 ('verifying','recovery_required'),('recovering','recovery_required'),
 ('recovery_required','recovering'),
 ('recovering','recovered'),('recovering','partial_recovery'),('recovering','failed');

CREATE TABLE operation (
  seq          INTEGER PRIMARY KEY,
  id           BLOB    NOT NULL UNIQUE CHECK (length(id) = 16),
  plan_id      BLOB    NOT NULL CHECK (length(plan_id) = 16),
  state        TEXT    NOT NULL CHECK (state IN
    ('planned','confirmed','snapshotting','applying','verifying','succeeded',
     'failed','recovery_required','recovering','recovered','partial_recovery')),
  reason_code  TEXT,
  recovery_attempts INTEGER NOT NULL DEFAULT 0,
  created_at   INTEGER NOT NULL,
  updated_at   INTEGER NOT NULL
) STRICT;

CREATE TRIGGER operation_state_guard
BEFORE UPDATE OF state ON operation
WHEN NEW.state <> OLD.state AND NOT EXISTS
  (SELECT 1 FROM operation_transition WHERE from_state = OLD.state AND to_state = NEW.state)
BEGIN SELECT RAISE(ABORT, 'invalid_operation_transition'); END;

CREATE TABLE snapshot (
  seq          INTEGER PRIMARY KEY,
  id           BLOB    NOT NULL UNIQUE CHECK (length(id) = 16),
  operation_id BLOB    NOT NULL REFERENCES operation(id) ON DELETE RESTRICT,
  created_at   INTEGER NOT NULL,
  verified     INTEGER NOT NULL CHECK (verified IN (0,1))
) STRICT;

CREATE TABLE snapshot_entry (
  snapshot_id  BLOB    NOT NULL REFERENCES snapshot(id) ON DELETE RESTRICT,
  entry_key    TEXT    NOT NULL,
  target_token TEXT    NOT NULL,
  kind         TEXT    NOT NULL CHECK (kind IN ('file','link')),
  byte_length  INTEGER NOT NULL CHECK (byte_length >= 0),
  algo         TEXT    NOT NULL CHECK (algo IN ('sha256')),
  digest       BLOB    NOT NULL CHECK (length(digest) = 32),
  PRIMARY KEY (snapshot_id, entry_key)
) STRICT;

-- settings live in the database; `kind` restricts the value to non-secret types
CREATE TABLE setting (
  key   TEXT PRIMARY KEY,
  kind  TEXT NOT NULL CHECK (kind IN ('bool','int','enum','path_token')),
  value TEXT NOT NULL
) STRICT;
