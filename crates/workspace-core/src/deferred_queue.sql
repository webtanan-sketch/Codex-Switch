CREATE TABLE studio_deferred_drafts (
    id INTEGER PRIMARY KEY,
    scope_id TEXT NOT NULL REFERENCES runtime_scopes(id),
    slot TEXT NOT NULL,
    draft_revision INTEGER NOT NULL CHECK(draft_revision > 0),
    created_at INTEGER NOT NULL DEFAULT (unixepoch()),
    UNIQUE(scope_id, slot)
) STRICT;
CREATE INDEX studio_deferred_scope ON studio_deferred_drafts(scope_id, id);
