-- Snapshot entries carry an integer creation order. Restore reads and verifies entries ordered by
-- `ordinal`; the entry key is an opaque file name stem and is never an ordering source, because
-- key text order differs from creation order once the keys gain digits (`e9999`, `e10000`).
ALTER TABLE snapshot_entry ADD COLUMN ordinal INTEGER NOT NULL DEFAULT 0 CHECK (ordinal >= 0);

-- Rows written before this step used keys `e0001`, `e0002`, ...: the digits are the creation order.
UPDATE snapshot_entry SET ordinal = CAST(substr(entry_key, 2) AS INTEGER);

-- One position per entry of a snapshot. A new row must name its ordinal explicitly: the default 0
-- is taken by at most one row, so a second insert without an ordinal fails.
CREATE UNIQUE INDEX snapshot_entry_order ON snapshot_entry (snapshot_id, ordinal);