use crate::App;
use tauri::Manager as _;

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
