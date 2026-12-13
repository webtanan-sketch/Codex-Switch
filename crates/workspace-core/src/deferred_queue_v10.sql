-- Preserve all queued references and FIFO IDs when upgrading v9.
-- AUTOINCREMENT prevents an old UI cancellation from targeting a new row.
CREATE TABLE studio_deferred_drafts_v10 (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    scope_id TEXT NOT NULL REFERENCES runtime_scopes(id),
    slot TEXT NOT NULL,
    draft_revision INTEGER NOT NULL CHECK(draft_revision > 0),
    created_at INTEGER NOT NULL DEFAULT (unixepoch()),
    UNIQUE(scope_id, slot)
) STRICT;
INSERT INTO studio_deferred_drafts_v10(id,scope_id,slot,draft_revision,created_at)
SELECT id,scope_id,slot,draft_revision,created_at
FROM studio_deferred_drafts ORDER BY id;
DROP TABLE studio_deferred_drafts;
ALTER TABLE studio_deferred_drafts_v10 RENAME TO studio_deferred_drafts;
CREATE INDEX studio_deferred_scope ON studio_deferred_drafts(scope_id,id);
