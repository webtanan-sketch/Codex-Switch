#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod monitor;
#[cfg(feature = "studio-v2")]
mod studio;
#[cfg(feature = "studio-v2")]
mod studio_chat;
#[cfg(feature = "studio-v2")]
mod studio_draft;
#[cfg(feature = "studio-v2")]
mod studio_scope;
use account_core::{system, usage::UsageSnapshot, Manager, Profile, Settings};
use std::{collections::HashMap, path::PathBuf, sync::Arc};
use tauri::{Emitter, Manager as _};
use vscode_ipc::{Broadcaster, ProfileEvent};
struct App {
    manager: Manager,
    bus: Broadcaster,
    user: PathBuf,
    ipc_ready: bool,
    monitor: monitor::Monitor,
    #[cfg(feature = "studio-v2")]
    studio_probe: std::sync::Mutex<()>,
    #[cfg(feature = "studio-v2")]
    studio_folder_picker: std::sync::Mutex<()>,
    #[cfg(feature = "studio-v2")]
    studio_git: std::sync::Mutex<()>,
    #[cfg(feature = "studio-v2")]
    studio_search: std::sync::Mutex<()>,
    #[cfg(feature = "studio-v2")]
    studio_login: std::sync::Mutex<studio_scope::LoginProcess>,
    #[cfg(feature = "studio-v2")]
    studio_chat: std::sync::Mutex<studio_chat::ChatJobs>,
}
fn err(e: account_core::Error) -> String {
    e.to_string()
}
fn broadcast(app: &App, p: Option<&Profile>, kind: &str) {
    app.bus.publish(ProfileEvent {
        version: 1,
        kind: kind.into(),
        home_key: vscode_ipc::home_key(&app.manager.home),
        profile_id: p.map(|p| p.id.clone()),
        profile_name: p.map(|p| p.name.clone()),
        timestamp: account_core::now(),
    });
}
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    state: account_core::State,
    diagnostics: system::Diagnostics,
    settings: Settings,
    ipc_ready: bool,
    studio_v2_enabled: bool,
}
#[tauri::command]
fn snapshot(app: tauri::State<App>) -> Result<Snapshot, String> {
    let mut state = app.manager.state().map_err(err)?;
    // Fingerprints stay in Rust; the frontend receives no raw account identifiers.
    for p in &mut state.profiles {
        p.identity.fingerprint.clear();
    }
    Ok(Snapshot {
        state,
        diagnostics: system::diagnostics(&app.manager, &app.user).map_err(err)?,
        settings: app.manager.settings().map_err(err)?,
        ipc_ready: app.ipc_ready,
        studio_v2_enabled: cfg!(feature = "studio-v2"),
    })
}
fn refresh_tray(handle: &tauri::AppHandle) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem};
    let app = handle.state::<App>();
    let menu = Menu::new(handle)?;
    let state = app.manager.state().unwrap_or_default();
    for p in state.profiles.iter().filter(|profile| !profile.disabled) {
        let active = state.active_profile_id.as_deref() == Some(p.id.as_str());
        menu.append(&MenuItem::with_id(
            handle,
            format!("switch:{}", p.id),
            format!("{} {}", if active { "●" } else { "○" }, p.name),
            true,
            None::<&str>,
        )?)?;
        menu.append(&MenuItem::with_id(
            handle,
            format!("open:{}", p.id),
            format!("Open {} in VS Code", p.name),
            true,
            None::<&str>,
        )?)?;
    }
    menu.append(&MenuItem::with_id(
        handle,
        "manager",
        "Open Manager / تنظیمات",
        true,
        None::<&str>,
    )?)?;
    menu.append(&MenuItem::with_id(
        handle,
        "exit",
        "Exit / خروج",
        true,
        None::<&str>,
    )?)?;
    if let Some(tray) = handle.tray_by_id("manager") {
        tray.set_menu(Some(menu))?;
    }
    Ok(())
}
#[tauri::command]
async fn switch_profile(handle: tauri::AppHandle, id: String) -> Result<(), String> {
    let copy = handle.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let app = copy.state::<App>();
        let started = std::time::Instant::now();
        let result = app.manager.switch(&id);
        account_core::audit_result(
            &app.manager.root,
            "switch",
            Some(&id),
            started.elapsed(),
            &result,
        );
        let p = result.map_err(err)?;
        broadcast(&app, Some(&p), "PROFILE_CHANGED");
        let _ = refresh_tray(&copy);
        let _ = copy.emit("profiles-updated", ());
        Ok(())
    })
    .await
    .map_err(|_| "Background operation failed".to_string())?
}
#[tauri::command]
fn import_current(
    handle: tauri::AppHandle,
    app: tauri::State<App>,
    name: String,
) -> Result<(), String> {
    let p = app.manager.import_current(&name).map_err(err)?;
    broadcast(&app, Some(&p), "STATUS");
    let _ = refresh_tray(&handle);
    Ok(())
}
#[tauri::command]
fn configure_file_storage(app: tauri::State<App>) -> Result<(), String> {
    app.manager.configure_file_storage().map_err(err)
}
#[tauri::command]
fn save_settings(
    app: tauri::State<App>,
    settings: Settings,
    sms_api_key: Option<String>,
    clear_sms_key: Option<bool>,
) -> Result<(), String> {
    let key = sms_api_key.map(zeroize::Zeroizing::new);
    app.manager
        .save_settings_with_sms(
            settings,
            key.as_deref().map(String::as_str),
            clear_sms_key.unwrap_or(false),
        )
        .map_err(err)
}
fn open_code(app: &App, id: &str) -> Result<(), String> {
    let home = app.manager.prepare_isolated(id).map_err(err)?;
    let settings = app.manager.settings().map_err(err)?;
    let exe = system::resolve_vscode(settings.vscode_path.as_deref())
        .ok_or("VS Code executable was not found")?;
    let result = system::launch_vscode(&exe, &home, &app.manager.hub.join("vscode-data").join(id));
    account_core::audit(&app.manager.root, "launch", result.is_ok());
    result.map_err(err)
}
#[tauri::command]
async fn open_vscode(handle: tauri::AppHandle, id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || open_code(&handle.state::<App>(), &id))
        .await
        .map_err(|_| "VS Code setup task failed".to_string())?
}
#[tauri::command]
async fn read_profile_usage(
    handle: tauri::AppHandle,
    profile_id: String,
) -> Result<UsageSnapshot, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let app = handle.state::<App>();
        let result = app.monitor.read_profile(&app, &profile_id);
        let _ = handle.emit("usage-updated", app.monitor.dashboard());
        result
    })
    .await
    .map_err(|_| "Background operation failed".to_string())?
}
#[tauri::command]
fn read_all_profile_usage(handle: tauri::AppHandle) -> monitor::UsageDashboard {
    let dashboard = handle.state::<App>().monitor.dashboard();
    if dashboard.refresh_due() {
        let copy = handle.clone();
        tauri::async_runtime::spawn_blocking(move || copy.state::<App>().monitor.refresh(&copy));
    }
    dashboard
}
#[tauri::command]
fn test_notification(handle: tauri::AppHandle) -> Result<(), String> {
    monitor::show_notification(&handle, "اعلان آزمایشی Codex Account Manager")
}
#[tauri::command]
fn begin_login(app: tauri::State<App>) -> Result<String, String> {
    let settings = app.manager.settings().map_err(err)?;
    let exe = system::resolve_codex(settings.codex_path.as_deref())
        .ok_or("Codex native executable was not found; select codex.exe in Settings")?;
    let (id, home) = app.manager.prepare_login().map_err(err)?;
    if let Err(error) = system::launch_login(&exe, &home) {
        let _ = app.manager.cancel_profile_login(&id);
        return Err(err(error));
    }
    Ok(id)
}
#[tauri::command]
fn begin_profile_login(app: tauri::State<App>, profile_id: String) -> Result<String, String> {
    let settings = app.manager.settings().map_err(err)?;
    let exe = system::resolve_codex(settings.codex_path.as_deref())
        .ok_or("Codex native executable was not found; select codex.exe in Settings")?;
    let (login_id, home) = app
        .manager
        .prepare_profile_login(&profile_id)
        .map_err(err)?;
    if let Err(error) = system::launch_login(&exe, &home) {
        let _ = app.manager.cancel_profile_login(&login_id);
        return Err(err(error));
    }
    Ok(login_id)
}
#[tauri::command]
fn finish_profile_login(
    handle: tauri::AppHandle,
    app: tauri::State<App>,
    login_id: String,
    profile_id: String,
) -> Result<(), String> {
    let started = std::time::Instant::now();
    let result = app.manager.finish_profile_login(&login_id, &profile_id);
    account_core::audit_result(
        &app.manager.root,
        "relogin",
        Some(&profile_id),
        started.elapsed(),
        &result,
    );
    let profile = result.map_err(err)?;
    app.monitor.invalidate(&profile_id);
    broadcast(&app, Some(&profile), "PROFILE_CHANGED");
    let _ = refresh_tray(&handle);
    let _ = handle.emit("profiles-updated", ());
    Ok(())
}
#[tauri::command]
fn cancel_profile_login(app: tauri::State<App>, login_id: String) -> Result<(), String> {
    app.manager.cancel_profile_login(&login_id).map_err(err)
}
#[tauri::command]
fn set_profile_disabled(
    handle: tauri::AppHandle,
    app: tauri::State<App>,
    id: String,
    disabled: bool,
) -> Result<(), String> {
    let started = std::time::Instant::now();
    let result = app.manager.set_profile_disabled(&id, disabled);
    account_core::audit_result(
        &app.manager.root,
        "profile_toggle",
        Some(&id),
        started.elapsed(),
        &result,
    );
    result.map_err(err)?;
    #[cfg(feature = "studio-v2")]
    if disabled {
        if let Ok(jobs) = app.studio_chat.lock() {
            jobs.stop_for(&id);
        }
    }
    app.monitor.invalidate(&id);
    let _ = refresh_tray(&handle);
    let _ = handle.emit("profiles-updated", ());
    Ok(())
}
#[tauri::command]
fn open_logs(app: tauri::State<App>) -> Result<(), String> {
    let path = app.manager.root.join("logs");
    profile_vault::private_dir(&path).map_err(|error| err(error.into()))?;
    let system_root =
        std::env::var_os("SystemRoot").ok_or_else(|| err(account_core::Error::Executable))?;
    std::process::Command::new(PathBuf::from(system_root).join("explorer.exe"))
        .arg(path)
        .spawn()
        .map_err(|error| err(error.into()))?;
    Ok(())
}
#[tauri::command]
fn move_profile(
    handle: tauri::AppHandle,
    app: tauri::State<App>,
    id: String,
    direction: String,
) -> Result<(), String> {
    let up = match direction.as_str() {
        "up" => true,
        "down" => false,
        _ => return Err("Invalid priority direction".into()),
    };
    app.manager.move_profile(&id, up).map_err(err)?;
    let _ = refresh_tray(&handle);
    let _ = handle.emit("profiles-updated", ());
    Ok(())
}
#[tauri::command]
async fn send_test_sms(handle: tauri::AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        handle
            .state::<App>()
            .manager
            .send_sms("پیام آزمایشی Codex Account Manager")
            .map_err(err)
    })
    .await
    .map_err(|_| "Background operation failed".to_string())?
}
#[tauri::command]
fn finish_login(
    handle: tauri::AppHandle,
    app: tauri::State<App>,
    id: String,
    name: String,
) -> Result<(), String> {
    app.manager.finish_login(&id, &name).map_err(err)?;
    let _ = refresh_tray(&handle);
    Ok(())
}
#[tauri::command]
async fn restore_previous(handle: tauri::AppHandle) -> Result<(), String> {
    let id = handle
        .state::<App>()
        .manager
        .state()
        .map_err(err)?
        .previous_profile_id
        .ok_or("No previous profile is saved")?;
    switch_profile(handle, id).await
}
#[tauri::command]
fn recover(app: tauri::State<App>) -> Result<(), String> {
    app.manager.recover_startup().map_err(err)
}
#[tauri::command]
fn repair(app: tauri::State<App>) -> Result<(), String> {
    app.manager.repair_active().map_err(err)
}
#[tauri::command]
fn reset_state(app: tauri::State<App>) -> Result<(), String> {
    app.manager.reset_state().map_err(err)
}
fn main() {
    let builder = tauri::Builder::default();
    #[cfg(feature = "studio-v2")]
    let builder = builder.plugin(tauri_plugin_dialog::init());
    #[cfg(feature = "studio-v2")]
    let builder = builder.plugin(tauri_plugin_opener::init());
    builder
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_single_instance::init(|handle, _, _| {
            if let Some(w) = handle.get_webview_window("main") {
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .setup(|handle| {
            let user = PathBuf::from(
                std::env::var_os("USERPROFILE").ok_or("USERPROFILE is required (Windows only)")?,
            );
            let root = PathBuf::from(std::env::var_os("APPDATA").ok_or("APPDATA is required")?)
                .join("CodexAccountManager");
            let home =
                codex_auth::resolve_home(&user, std::env::var("CODEX_HOME").ok().as_deref())?;
            let manager = Manager::new(
                root,
                home,
                user.join(".codex-hub"),
                Arc::new(profile_vault::Dpapi),
            )?;
            let recovery = manager.recover_startup();
            account_core::audit(&manager.root, "startup", true);
            if recovery.is_err() {
                account_core::audit(&manager.root, "recovery", false);
            }
            let bus = Broadcaster::default();
            let ipc_ready = bus.start().is_ok();
            let app = App {
                manager: manager.clone(),
                bus,
                user,
                ipc_ready,
                monitor: monitor::Monitor::new(&manager.root),
                #[cfg(feature = "studio-v2")]
                studio_probe: std::sync::Mutex::new(()),
                #[cfg(feature = "studio-v2")]
                studio_folder_picker: std::sync::Mutex::new(()),
                #[cfg(feature = "studio-v2")]
                studio_git: std::sync::Mutex::new(()),
                #[cfg(feature = "studio-v2")]
                studio_search: std::sync::Mutex::new(()),
                #[cfg(feature = "studio-v2")]
                studio_login: std::sync::Mutex::default(),
                #[cfg(feature = "studio-v2")]
                studio_chat: std::sync::Mutex::default(),
            };
            let state = manager.state()?;
            let p = state
                .profiles
                .iter()
                .find(|p| Some(&p.id) == state.active_profile_id.as_ref());
            broadcast(&app, p, "STATUS");
            handle.manage(app);
            let mut tray =
                tauri::tray::TrayIconBuilder::with_id("manager").tooltip("Codex Account Manager");
            if let Some(icon) = handle.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.on_menu_event(|handle, event| {
                let id = event.id.as_ref();
                if id == "exit" {
                    handle.exit(0);
                } else if id == "manager" {
                    if let Some(w) = handle.get_webview_window("main") {
                        let _ = w.show();
                        let _ = w.set_focus();
                    }
                } else if let Some(profile) = id.strip_prefix("switch:") {
                    let profile = profile.to_owned();
                    let copy = handle.clone();
                    tauri::async_runtime::spawn(async move {
                        if let Err(message) = switch_profile(copy.clone(), profile).await {
                            let _ = copy.emit("operation-error", message);
                            if let Some(w) = copy.get_webview_window("main") {
                                let _ = w.show();
                                let _ = w.set_focus();
                            }
                        }
                    });
                } else if let Some(profile) = id.strip_prefix("open:") {
                    let profile = profile.to_owned();
                    let copy = handle.clone();
                    tauri::async_runtime::spawn_blocking(move || {
                        if let Err(message) = open_code(&copy.state::<App>(), &profile) {
                            let _ = copy.emit("operation-error", message);
                            if let Some(w) = copy.get_webview_window("main") {
                                let _ = w.show();
                                let _ = w.set_focus();
                            }
                        }
                    });
                }
            })
            .build(handle)?;
            refresh_tray(handle.handle())?;
            let monitor_handle = handle.handle().clone();
            std::thread::spawn(move || {
                #[cfg(feature = "studio-v2")]
                let mut next_log_prune = std::time::Instant::now();
                loop {
                    let app = monitor_handle.state::<App>();
                    #[cfg(feature = "studio-v2")]
                    if std::time::Instant::now() >= next_log_prune {
                        let _ = studio_scope::catalog(&app).prune_command_logs();
                        next_log_prune =
                            std::time::Instant::now() + std::time::Duration::from_secs(3600);
                    }
                    app.monitor.refresh(&monitor_handle);
                    std::thread::sleep(std::time::Duration::from_secs(60));
                }
            });
            let handle = handle.handle().clone();
            std::thread::spawn(move || {
                let mut observed = HashMap::new();
                loop {
                    std::thread::sleep(std::time::Duration::from_millis(800));
                    match manager.sync_files(&mut observed) {
                        Ok(true) => {
                            let _ = handle.emit("profiles-updated", ());
                        }
                        Err(account_core::Error::Busy) => (),
                        Err(_) => account_core::audit(&manager.root, "watcher", false),
                        _ => (),
                    }
                }
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            snapshot,
            #[cfg(feature = "studio-v2")]
            studio::check_studio_runtime,
            #[cfg(feature = "studio-v2")]
            studio::choose_studio_project,
            #[cfg(feature = "studio-v2")]
            studio::list_studio_projects,
            #[cfg(feature = "studio-v2")]
            studio_scope::read_studio_project_profile,
            #[cfg(feature = "studio-v2")]
            studio_scope::remember_studio_project_profile,
            #[cfg(feature = "studio-v2")]
            studio_scope::studio_scope_status,
            #[cfg(feature = "studio-v2")]
            studio_scope::authorize_studio_scope,
            #[cfg(feature = "studio-v2")]
            studio_scope::begin_studio_login,
            #[cfg(feature = "studio-v2")]
            studio_scope::list_studio_threads,
            #[cfg(feature = "studio-v2")]
            studio_scope::list_codex_threads,
            #[cfg(feature = "studio-v2")]
            studio_scope::studio_thread_history,
            #[cfg(feature = "studio-v2")]
            studio_scope::read_codex_thread_history,
            #[cfg(feature = "studio-v2")]
            studio_scope::list_studio_skills,
            #[cfg(feature = "studio-v2")]
            studio_scope::list_studio_models,
            #[cfg(feature = "studio-v2")]
            studio_scope::inspect_studio_configuration,
            #[cfg(feature = "studio-v2")]
            studio_scope::read_studio_token_ledger,
            #[cfg(feature = "studio-v2")]
            studio_chat::start_studio_chat,
            #[cfg(feature = "studio-v2")]
            studio_chat::list_studio_recoveries,
            #[cfg(feature = "studio-v2")]
            studio_chat::mark_studio_recovery_reviewed,
            #[cfg(feature = "studio-v2")]
            studio_chat::read_studio_chat,
            #[cfg(feature = "studio-v2")]
            studio_chat::list_studio_active_runs,
            #[cfg(feature = "studio-v2")]
            studio_chat::read_studio_resources,
            #[cfg(feature = "studio-v2")]
            studio_chat::list_studio_command_logs,
            #[cfg(feature = "studio-v2")]
            studio_chat::read_studio_command_log,
            #[cfg(feature = "studio-v2")]
            studio_chat::steer_studio_chat,
            #[cfg(feature = "studio-v2")]
            studio_chat::list_studio_steering,
            #[cfg(feature = "studio-v2")]
            studio_chat::mark_studio_steering_reviewed,
            #[cfg(feature = "studio-v2")]
            studio_chat::stop_studio_chat,
            #[cfg(feature = "studio-v2")]
            studio_chat::resolve_studio_approval,
            #[cfg(feature = "studio-v2")]
            studio_draft::read_studio_draft,
            #[cfg(feature = "studio-v2")]
            studio_draft::save_studio_draft,
            #[cfg(feature = "studio-v2")]
            studio_draft::stage_studio_workflow_draft,
            #[cfg(feature = "studio-v2")]
            studio_draft::defer_studio_draft,
            #[cfg(feature = "studio-v2")]
            studio_draft::list_studio_deferred_drafts,
            #[cfg(feature = "studio-v2")]
            studio_draft::cancel_studio_deferred_draft,
            #[cfg(feature = "studio-v2")]
            studio_draft::choose_studio_attachments,
            #[cfg(feature = "studio-v2")]
            studio_draft::add_studio_attachments,
            #[cfg(feature = "studio-v2")]
            studio_draft::remove_studio_attachment,
            #[cfg(feature = "studio-v2")]
            studio::open_studio_project,
            #[cfg(feature = "studio-v2")]
            studio::read_studio_workflow,
            #[cfg(feature = "studio-v2")]
            studio::read_studio_project_memory,
            #[cfg(feature = "studio-v2")]
            studio::save_studio_project_memory,
            #[cfg(feature = "studio-v2")]
            studio::save_studio_workflow,
            #[cfg(feature = "studio-v2")]
            studio::list_studio_workflow_handoffs,
            #[cfg(feature = "studio-v2")]
            studio::current_studio_workflow_handoffs,
            #[cfg(feature = "studio-v2")]
            studio::list_studio_workflow_archive,
            #[cfg(feature = "studio-v2")]
            studio::prune_studio_workflow_archive,
            #[cfg(feature = "studio-v2")]
            studio::record_studio_workflow_handoff,
            #[cfg(feature = "studio-v2")]
            studio::list_studio_project_changes,
            #[cfg(feature = "studio-v2")]
            studio::read_studio_project_patch,
            #[cfg(feature = "studio-v2")]
            studio::search_studio_project,
            read_profile_usage,
            read_all_profile_usage,
            switch_profile,
            import_current,
            configure_file_storage,
            save_settings,
            open_vscode,
            begin_login,
            begin_profile_login,
            finish_profile_login,
            cancel_profile_login,
            move_profile,
            set_profile_disabled,
            open_logs,
            send_test_sms,
            test_notification,
            finish_login,
            restore_previous,
            recover,
            repair,
            reset_state
        ])
        .run(tauri::generate_context!())
        .expect("Codex Account Manager could not start");
}
