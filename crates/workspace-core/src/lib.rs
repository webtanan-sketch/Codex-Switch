use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::Serialize;
use std::{
    fs::{self, File, Metadata},
    io::Read,
    path::{Path, PathBuf},
    time::Duration,
};
use uuid::Uuid;
mod command_logs;
mod deferred_queue;
mod draft;
mod git_review;
mod scope;
mod search;
mod steering;
mod token_ledger;
mod workflow;
mod workflow_handoff;
mod project_memory;
mod workflow_stage;
pub use command_logs::{CommandLogPage, RetainedCommandLog, StoredCommandLog};
pub use deferred_queue::DeferredDraft;
pub use draft::{
    AttachmentInfo, AttachmentKind, Draft, DraftAttachment, DraftSubmission, MAX_ATTACHMENT_INPUT,
    MAX_DRAFT_BYTES,
};
pub use git_review::{GitReview, GitReviewError, ProjectChanges, ReviewPatch};
pub use scope::{AccountStatus, RecoveryIntent, RuntimeScope};
pub use search::{ProjectSearchResults, SearchError, SearchMode, SearchQuery};
pub use steering::{SteeringIntent, SteeringOutcome};
pub use token_ledger::{TokenLedger, TokenTally, TurnTokenRecord};

pub use workflow::{valid_workflow, WorkflowPlan, WorkflowTask};

pub use workflow_handoff::{HandoffArchive, HandoffArchiveEntry, HandoffInput, WorkflowHandoff};

pub use project_memory::{ProjectMemory, ProjectNotes};
pub use workflow_stage::WorkflowDraftSource;

const SCHEMA_VERSION: i64 = 14;
const RECENT_LIMIT: u8 = 32;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum WorkspaceError {
    #[error("Choose an existing folder on a local drive.")]
    Folder,
    #[error("The saved folder has moved. Select it again to open it.")]
    Moved,
    #[error("The project no longer exists in the catalog.")]
    UnknownProject,
    #[error("The saved profile identifier is invalid.")]
    InvalidProfile,
    #[error("The attachment type or file data is unsupported.")]
    AttachmentFormat,
    #[error("The attachment exceeds a size, dimension, or draft storage limit.")]
    AttachmentLimit,
    #[error("The attachment is invalid, unavailable, or contains protected file data.")]
    AttachmentPath,
    #[error("An attachment from outside the project requires consent.")]
    AttachmentConsent,
    #[error("The local draft changed since it was opened.")]
    DraftConflict,
    #[error("The Workspace catalog could not be opened or saved.")]
    Storage,
    #[error("The Workspace catalog was created by a newer version.")]
    Schema,
    #[error("The pending turn could not be found in this account and project.")]
    TurnIntent,
}

impl From<rusqlite::Error> for WorkspaceError {
    fn from(_: rusqlite::Error) -> Self {
        Self::Storage
    }
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RecentProject {
    pub id: String,
    pub name: String,
    pub path: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenedProject {
    pub project: RecentProject,
    pub git: Option<GitWorktree>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitWorktree {
    pub root: String,
    pub branch: Option<String>,
    pub linked: bool,
}

pub struct Catalog {
    root: PathBuf,
}

impl Catalog {
    pub fn new(app_data: &Path) -> Self {
        Self {
            root: app_data.join("workspace"),
        }
    }

    fn connect(&self) -> Result<Connection, WorkspaceError> {
        reject_link(&self.root)?;
        profile_vault::private_dir(&self.root).map_err(|_| WorkspaceError::Storage)?;
        let database = self.root.join("studio.sqlite3");
        reject_link(&database)?;
        let mut connection = Connection::open(database)?;
        connection.busy_timeout(Duration::from_secs(3))?;
        let version =
            connection.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))?;
        if version > SCHEMA_VERSION {
            return Err(WorkspaceError::Schema);
        }
        if version < SCHEMA_VERSION {
            let migration = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let current =
                migration.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))?;
            match current {
                0 => migration.execute_batch(
                    "CREATE TABLE projects (
                        id TEXT NOT NULL PRIMARY KEY,
                        directory TEXT NOT NULL UNIQUE,
                        name TEXT NOT NULL,
                        recent_order INTEGER NOT NULL
                    ) STRICT;
                    CREATE INDEX projects_recent ON projects(recent_order);",
                )?,
                1..=SCHEMA_VERSION => (),
                _ => return Err(WorkspaceError::Schema),
            }
            if current < 2 {
                migration.execute_batch(
                    "CREATE TABLE runtime_scopes (
                        id TEXT NOT NULL PRIMARY KEY,
                        project_id TEXT NOT NULL REFERENCES projects(id),
                        profile_id TEXT NOT NULL,
                        UNIQUE(project_id, profile_id)
                    ) STRICT;",
                )?;
            }
            if current < 3 {
                migration.execute_batch(
                    "CREATE TABLE turn_intents (
                        id INTEGER PRIMARY KEY,
                        scope_id TEXT NOT NULL REFERENCES runtime_scopes(id),
                        native_thread_id TEXT,
                        created_at INTEGER NOT NULL DEFAULT (unixepoch()),
                        finished_status TEXT
                    ) STRICT;
                    CREATE INDEX turn_intents_scope ON turn_intents(scope_id, id);",
                )?;
            }
            if current < 4 {
                migration.execute_batch(
                    "ALTER TABLE turn_intents ADD COLUMN native_turn_id TEXT;
                     CREATE INDEX turn_intents_thread ON turn_intents(scope_id, native_thread_id);",
                )?;
            }
            if current < 5 {
                migration.execute_batch(
                    "CREATE TABLE studio_drafts (
                        scope_id TEXT NOT NULL REFERENCES runtime_scopes(id),
                        slot TEXT NOT NULL,
                        revision INTEGER NOT NULL,
                        prompt BLOB,
                        PRIMARY KEY(scope_id, slot)
                    ) STRICT;
                    CREATE TABLE studio_draft_attachments (
                        id TEXT NOT NULL PRIMARY KEY,
                        scope_id TEXT NOT NULL REFERENCES runtime_scopes(id),
                        slot TEXT NOT NULL,
                        name TEXT NOT NULL,
                        kind TEXT NOT NULL,
                        external INTEGER NOT NULL,
                        size INTEGER NOT NULL,
                        content BLOB NOT NULL,
                        preview BLOB NOT NULL
                    ) STRICT;
                    CREATE INDEX studio_attachments_draft ON studio_draft_attachments(scope_id, slot);",
                )?;
            }
            if current < 6 {
                migration.execute_batch(
                    "CREATE TABLE studio_turn_usage (
                        scope_id TEXT NOT NULL REFERENCES runtime_scopes(id),
                        native_thread_id TEXT NOT NULL,
                        native_turn_id TEXT NOT NULL,
                        intent_id INTEGER NOT NULL UNIQUE REFERENCES turn_intents(id),
                        provider TEXT NOT NULL,
                        model TEXT NOT NULL,
                        input_tokens INTEGER,
                        cached_input_tokens INTEGER,
                        cache_write_input_tokens INTEGER,
                        output_tokens INTEGER,
                        reasoning_output_tokens INTEGER,
                        turn_tokens INTEGER,
                        thread_tokens INTEGER NOT NULL,
                        budget_tokens INTEGER,
                        recorded_at INTEGER NOT NULL DEFAULT (unixepoch()),
                        PRIMARY KEY(scope_id, native_thread_id, native_turn_id)
                    ) STRICT;
                    CREATE INDEX studio_turn_usage_recent ON studio_turn_usage(scope_id, intent_id DESC);",
                )?;
            }
            if current < 7 {
                migration.execute_batch(
                    "CREATE TABLE project_default_profiles (
                        project_id TEXT NOT NULL PRIMARY KEY,
                        profile_id TEXT NOT NULL,
                        FOREIGN KEY(project_id, profile_id)
                            REFERENCES runtime_scopes(project_id, profile_id)
                    ) STRICT;
                    INSERT INTO project_default_profiles (project_id, profile_id)
                    SELECT project_id, MIN(profile_id) FROM runtime_scopes
                    GROUP BY project_id HAVING COUNT(*) = 1;",
                )?;
            }
            if current < 8 {
                migration.execute_batch(
                    "CREATE TABLE studio_steer_intents (
                        id INTEGER PRIMARY KEY,
                        turn_intent_id INTEGER NOT NULL REFERENCES turn_intents(id),
                        draft_revision INTEGER NOT NULL CHECK(draft_revision >= 0),
                        status TEXT NOT NULL DEFAULT 'pending'
                            CHECK(status IN ('pending','accepted','rejected','unsupported','not-sent','unknown','reviewed')),
                        created_at INTEGER NOT NULL DEFAULT (unixepoch())
                    ) STRICT;
                    CREATE INDEX studio_steer_parent ON studio_steer_intents(turn_intent_id, status);",
                )?;
            }
            if current < 9 {
                migration.execute_batch(include_str!("deferred_queue.sql"))?;
            }
            if current < 10 {
                migration.execute_batch(include_str!("deferred_queue_v10.sql"))?;
            }
            if current < 11 {
                migration.execute_batch(include_str!("workflow.sql"))?;
            }
            if current < 12 {
                migration.execute_batch(include_str!("workflow_handoff.sql"))?;
            }
            if current < 13 {
                migration.execute_batch(include_str!("project_memory.sql"))?;
            }
            if current < 14 {
                migration.execute_batch(include_str!("workflow_runs.sql"))?;
            }
            migration.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            migration.commit()?;
        }
        connection.pragma_update(None, "foreign_keys", true)?;
        let mode: String = connection.pragma_query_value(None, "journal_mode", |row| row.get(0))?;
        if mode != "wal" {
            connection.pragma_update(None, "journal_mode", "WAL")?;
            let mode: String =
                connection.pragma_query_value(None, "journal_mode", |row| row.get(0))?;
            if mode != "wal" {
                return Err(WorkspaceError::Storage);
            }
        }
        connection.pragma_update(None, "synchronous", "FULL")?;
        Ok(connection)
    }

    pub fn recent(&self) -> Result<Vec<RecentProject>, WorkspaceError> {
        let connection = self.connect()?;
        let mut query = connection.prepare(
            "SELECT id, name, directory FROM projects ORDER BY recent_order DESC LIMIT ?1",
        )?;
        let rows = query.query_map([RECENT_LIMIT], read_project)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn add_folder(&self, path: &Path) -> Result<OpenedProject, WorkspaceError> {
        let folder = canonical_folder(path)?;
        let directory = folder.to_str().ok_or(WorkspaceError::Folder)?;
        let name = folder
            .file_name()
            .and_then(|part| part.to_str())
            .ok_or(WorkspaceError::Folder)?;
        let connection = self.connect()?;
        let project = connection.query_row(
            "INSERT INTO projects (id, name, directory, recent_order)
             VALUES (?1, ?2, ?3, (SELECT COALESCE(MAX(recent_order), 0) + 1 FROM projects))
             ON CONFLICT(directory) DO UPDATE SET recent_order = excluded.recent_order
             RETURNING id, name, directory",
            params![Uuid::new_v4().to_string(), name, directory],
            read_project,
        )?;
        Ok(OpenedProject {
            project,
            git: git_info(&folder),
        })
    }

    pub fn open_recent(&self, id: &str) -> Result<OpenedProject, WorkspaceError> {
        let id = project_id(id)?;
        let connection = self.connect()?;
        let folder = project_folder(&connection, &id)?;
        let project = connection
            .query_row(
                "UPDATE projects SET recent_order = (SELECT MAX(recent_order) + 1 FROM projects)
             WHERE id = ?1 AND directory = ?2 RETURNING id, name, directory",
                params![id, folder.to_str().ok_or(WorkspaceError::Folder)?],
                read_project,
            )
            .optional()?
            .ok_or(WorkspaceError::UnknownProject)?;
        Ok(OpenedProject {
            project,
            git: git_info(&folder),
        })
    }
}

fn project_id(id: &str) -> Result<String, WorkspaceError> {
    Uuid::parse_str(id)
        .map(|uuid| uuid.to_string())
        .map_err(|_| WorkspaceError::UnknownProject)
}

fn project_folder(connection: &Connection, id: &str) -> Result<PathBuf, WorkspaceError> {
    let directory: String = connection
        .query_row(
            "SELECT directory FROM projects WHERE id = ?1",
            [id],
            |row| row.get(0),
        )
        .optional()?
        .ok_or(WorkspaceError::UnknownProject)?;
    let stored_path = Path::new(&directory);
    let folder = canonical_folder(stored_path)?;
    if stored_path != folder {
        return Err(WorkspaceError::Moved);
    }
    Ok(folder)
}

fn reject_link(path: &Path) -> Result<(), WorkspaceError> {
    match fs::symlink_metadata(path) {
        Ok(info) if !is_link(&info) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        _ => Err(WorkspaceError::Storage),
    }
}

fn read_project(row: &rusqlite::Row<'_>) -> rusqlite::Result<RecentProject> {
    let directory: String = row.get(2)?;
    Ok(RecentProject {
        id: row.get(0)?,
        name: row.get(1)?,
        path: display_path(&directory).to_owned(),
    })
}

#[cfg(windows)]
fn display_path(canonical: &str) -> &str {
    canonical.strip_prefix(r"\\?\").unwrap_or(canonical)
}

#[cfg(not(windows))]
fn display_path(canonical: &str) -> &str {
    canonical
}

#[cfg(windows)]
fn local_absolute_path(path: &Path) -> bool {
    use std::path::{Component, Prefix};
    path.is_absolute()
        && matches!(
            path.components().next(),
            Some(Component::Prefix(prefix))
                if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
        )
}

#[cfg(not(windows))]
fn local_absolute_path(path: &Path) -> bool {
    path.is_absolute()
}

fn canonical_folder(path: &Path) -> Result<PathBuf, WorkspaceError> {
    if !local_absolute_path(path) {
        return Err(WorkspaceError::Folder);
    }
    let folder = fs::canonicalize(path).map_err(|_| WorkspaceError::Folder)?;
    if !local_absolute_path(&folder) || folder.parent().is_none() {
        return Err(WorkspaceError::Folder);
    }
    let info = fs::metadata(&folder).map_err(|_| WorkspaceError::Folder)?;
    if !info.is_dir() {
        return Err(WorkspaceError::Folder);
    }
    Ok(folder)
}

fn is_link(info: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // FILE_ATTRIBUTE_REPARSE_POINT also identifies Windows junctions.
        info.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        info.file_type().is_symlink()
    }
}

fn git_info(folder: &Path) -> Option<GitWorktree> {
    for root in folder.ancestors() {
        let git_dir = root.join(".git");
        let info = match fs::symlink_metadata(&git_dir) {
            Ok(info) => info,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => return None,
        };
        if is_link(&info) {
            return None;
        }
        let linked = info.is_file()
            && read_git_control(&git_dir).is_some_and(|text| {
                text.strip_prefix("gitdir: ")
                    .is_some_and(|directory| !directory.trim().is_empty())
            });
        let branch = if info.is_dir() {
            let head = read_git_control(&git_dir.join("HEAD"))?;
            git_branch(&head)
        } else if linked {
            // A linked worktree may point outside the selected folder. Do not follow its pointer.
            None
        } else {
            return None;
        };
        return Some(GitWorktree {
            root: display_path(root.to_str()?).into(),
            branch,
            linked,
        });
    }
    None
}

fn read_git_control(path: &Path) -> Option<String> {
    let info = fs::symlink_metadata(path).ok()?;
    if !info.is_file() || is_link(&info) {
        return None;
    }
    let mut content = String::new();
    File::open(path)
        .ok()?
        .take(1025)
        .read_to_string(&mut content)
        .ok()?;
    (content.len() <= 1024).then_some(content)
}

fn git_branch(head: &str) -> Option<String> {
    let branch = head
        .trim_end_matches(['\r', '\n'])
        .strip_prefix("ref: refs/heads/")?;
    (!branch.is_empty() && !branch.chars().any(|c| c.is_whitespace() || c.is_control()))
        .then(|| branch.to_owned())
}

#[cfg(test)]
mod tests;
