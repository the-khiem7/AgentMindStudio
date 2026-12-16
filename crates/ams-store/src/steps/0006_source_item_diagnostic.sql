-- Phase 1 observations, part 2: sources, observed items, aliases and per-source diagnostics.
-- Rows of one run refer to their parent by `seq` (they have no identity outside the run). All
-- foreign keys are RESTRICT: pruning deletes children first, in one transaction.
CREATE TABLE source (
  seq             INTEGER PRIMARY KEY,
  scan_run_id     BLOB    NOT NULL REFERENCES scan_run(id) ON DELETE RESTRICT,
  source_key      TEXT    NOT NULL CHECK (length(source_key) BETWEEN 1 AND 100),
  surface_id      TEXT    NOT NULL CHECK (length(surface_id) BETWEEN 1 AND 40
                    AND surface_id GLOB '[a-z]*' AND surface_id NOT GLOB '*[^a-z0-9_]*'),
  -- a tokenized path (`$NAME/rel`, `token:name/rel`, `rel:a/b`), never an absolute path
  path_token      TEXT    NOT NULL CHECK (length(path_token) BETWEEN 1 AND 400
                    AND path_token NOT GLOB '*\*' AND path_token NOT GLOB '[A-Za-z]:*'
                    AND path_token NOT GLOB '/*' AND path_token NOT GLOB '*://*'
                    AND path_token <> '..' AND path_token NOT GLOB '../*'
                    AND path_token NOT GLOB '*/../*' AND path_token NOT GLOB '*/..'),
  scope           TEXT    NOT NULL CHECK (scope IN
                    ('user','project','workspace','profile','managed','runtime_state','plugin_provided')),
  ownership       TEXT    NOT NULL CHECK (length(ownership) BETWEEN 1 AND 32
                    AND ownership GLOB '[a-z]*' AND ownership NOT GLOB '*[^a-z_]*'),
  format          TEXT    NOT NULL CHECK (format IN
                    ('json','jsonc','toml','markdown_front_matter','markdown')),
  confidence      TEXT    NOT NULL CHECK (confidence IN ('verified','compatible','unverified','unknown')),
  read_state      TEXT    NOT NULL CHECK (read_state IN ('present','not_found','unreadable','too_large')),
  parse_state     TEXT    NOT NULL CHECK (parse_state IN
                    ('valid','empty','malformed','unreadable','not_found','unsupported_schema')),
  byte_length     INTEGER CHECK (byte_length IS NULL OR byte_length >= 0),
  algo            TEXT    CHECK (algo IS NULL OR algo = 'sha256'),
  fingerprint     BLOB    CHECK (fingerprint IS NULL OR length(fingerprint) = 32),
  adapter_version TEXT    CHECK (adapter_version IS NULL OR (length(adapter_version) BETWEEN 1 AND 64
                    AND adapter_version NOT GLOB '*[^0-9A-Za-z.+_-]*')),
  CHECK ((fingerprint IS NULL) = (algo IS NULL)),
  CHECK (read_state <> 'present' OR fingerprint IS NOT NULL),
  UNIQUE (scan_run_id, source_key)
) STRICT;

CREATE TABLE observed_item (
  seq           INTEGER PRIMARY KEY,
  source_seq    INTEGER NOT NULL REFERENCES source(seq) ON DELETE RESTRICT,
  artefact_kind TEXT    NOT NULL CHECK (artefact_kind IN ('mcp_server','skill','instruction')),
  -- the normalized identity is a name, never a URL or an address with credentials
  identity      TEXT    NOT NULL CHECK (length(identity) BETWEEN 1 AND 200
                  AND identity NOT GLOB '*://*' AND identity NOT GLOB '*@*'),
  fingerprint   BLOB    NOT NULL CHECK (length(fingerprint) = 32),
  UNIQUE (source_seq, artefact_kind, identity)
) STRICT;

CREATE TABLE observed_item_alias (
  item_seq INTEGER NOT NULL REFERENCES observed_item(seq) ON DELETE RESTRICT,
  alias    TEXT    NOT NULL CHECK (length(alias) BETWEEN 1 AND 200
             AND alias NOT GLOB '*://*' AND alias NOT GLOB '*@*'),
  PRIMARY KEY (item_seq, alias)
) STRICT;

-- error code and position only: no message text, no excerpt of the source
CREATE TABLE source_diagnostic (
  seq        INTEGER PRIMARY KEY,
  source_seq INTEGER NOT NULL REFERENCES source(seq) ON DELETE RESTRICT,
  code       TEXT    NOT NULL CHECK (length(code) BETWEEN 5 AND 32 AND code GLOB 'AMS-*'
               AND code NOT GLOB '*[^A-Z0-9-]*'),
  line       INTEGER CHECK (line IS NULL OR line >= 1),
  column_no  INTEGER CHECK (column_no IS NULL OR column_no >= 1),
  CHECK (column_no IS NULL OR line IS NOT NULL)
) STRICT;
CREATE INDEX source_diagnostic_source ON source_diagnostic (source_seq);