-- Phase 1 observations, part 1: one row per recorded scan run and the clients detected in it.
-- A scan run is written once, in one transaction, after the scan finished; there is no update path.
-- No column holds a credential value or file content: every text column is bounded or enumerated,
-- every blob is a fixed-length digest or id.
CREATE TABLE scan_run (
  seq         INTEGER PRIMARY KEY,
  id          BLOB    NOT NULL UNIQUE CHECK (length(id) = 16),
  state       TEXT    NOT NULL CHECK (state IN ('completed','cancelled','failed')),
  reason_code TEXT    CHECK (reason_code IS NULL OR (reason_code GLOB 'AMS-*' AND length(reason_code) <= 32)),
  started_at  INTEGER NOT NULL,
  finished_at INTEGER NOT NULL CHECK (finished_at >= started_at)
) STRICT;
CREATE INDEX scan_run_started ON scan_run (started_at);

CREATE TABLE detected_client (
  scan_run_id     BLOB NOT NULL REFERENCES scan_run(id) ON DELETE RESTRICT,
  surface_id      TEXT NOT NULL CHECK (length(surface_id) BETWEEN 1 AND 40
                    AND surface_id GLOB '[a-z]*' AND surface_id NOT GLOB '*[^a-z0-9_]*'),
  version         TEXT CHECK (version IS NULL OR (length(version) BETWEEN 1 AND 64
                    AND version NOT GLOB '*[^0-9A-Za-z.+_-]*')),
  detection_state TEXT NOT NULL CHECK (detection_state IN
                    ('detected','not_found','unreadable','unsupported_version')),
  PRIMARY KEY (scan_run_id, surface_id)
) STRICT;