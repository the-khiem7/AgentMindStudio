-- Phase 3: skill folder targets. One skill folder is installed, updated or removed as a whole.
-- Its files already have one row each in `operation_path` (the operation) and `snapshot_entry`
-- (the snapshot copy); these two tables hold what belongs to the folder as a unit: the tree
-- fingerprint before and after, and the tree fingerprint of a snapshot. Hashes, counts and the
-- folder path only: no file name beyond the folder, no content and no secret value. Additive:
-- no existing table or column changes.

-- 1. the tree record of a folder operation (a file operation has none)
CREATE TABLE operation_tree (
  operation_id  BLOB    PRIMARY KEY REFERENCES operation(id) ON DELETE RESTRICT
                        CHECK (length(operation_id) = 16),
  folder_path   TEXT    NOT NULL CHECK (length(folder_path) BETWEEN 1 AND 1024),
  folder_name   TEXT    NOT NULL CHECK (length(folder_name) BETWEEN 1 AND 100),
  adapter_id    TEXT    NOT NULL CHECK (length(adapter_id) BETWEEN 1 AND 64),
  source_id     TEXT    NOT NULL CHECK (length(source_id) BETWEEN 1 AND 128),
  before_digest BLOB    CHECK (before_digest IS NULL OR length(before_digest) = 32),
  after_digest  BLOB    CHECK (after_digest IS NULL OR length(after_digest) = 32),
  before_files  INTEGER NOT NULL CHECK (before_files >= 0),
  after_files   INTEGER NOT NULL CHECK (after_files >= 0),
  -- an absent tree has no digest and no file
  CHECK (before_digest IS NOT NULL OR before_files = 0),
  CHECK (after_digest IS NOT NULL OR after_files = 0)
) STRICT, WITHOUT ROWID;

-- 2. the tree fingerprint of a snapshot made from a folder: the copies are the `snapshot_entry`
--    rows (one per file, links as kind 'link'), this row says which folder they came from and the
--    fingerprint the whole set must have
CREATE TABLE snapshot_tree (
  snapshot_id BLOB    PRIMARY KEY REFERENCES snapshot(id) ON DELETE RESTRICT
                      CHECK (length(snapshot_id) = 16),
  folder_path TEXT    NOT NULL CHECK (length(folder_path) BETWEEN 1 AND 1024),
  digest      BLOB    NOT NULL CHECK (length(digest) = 32),
  file_count  INTEGER NOT NULL CHECK (file_count >= 0),
  byte_count  INTEGER NOT NULL CHECK (byte_count >= 0),
  link_count  INTEGER NOT NULL CHECK (link_count >= 0)
) STRICT, WITHOUT ROWID;
