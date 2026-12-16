-- Phase 1 observations, part 3: folders the user added to the scan roots (a tokenized path only).
CREATE TABLE custom_folder (
  seq        INTEGER PRIMARY KEY,
  id         BLOB    NOT NULL UNIQUE CHECK (length(id) = 16),
  path_token TEXT    NOT NULL UNIQUE CHECK (length(path_token) BETWEEN 1 AND 400
               AND path_token NOT GLOB '*\*' AND path_token NOT GLOB '[A-Za-z]:*'
               AND path_token NOT GLOB '/*' AND path_token NOT GLOB '*://*'
               AND path_token <> '..' AND path_token NOT GLOB '../*'
               AND path_token NOT GLOB '*/../*' AND path_token NOT GLOB '*/..'),
  enabled    INTEGER NOT NULL CHECK (enabled IN (0,1)),
  added_at   INTEGER NOT NULL
) STRICT;