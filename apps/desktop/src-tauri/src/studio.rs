use crate::App;
use tauri::Manager as _;
use tauri_plugin_dialog::DialogExt;
use workspace_core::{
    Catalog, GitReviewError, OpenedProject, ProjectChanges, ProjectSearchResults, RecentProject,
    ReviewPatch, SearchError, SearchQuery, WorkspaceError,
};

pub(super) fn project_error(error: WorkspaceError) -> &'static str {
    match error {
        WorkspaceError::Folder => "folder",
        WorkspaceError::Moved => "moved",
        WorkspaceError::UnknownProject => "unknown",
        WorkspaceError::InvalidProfile => "profile",
        WorkspaceError::AttachmentFormat => "attachment-format",
        WorkspaceError::AttachmentLimit => "attachment-limit",
        WorkspaceError::AttachmentPath => "attachment-path",
        WorkspaceError::AttachmentConsent => "attachment-consent",
        WorkspaceError::DraftConflict => "draft-conflict",
        WorkspaceError::Storage => "storage",
        WorkspaceError::Schema => "schema",
        WorkspaceError::TurnIntent => "turn-intent",
    }
}

#[tauri::command]
pub(super) async fn choose_studio_project(
    window: tauri::WebviewWindow,
    language: String,
) -> Result<Option<OpenedProject>, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let app = window.state::<App>();
        let _lock = app.studio_folder_picker.try_lock().map_err(|_| "busy")?;
        let title = if language == "fa" {
            "انتخاب پوشهٔ پروژه"
        } else {
            "Choose a project folder"
        };
        let folder = window
            .app_handle()
            .dialog()
            .file()
            .set_parent(&window)
            .set_title(title)
            .blocking_pick_folder();
        let Some(folder) = folder else {
            return Ok(None);
        };
        let path = folder.into_path().map_err(|_| "folder")?;
        Catalog::new(&app.manager.root)
            .add_folder(&path)
            .map(Some)
            .map_err(project_error)
    })
    .await
    .map_err(|_| "storage")?
}

#[tauri::command]
pub(super) async fn list_studio_projects(
    handle: tauri::AppHandle,
) -> Result<Vec<RecentProject>, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        Catalog::new(&handle.state::<App>().manager.root)
            .recent()
            .map_err(project_error)
    })
    .await
    .map_err(|_| "storage")?
}

#[tauri::command]
pub(super) async fn open_studio_project(
    handle: tauri::AppHandle,
    id: String,
) -> Result<OpenedProject, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        Catalog::new(&handle.state::<App>().manager.root)
            .open_recent(&id)
            .map_err(project_error)
    })
    .await
    .map_err(|_| "storage")?
}

#[tauri::command]
pub(super) async fn list_studio_workflow_handoffs(
    handle: tauri::AppHandle,
    project_id: String,
    revision: u32,
) -> Result<Vec<workspace_core::WorkflowHandoff>, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        Catalog::new(&handle.state::<App>().manager.root)
            .workflow_handoffs(&project_id, revision)
            .map_err(project_error)
    })
    .await
    .map_err(|_| "storage")?
}

#[tauri::command]
pub(super) async fn current_studio_workflow_handoffs(
    handle: tauri::AppHandle,
    project_id: String,
    revision: u32,
) -> Result<Vec<workspace_core::WorkflowHandoff>, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        Catalog::new(&handle.state::<App>().manager.root)
            .current_workflow_handoffs(&project_id, revision)
            .map_err(project_error)
    })
    .await
    .map_err(|_| "storage")?
}

#[tauri::command]
pub(super) async fn list_studio_workflow_archive(
    handle: tauri::AppHandle,
    project_id: String,
    revision: u32,
) -> Result<workspace_core::HandoffArchive, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        Catalog::new(&handle.state::<App>().manager.root)
            .workflow_handoff_archive(&project_id, revision)
            .map_err(project_error)
    })
    .await
    .map_err(|_| "storage")?
}

#[tauri::command]
pub(super) async fn prune_studio_workflow_archive(
    handle: tauri::AppHandle,
    project_id: String,
    revision: u32,
    archived: u32,
    expected_count: u32,
) -> Result<u32, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        Catalog::new(&handle.state::<App>().manager.root)
            .prune_workflow_handoffs(&project_id, revision, archived, expected_count)
            .map_err(project_error)
    })
    .await
    .map_err(|_| "storage")?
}

#[tauri::command]
pub(super) async fn record_studio_workflow_handoff(
    handle: tauri::AppHandle,
    project_id: String,
    revision: u32,
    task_id: String,
    report: workspace_core::HandoffInput,
) -> Result<(), &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        Catalog::new(&handle.state::<App>().manager.root)
            .record_workflow_handoff(&project_id, revision, &task_id, report)
            .map_err(project_error)
    })
    .await
    .map_err(|_| "storage")?
}

#[tauri::command]
pub(super) async fn check_studio_runtime(handle: tauri::AppHandle) -> Result<(), &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let app = handle.state::<App>();
        let _probe = app.studio_probe.try_lock().map_err(|_| "busy")?;
        let settings = app.manager.settings().map_err(|_| "settings")?;
        let executable =
            account_core::system::resolve_codex(settings.codex_path.as_deref()).ok_or("missing")?;
        codex_runtime::probe_thread_catalog(&executable).map_err(|error| {
            use codex_runtime::ProbeError::*;
            match error {
                Executable => "missing",
                Unsupported => "unsupported",
                Timeout => "timeout",
                _ => "connection",
            }
        })
    })
    .await
    .map_err(|_| "connection")?
}

fn git_error(error: GitReviewError) -> &'static str {
    match error {
        GitReviewError::Project(error) => project_error(error),
        GitReviewError::GitMissing => "git-missing",
        GitReviewError::Worktree => "git-worktree",
        GitReviewError::Read => "git-read",
        GitReviewError::Timeout => "git-timeout",
        GitReviewError::Limit => "git-limit",
        GitReviewError::Stale => "git-stale",
    }
}

#[tauri::command]
pub(super) async fn list_studio_project_changes(
    handle: tauri::AppHandle,
    project_id: String,
) -> Result<ProjectChanges, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let app = handle.state::<App>();
        let _inspection = app.studio_git.try_lock().map_err(|_| "busy")?;
        Catalog::new(&app.manager.root)
            .git_review(&project_id)
            .and_then(|review| review.changes())
            .map_err(git_error)
    })
    .await
    .map_err(|_| "git-read")?
}

#[tauri::command]
pub(super) async fn read_studio_project_patch(
    handle: tauri::AppHandle,
    project_id: String,
    change_id: String,
) -> Result<ReviewPatch, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let app = handle.state::<App>();
        let _inspection = app.studio_git.try_lock().map_err(|_| "busy")?;
        Catalog::new(&app.manager.root)
            .git_review(&project_id)
            .and_then(|review| review.preview(&change_id))
            .map_err(git_error)
    })
    .await
    .map_err(|_| "git-read")?
}

#[tauri::command]
pub(super) async fn search_studio_project(
    handle: tauri::AppHandle,
    project_id: String,
    query: SearchQuery,
) -> Result<ProjectSearchResults, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let app = handle.state::<App>();
        let _inspection = app.studio_search.try_lock().map_err(|_| "busy")?;
        Catalog::new(&app.manager.root)
            .search_project(&project_id, &query)
            .map_err(|error| match error {
                SearchError::Project(error) => project_error(error),
                SearchError::Query => "search-query",
                SearchError::Protected => "search-protected",
                SearchError::Read => "search-read",
            })
    })
    .await
    .map_err(|_| "search-read")?
}

#[tauri::command]
pub(super) async fn read_studio_project_memory(
    handle: tauri::AppHandle,
    project_id: String,
) -> Result<workspace_core::ProjectMemory, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        Catalog::new(&handle.state::<App>().manager.root)
            .read_project_memory(&project_id)
            .map_err(project_error)
    })
    .await
    .map_err(|_| "storage")?
}

#[tauri::command]
pub(super) async fn save_studio_project_memory(
    handle: tauri::AppHandle,
    project_id: String,
    revision: u32,
    notes: workspace_core::ProjectNotes,
) -> Result<u32, &'static str> {
    if !notes.valid() {
        return Err("memory-invalid");
    }
    tauri::async_runtime::spawn_blocking(move || {
        Catalog::new(&handle.state::<App>().manager.root)
            .save_project_memory(&project_id, revision, notes)
            .map_err(project_error)
    })
    .await
    .map_err(|_| "storage")?
}

#[tauri::command]
pub(super) async fn read_studio_workflow(
    handle: tauri::AppHandle,
    project_id: String,
) -> Result<workspace_core::WorkflowPlan, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        Catalog::new(&handle.state::<App>().manager.root)
            .read_workflow(&project_id)
            .map_err(project_error)
    })
    .await
    .map_err(|_| "storage")?
}

#[tauri::command]
pub(super) async fn save_studio_workflow(
    handle: tauri::AppHandle,
    project_id: String,
    revision: u32,
    tasks: Vec<workspace_core::WorkflowTask>,
) -> Result<u32, &'static str> {
    if !workspace_core::valid_workflow(&tasks) {
        return Err("workflow-invalid");
    }
    tauri::async_runtime::spawn_blocking(move || {
        Catalog::new(&handle.state::<App>().manager.root)
            .save_workflow(&project_id, revision, tasks)
            .map_err(project_error)
    })
    .await
    .map_err(|_| "storage")?
}
