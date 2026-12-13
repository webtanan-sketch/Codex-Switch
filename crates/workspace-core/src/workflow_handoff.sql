CREATE TABLE studio_workflow_handoffs (
    project_id TEXT NOT NULL REFERENCES projects(id),
    plan_revision INTEGER NOT NULL CHECK(plan_revision BETWEEN 1 AND 4294967295),
    task_id TEXT NOT NULL,
    payload BLOB NOT NULL CHECK(length(payload) BETWEEN 1 AND 65536),
    PRIMARY KEY(project_id, plan_revision, task_id)
) STRICT;
