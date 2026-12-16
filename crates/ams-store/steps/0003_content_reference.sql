-- installed content and the bindings that retain it (deletion guard, TST-52, INV-28)
CREATE TABLE installed_content (
  seq         INTEGER PRIMARY KEY,
  id          BLOB    NOT NULL UNIQUE CHECK (length(id) = 16),
  fingerprint BLOB    NOT NULL CHECK (length(fingerprint) = 32),
  kind        TEXT    NOT NULL CHECK (kind IN ('skill')),
  created_at  INTEGER NOT NULL
) STRICT;

CREATE TABLE binding (
  seq          INTEGER PRIMARY KEY,
  id           BLOB    NOT NULL UNIQUE CHECK (length(id) = 16),
  target_token TEXT    NOT NULL,
  created_at   INTEGER NOT NULL
) STRICT;

-- one row per binding that retains installed content; both sides RESTRICT, so a reference is
-- released explicitly (delete the row) before either side can go
CREATE TABLE content_reference (
  installed_id BLOB NOT NULL REFERENCES installed_content(id) ON DELETE RESTRICT,
  binding_id   BLOB NOT NULL REFERENCES binding(id) ON DELETE RESTRICT,
  PRIMARY KEY (installed_id, binding_id)
) STRICT;

-- defence in depth: the guard also holds on a connection that has `foreign_keys` off
CREATE TRIGGER installed_content_retained
BEFORE DELETE ON installed_content
WHEN EXISTS (SELECT 1 FROM content_reference WHERE installed_id = OLD.id)
BEGIN SELECT RAISE(ABORT, 'content_retained'); END;
