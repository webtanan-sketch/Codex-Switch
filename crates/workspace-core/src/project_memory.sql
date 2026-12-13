CREATE TABLE studio_project_memory (
    project_id TEXT NOT NULL PRIMARY KEY REFERENCES projects(id),
    revision INTEGER NOT NULL CHECK(revision BETWEEN 1 AND 4294967295),
    payload BLOB NOT NULL CHECK(length(payload) BETWEEN 1 AND 65536)
) STRICT;
