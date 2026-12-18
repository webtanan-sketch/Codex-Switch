use crate::{studio::project_error, App};
use account_core::{system, Profile};
use codex_runtime::{ProbeError, ProjectThreads, ThreadHistory};
use serde::Serialize;
use std::path::Path;
use std::{path::PathBuf, process::Child};
use tauri::Manager as _;
use workspace_core::{AccountStatus, Catalog, RuntimeScope};

struct RunningLogin {
    profile: String,
    child: Child,
}

#[derive(Default)]
pub(super) struct LoginProcess(Option<RunningLogin>);

impl LoginProcess {
    pub(super) fn pending(&mut self) -> Result<Option<&str>, &'static str> {
        if let Some(login) = &mut self.0 {
            if login.child.try_wait().map_err(|_| "login")?.is_some() {
                self.0 = None;
            }
        }
        Ok(self.0.as_ref().map(|login| login.profile.as_str()))
    }
}

impl Drop for LoginProcess {
    fn drop(&mut self) {
        if let Some(login) = &mut self.0 {
            let _ = login.child.kill();
            let _ = login.child.wait();
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum ScopeStatus {
    Unbound,
    SigningIn,
    #[serde(untagged)]
    Account(AccountStatus),
}

pub(super) fn enabled_profile(app: &App, id: &str) -> Result<Profile, &'static str> {
    app.manager
        .state()
        .map_err(|_| "storage")?
        .profiles
        .into_iter()
        .find(|profile| profile.id == id && !profile.disabled)
        .ok_or("profile")
}

pub(super) fn catalog(app: &App) -> Catalog {
    Catalog::new(&app.manager.root)
}

fn status(scope: &RuntimeScope, profile: &Profile) -> Result<AccountStatus, &'static str> {
    scope
        .account_status(&profile.identity.fingerprint)
        .map_err(project_error)
}

pub(super) fn executable(app: &App) -> Result<PathBuf, &'static str> {
    let settings = app.manager.settings().map_err(|_| "settings")?;
    system::resolve_codex(settings.codex_path.as_deref()).ok_or("missing")
}

pub(super) fn ready_scope(
    app: &App,
    project: &str,
    profile: &Profile,
) -> Result<RuntimeScope, &'static str> {
    let scope = catalog(app)
        .authorized_scope(project, &profile.id)
        .map_err(project_error)?
        .ok_or("scope")?;
    if status(&scope, profile)? != AccountStatus::Ready {
        return Err("account");
    }
    Ok(scope)
}

fn codex_home_scope(
    app: &App,
    project: &str,
    profile: &Profile,
) -> Result<RuntimeScope, &'static str> {
    let scoped = ready_scope(app, project, profile)?;
    let scope = RuntimeScope {
        id: format!("{}:codex-home", scoped.id),
        project_folder: scoped.project_folder,
        home: app.manager.home.clone(),
    };
    if status(&scope, profile)? != AccountStatus::Ready {
        return Err("native-account");
    }
    Ok(scope)
}

pub(super) fn ensure_unchanged(
    app: &App,
    project: &str,
    profile: &Profile,
    scope: &RuntimeScope,
) -> Result<(), &'static str> {
    let current_profile = enabled_profile(app, &profile.id)?;
    let current = ready_scope(app, project, &current_profile)?;
    if current.id != scope.id
        || current.project_folder != scope.project_folder
        || current.home != scope.home
        || current_profile.identity.fingerprint != profile.identity.fingerprint
    {
        return Err("scope");
    }
    Ok(())
}

pub(super) fn require_owned_thread(
    catalog: &Catalog,
    scope: &RuntimeScope,
    thread: &str,
) -> Result<(), &'static str> {
    let owned = catalog
        .owned_threads(scope, [thread])
        .map_err(project_error)?;
    if !owned.contains(thread) {
        return Err("scope");
    }
    Ok(())
}

pub(super) fn runtime_error(error: ProbeError) -> &'static str {
    match error {
        ProbeError::Executable => "missing",
        ProbeError::Unsupported => "unsupported",
        ProbeError::Timeout => "timeout",
        ProbeError::Scope => "scope",
        ProbeError::Policy | ProbeError::ServerRequest => "policy",
        ProbeError::Input => "input",
        ProbeError::Checkpoint => "checkpoint",
        ProbeError::ThreadBusy | ProbeError::RuntimeBusy => "turn-busy",
        ProbeError::SkillUnavailable => "skill-unavailable",
        ProbeError::SkillConsent => "skill-consent",
        ProbeError::ModelUnavailable => "model-unavailable",
        _ => "connection",
    }
}

#[tauri::command]
pub(super) async fn read_studio_project_profile(
    handle: tauri::AppHandle,
    project_id: String,
) -> Result<Option<String>, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let app = handle.state::<App>();
        catalog(&app)
            .project_default_profile(&project_id)
            .map_err(project_error)
    })
    .await
    .map_err(|_| "storage")?
}

#[tauri::command]
pub(super) async fn remember_studio_project_profile(
    handle: tauri::AppHandle,
    project_id: String,
    profile_id: String,
) -> Result<bool, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let app = handle.state::<App>();
        let profile = enabled_profile(&app, &profile_id)?;
        catalog(&app)
            .remember_project_profile(&project_id, &profile.id)
            .map_err(project_error)
    })
    .await
    .map_err(|_| "storage")?
}

#[tauri::command]
pub(super) async fn studio_scope_status(
    handle: tauri::AppHandle,
    project_id: String,
    profile_id: String,
) -> Result<ScopeStatus, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let app = handle.state::<App>();
        let profile = enabled_profile(&app, &profile_id)?;
        let Some(scope) = catalog(&app)
            .authorized_scope(&project_id, &profile.id)
            .map_err(project_error)?
        else {
            return Ok(ScopeStatus::Unbound);
        };
        let mut login = app.studio_login.try_lock().map_err(|_| "busy")?;
        if login.pending()? == Some(profile.id.as_str()) {
            return Ok(ScopeStatus::SigningIn);
        }
        Ok(ScopeStatus::Account(status(&scope, &profile)?))
    })
    .await
    .map_err(|_| "storage")?
}

#[tauri::command]
pub(super) async fn authorize_studio_scope(
    handle: tauri::AppHandle,
    project_id: String,
    profile_id: String,
) -> Result<ScopeStatus, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let app = handle.state::<App>();
        let mut login = app.studio_login.try_lock().map_err(|_| "busy")?;
        let profile = enabled_profile(&app, &profile_id)?;
        let catalog = catalog(&app);
        let scope = catalog
            .authorize_scope(&project_id, &profile.id)
            .map_err(project_error)?;
        if !catalog
            .remember_project_profile(&project_id, &profile.id)
            .map_err(project_error)?
        {
            return Err("scope");
        }
        if login.pending()? == Some(profile.id.as_str()) {
            return Ok(ScopeStatus::SigningIn);
        }
        Ok(ScopeStatus::Account(status(&scope, &profile)?))
    })
    .await
    .map_err(|_| "storage")?
}

#[tauri::command]
pub(super) async fn begin_studio_login(
    handle: tauri::AppHandle,
    project_id: String,
    profile_id: String,
    renew: Option<bool>,
) -> Result<ScopeStatus, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let app = handle.state::<App>();
        let mut login = app.studio_login.try_lock().map_err(|_| "busy")?;
        let profile = enabled_profile(&app, &profile_id)?;
        {
            let jobs = app.studio_chat.lock().map_err(|_| "storage")?;
            if jobs.running_for(&profile.id)? {
                return Err("turn-busy");
            }
        }
        crate::studio_chat::retire_profile_runtime(&app, &profile.id)?;
        let scope = catalog(&app)
            .authorized_scope(&project_id, &profile.id)
            .map_err(project_error)?
            .ok_or("scope")?;
        if let Some(owner) = login.pending()? {
            return if owner == profile.id {
                Ok(ScopeStatus::SigningIn)
            } else {
                Err("login-busy")
            };
        }
        if status(&scope, &profile)? == AccountStatus::Ready && !renew.unwrap_or(false) {
            return Ok(ScopeStatus::Account(AccountStatus::Ready));
        }
        let child =
            system::start_studio_login(&executable(&app)?, &scope.home).map_err(|_| "login")?;
        login.0 = Some(RunningLogin {
            profile: profile.id,
            child,
        });
        Ok(ScopeStatus::SigningIn)
    })
    .await
    .map_err(|_| "login")?
}

#[tauri::command]
pub(super) async fn list_studio_threads(
    handle: tauri::AppHandle,
    project_id: String,
    profile_id: String,
    cursor: Option<String>,
    search_term: Option<String>,
) -> Result<ProjectThreads, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let app = handle.state::<App>();
        read_scoped(
            &app,
            &project_id,
            &profile_id,
            |catalog, profile, scope, exe| {
                let mut page = if let Some(page) = crate::studio_chat::with_idle_runtime(
                    &app,
                    &project_id,
                    &profile_id,
                    &profile.identity.fingerprint,
                    scope,
                    |session| {
                        session.list_project_threads_page(cursor.as_deref(), search_term.as_deref())
                    },
                )? {
                    page
                } else {
                    codex_runtime::list_project_threads_page(
                        exe,
                        &scope.home,
                        &scope.project_folder,
                        cursor.as_deref(),
                        search_term.as_deref(),
                    )
                    .map_err(runtime_error)?
                };
                let owned = catalog
                    .owned_threads(scope, page.threads.iter().map(|thread| thread.id.as_str()))
                    .map_err(project_error)?;
                page.threads.retain(|thread| owned.contains(&thread.id));
                Ok(page)
            },
        )
    })
    .await
    .map_err(|_| "connection")?
}

#[tauri::command]
pub(super) async fn list_codex_threads(
    handle: tauri::AppHandle,
    project_id: String,
    profile_id: String,
    cursor: Option<String>,
    search_term: Option<String>,
) -> Result<ProjectThreads, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let app = handle.state::<App>();
        read_native_scoped(&app, &project_id, &profile_id, |scope, exe| {
            codex_runtime::list_current_account_threads_page(
                exe,
                &scope.home,
                &scope.project_folder,
                cursor.as_deref(),
                search_term.as_deref(),
            )
            .map_err(runtime_error)
        })
    })
    .await
    .map_err(|_| "connection")?
}

#[tauri::command]
pub(super) async fn read_codex_thread_history(
    handle: tauri::AppHandle,
    project_id: String,
    profile_id: String,
    thread_id: String,
    cursor: Option<String>,
) -> Result<ThreadHistory, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let app = handle.state::<App>();
        read_native_scoped(&app, &project_id, &profile_id, |scope, exe| {
            codex_runtime::read_current_account_project_history(
                exe,
                &scope.home,
                &scope.project_folder,
                &thread_id,
                cursor.as_deref(),
            )
            .map_err(runtime_error)
        })
    })
    .await
    .map_err(|_| "connection")?
}

#[tauri::command]
pub(super) async fn studio_thread_history(
    handle: tauri::AppHandle,
    project_id: String,
    profile_id: String,
    thread_id: String,
    cursor: Option<String>,
) -> Result<ThreadHistory, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let app = handle.state::<App>();
        read_scoped(
            &app,
            &project_id,
            &profile_id,
            |catalog, profile, scope, exe| {
                require_owned_thread(catalog, scope, &thread_id)?;
                if let Some(history) = crate::studio_chat::read_history_on_runtime(
                    &app,
                    &project_id,
                    &profile_id,
                    &profile.identity.fingerprint,
                    scope,
                    &thread_id,
                    cursor.as_deref(),
                )? {
                    return Ok(history);
                }
                codex_runtime::read_project_history(
                    exe,
                    &scope.home,
                    &scope.project_folder,
                    &thread_id,
                    cursor.as_deref(),
                )
                .map_err(runtime_error)
            },
        )
    })
    .await
    .map_err(|_| "connection")?
}

#[tauri::command]
pub(super) async fn list_studio_models(
    handle: tauri::AppHandle,
    project_id: String,
    profile_id: String,
) -> Result<codex_runtime::ModelCatalog, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let app = handle.state::<App>();
        read_scoped(&app, &project_id, &profile_id, |_, profile, scope, exe| {
            if let Some(models) = crate::studio_chat::with_idle_runtime(
                &app,
                &project_id,
                &profile_id,
                &profile.identity.fingerprint,
                scope,
                |session| session.list_project_models(),
            )? {
                return Ok(models);
            }
            codex_runtime::list_project_models(exe, &scope.home, &scope.project_folder)
                .map_err(runtime_error)
        })
    })
    .await
    .map_err(|_| "connection")?
}

#[tauri::command]
pub(super) async fn list_studio_skills(
    handle: tauri::AppHandle,
    project_id: String,
    profile_id: String,
) -> Result<codex_runtime::ProjectSkills, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let app = handle.state::<App>();
        read_scoped(&app, &project_id, &profile_id, |_, profile, scope, exe| {
            if let Some(skills) = crate::studio_chat::with_idle_runtime(
                &app,
                &project_id,
                &profile_id,
                &profile.identity.fingerprint,
                scope,
                |session| session.list_project_skills(),
            )? {
                return Ok(skills);
            }
            codex_runtime::list_project_skills(exe, &scope.home, &scope.project_folder)
                .map_err(runtime_error)
        })
    })
    .await
    .map_err(|_| "connection")?
}

#[tauri::command]
pub(super) async fn inspect_studio_configuration(
    handle: tauri::AppHandle,
    project_id: String,
    profile_id: String,
) -> Result<codex_runtime::ConfigurationReport, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let app = handle.state::<App>();
        read_scoped(&app, &project_id, &profile_id, |_, profile, scope, exe| {
            if let Some(configuration) = crate::studio_chat::with_idle_runtime(
                &app,
                &project_id,
                &profile_id,
                &profile.identity.fingerprint,
                scope,
                |session| session.inspect_configuration(),
            )? {
                return Ok(configuration);
            }
            codex_runtime::inspect_project_configuration(exe, &scope.home, &scope.project_folder)
                .map_err(runtime_error)
        })
    })
    .await
    .map_err(|_| "connection")?
}

#[tauri::command]
pub(super) async fn read_studio_token_ledger(
    handle: tauri::AppHandle,
    project_id: String,
    profile_id: String,
    thread_id: Option<String>,
) -> Result<workspace_core::TokenLedger, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let app = handle.state::<App>();
        let profile = enabled_profile(&app, &profile_id)?;
        let scope = ready_scope(&app, &project_id, &profile)?;
        let catalog = catalog(&app);
        if let Some(thread) = thread_id.as_deref() {
            require_owned_thread(&catalog, &scope, thread)?;
        }
        let ledger = catalog
            .token_ledger(&scope, thread_id.as_deref())
            .map_err(project_error)?;
        ensure_unchanged(&app, &project_id, &profile, &scope)?;
        Ok(ledger)
    })
    .await
    .map_err(|_| "storage")?
}

fn read_scoped<T>(
    app: &App,
    project_id: &str,
    profile_id: &str,
    read: impl FnOnce(&Catalog, &Profile, &RuntimeScope, &Path) -> Result<T, &'static str>,
) -> Result<T, &'static str> {
    let mut login = app.studio_login.try_lock().map_err(|_| "busy")?;
    if app
        .studio_chat
        .lock()
        .map_err(|_| "storage")?
        .running_for(profile_id)?
    {
        return Err("turn-busy");
    }
    if login.pending()? == Some(profile_id) {
        return Err("login-busy");
    }
    let profile = enabled_profile(app, profile_id)?;
    let scope = ready_scope(app, project_id, &profile)?;
    ensure_unchanged(app, project_id, &profile, &scope)?;
    let result = read(&catalog(app), &profile, &scope, &executable(app)?)?;
    ensure_unchanged(app, project_id, &profile, &scope)?;
    Ok(result)
}

fn read_native_scoped<T>(
    app: &App,
    project_id: &str,
    profile_id: &str,
    read: impl FnOnce(&RuntimeScope, &Path) -> Result<T, &'static str>,
) -> Result<T, &'static str> {
    let mut login = app.studio_login.try_lock().map_err(|_| "busy")?;
    if app
        .studio_chat
        .lock()
        .map_err(|_| "storage")?
        .running_for(profile_id)?
    {
        return Err("turn-busy");
    }
    if login.pending()? == Some(profile_id) {
        return Err("login-busy");
    }
    let profile = enabled_profile(app, profile_id)?;
    let scope = codex_home_scope(app, project_id, &profile)?;
    let result = read(&scope, &executable(app)?)?;
    let current = codex_home_scope(app, project_id, &enabled_profile(app, profile_id)?)?;
    if current.id != scope.id
        || current.project_folder != scope.project_folder
        || current.home != scope.home
    {
        return Err("scope");
    }
    Ok(result)
}
