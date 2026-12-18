use crate::{
    studio::project_error,
    studio_scope::{catalog, enabled_profile, ensure_unchanged, ready_scope, require_owned_thread},
    App,
};
use account_core::Profile;
use serde::Deserialize;
use tauri::Manager as _;
use tauri_plugin_dialog::DialogExt;
use workspace_core::{
    Catalog, DeferredDraft, Draft, DraftAttachment, RuntimeScope, MAX_ATTACHMENT_INPUT,
};

const MAX_FILE_BATCH: usize = 4;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct DraftTarget {
    project_id: String,
    profile_id: String,
    thread_id: Option<String>,
}

impl DraftTarget {
    fn resolve(&self, app: &App) -> Result<(Profile, RuntimeScope, Catalog), &'static str> {
        let profile = enabled_profile(app, &self.profile_id)?;
        let scope = ready_scope(app, &self.project_id, &profile)?;
        let catalog = catalog(app);
        if let Some(thread) = &self.thread_id {
            require_owned_thread(&catalog, &scope, thread)?;
        }
        Ok((profile, scope, catalog))
    }

    fn slot(&self) -> &str {
        self.thread_id.as_deref().unwrap_or("")
    }
}

#[derive(Deserialize)]
pub(super) struct BrowserAttachment {
    name: String,
    data: String,
}

#[tauri::command]
pub(super) async fn read_studio_draft(
    handle: tauri::AppHandle,
    target: DraftTarget,
) -> Result<Draft, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let app = handle.state::<App>();
        let (profile, scope, catalog) = target.resolve(&app)?;
        let draft = catalog
            .read_draft(&scope, target.slot())
            .map_err(project_error)?;
        ensure_unchanged(&app, &target.project_id, &profile, &scope)?;
        Ok(draft)
    })
    .await
    .map_err(|_| "draft-storage")?
}

#[tauri::command]
pub(super) async fn save_studio_draft(
    handle: tauri::AppHandle,
    target: DraftTarget,
    revision: u32,
    prompt: String,
) -> Result<u32, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, scope, catalog) = target.resolve(&handle.state::<App>())?;
        catalog
            .save_draft(&scope, target.slot(), revision, &prompt)
            .map_err(project_error)
    })
    .await
    .map_err(|_| "draft-storage")?
}

#[tauri::command]
pub(super) async fn stage_studio_workflow_draft(
    handle: tauri::AppHandle,
    target: DraftTarget,
    source: workspace_core::WorkflowDraftSource,
    revision: u32,
    prompt: String,
) -> Result<u32, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        if target.thread_id.is_some() {
            return Err("draft-conflict");
        }
        let app = handle.state::<App>();
        let (profile, scope, catalog) = target.resolve(&app)?;
        ensure_unchanged(&app, &target.project_id, &profile, &scope)?;
        catalog
            .stage_workflow_draft(&scope, &source, revision, &prompt)
            .map_err(project_error)
    })
    .await
    .map_err(|_| "draft-storage")?
}

// Queue references are local metadata only. They are never execution grants.
#[tauri::command]
pub(super) async fn defer_studio_draft(
    handle: tauri::AppHandle,
    target: DraftTarget,
    revision: u32,
) -> Result<String, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let app = handle.state::<App>();
        let (profile, scope, catalog) = target.resolve(&app)?;
        let draft = catalog
            .read_draft(&scope, target.slot())
            .map_err(project_error)?;
        if draft.revision != revision
            || draft.prompt.trim().is_empty()
            || !draft.attachments.is_empty()
        {
            return Err("queue-invalid");
        }
        ensure_unchanged(&app, &target.project_id, &profile, &scope)?;
        catalog
            .defer_text_draft(&scope, target.slot(), revision)
            .map_err(project_error)?
            .ok_or("queue-invalid")
    })
    .await
    .map_err(|_| "draft-storage")?
}

#[tauri::command]
pub(super) async fn list_studio_deferred_drafts(
    handle: tauri::AppHandle,
    project_id: String,
    profile_id: String,
) -> Result<Vec<DeferredDraft>, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let app = handle.state::<App>();
        let target = DraftTarget {
            project_id,
            profile_id,
            thread_id: None,
        };
        let (profile, scope, catalog) = target.resolve(&app)?;
        let items = catalog.deferred_drafts(&scope).map_err(project_error)?;
        ensure_unchanged(&app, &target.project_id, &profile, &scope)?;
        Ok(items)
    })
    .await
    .map_err(|_| "draft-storage")?
}

#[tauri::command]
pub(super) async fn cancel_studio_deferred_draft(
    handle: tauri::AppHandle,
    project_id: String,
    profile_id: String,
    id: String,
) -> Result<bool, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let app = handle.state::<App>();
        let target = DraftTarget {
            project_id,
            profile_id,
            thread_id: None,
        };
        let (profile, scope, catalog) = target.resolve(&app)?;
        let id = id.parse::<i64>().map_err(|_| "queue-invalid")?;
        ensure_unchanged(&app, &target.project_id, &profile, &scope)?;
        catalog
            .cancel_deferred_draft(&scope, id)
            .map_err(project_error)
    })
    .await
    .map_err(|_| "draft-storage")?
}

#[tauri::command]
pub(super) async fn choose_studio_attachments(
    window: tauri::WebviewWindow,
    target: DraftTarget,
    language: String,
) -> Result<Option<Draft>, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let app = window.state::<App>();
        let _picker = app.studio_folder_picker.try_lock().map_err(|_| "busy")?;
        let (profile, scope, catalog) = target.resolve(&app)?;
        let title = if language == "fa" {
            "انتخاب فایل‌های پیوست"
        } else {
            "Choose attachments"
        };
        let picked = window
            .app_handle()
            .dialog()
            .file()
            .set_parent(&window)
            .set_title(title)
            .blocking_pick_files();
        let Some(picked) = picked else {
            return Ok(None);
        };
        if picked.len() > MAX_FILE_BATCH {
            return Err("attachment-limit");
        }
        ensure_unchanged(&app, &target.project_id, &profile, &scope)?;
        let protected = [&*app.manager.root, &*app.manager.home];
        let files = picked
            .into_iter()
            .map(|file| {
                let path = file.into_path().map_err(|_| "attachment-path")?;
                DraftAttachment::from_file(&scope, &path, &protected).map_err(project_error)
            })
            .collect::<Result<Vec<_>, _>>()?;
        ensure_unchanged(&app, &target.project_id, &profile, &scope)?;
        catalog
            .add_draft_attachments(&scope, target.slot(), files)
            .map(Some)
            .map_err(project_error)
    })
    .await
    .map_err(|_| "draft-storage")?
}

#[tauri::command]
pub(super) async fn add_studio_attachments(
    handle: tauri::AppHandle,
    target: DraftTarget,
    files: Vec<BrowserAttachment>,
) -> Result<Draft, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        if files.is_empty() || files.len() > MAX_FILE_BATCH {
            return Err("attachment-limit");
        }
        let total = files.iter().map(|file| file.data.len()).sum::<usize>();
        if total > MAX_ATTACHMENT_INPUT.div_ceil(3) * 4 + MAX_FILE_BATCH * 4 {
            return Err("attachment-limit");
        }
        let app = handle.state::<App>();
        let _limit = app.studio_folder_picker.try_lock().map_err(|_| "busy")?;
        let (profile, scope, catalog) = target.resolve(&app)?;
        let files = files
            .into_iter()
            .map(|file| {
                DraftAttachment::from_browser(&file.name, &file.data).map_err(project_error)
            })
            .collect::<Result<Vec<_>, _>>()?;
        ensure_unchanged(&app, &target.project_id, &profile, &scope)?;
        catalog
            .add_draft_attachments(&scope, target.slot(), files)
            .map_err(project_error)
    })
    .await
    .map_err(|_| "draft-storage")?
}

#[tauri::command]
pub(super) async fn remove_studio_attachment(
    handle: tauri::AppHandle,
    target: DraftTarget,
    attachment_id: String,
) -> Result<Draft, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, scope, catalog) = target.resolve(&handle.state::<App>())?;
        catalog
            .remove_draft_attachment(&scope, target.slot(), &attachment_id)
            .map_err(project_error)
    })
    .await
    .map_err(|_| "draft-storage")?
}
