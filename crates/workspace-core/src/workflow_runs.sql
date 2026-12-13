-- Local workflow identity only: no credentials, prompt copies or access grants.
CREATE TABLE studio_workflow_stage_links (
    scope_id TEXT NOT NULL PRIMARY KEY REFERENCES runtime_scopes(id),
    project_id TEXT NOT NULL REFERENCES projects(id),
    plan_revision INTEGER NOT NULL CHECK(plan_revision BETWEEN 1 AND 4294967295),
    task_id TEXT NOT NULL,
    memory_revision INTEGER CHECK(memory_revision BETWEEN 1 AND 4294967295),
    draft_revision INTEGER NOT NULL CHECK(draft_revision BETWEEN 1 AND 4294967295)
) STRICT;
CREATE TABLE studio_workflow_runs (
    project_id TEXT NOT NULL REFERENCES projects(id),
    plan_revision INTEGER NOT NULL CHECK(plan_revision BETWEEN 1 AND 4294967295),
    task_id TEXT NOT NULL,
    intent_id INTEGER NOT NULL UNIQUE REFERENCES turn_intents(id),
    memory_revision INTEGER CHECK(memory_revision BETWEEN 1 AND 4294967295),
    PRIMARY KEY(project_id,plan_revision,task_id)
) STRICT;
-- A changed or acknowledged draft cannot inherit the previous source identity.
CREATE TRIGGER studio_workflow_stage_revision
AFTER UPDATE OF revision ON studio_drafts
WHEN NEW.slot='' AND OLD.revision<>NEW.revision
BEGIN
    DELETE FROM studio_workflow_stage_links WHERE scope_id=NEW.scope_id;
END;
CREATE TRIGGER studio_workflow_stage_deleted
AFTER DELETE ON studio_drafts WHEN OLD.slot=''
BEGIN
    DELETE FROM studio_workflow_stage_links WHERE scope_id=OLD.scope_id;
END;
