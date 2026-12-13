CREATE TABLE studio_workflow_plans (
    project_id TEXT NOT NULL PRIMARY KEY REFERENCES projects(id),
    revision INTEGER NOT NULL CHECK(revision BETWEEN 1 AND 4294967295),
    payload BLOB NOT NULL CHECK(length(payload) BETWEEN 1 AND 163840)
) STRICT;
