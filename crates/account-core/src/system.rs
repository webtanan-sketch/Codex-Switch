//! Windows process integration kept behind a small adapter.
use crate::*;
use std::{
    fs::File,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub fn validate_exe(path: &Path) -> Result<()> {
    if !path.is_absolute()
        || !path.is_file()
        || !path
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("exe"))
    {
        return Err(Error::Executable);
    }
    Ok(())
}
pub fn discover_vscode() -> Option<PathBuf> {
    for key in ["LOCALAPPDATA", "ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(base) = std::env::var_os(key) {
            for suffix in [
                "Programs/Microsoft VS Code/Code.exe",
                "Microsoft VS Code/Code.exe",
                "Programs/Microsoft VS Code Insiders/Code - Insiders.exe",
                "Microsoft VS Code Insiders/Code - Insiders.exe",
            ] {
                let path = PathBuf::from(&base).join(suffix);
                if path.is_file() {
                    return Some(path);
                }
            }
        }
    }
    for dir in path_dirs() {
        for (cli, launcher) in [
            ("code.cmd", "Code.exe"),
            ("code-insiders.cmd", "Code - Insiders.exe"),
        ] {
            if dir.join(cli).is_file() {
                if let Some(exe) = dir
                    .parent()
                    .and_then(|root| existing_exe(root.join(launcher)))
                {
                    return Some(exe);
                }
            }
        }
    }
    None
}
fn path_dirs() -> Vec<PathBuf> {
    std::env::var_os("PATH")
        .map(|path| {
            std::env::split_paths(&path)
                .filter(|path| path.is_absolute())
                .collect()
        })
        .unwrap_or_default()
}
fn existing_exe(path: PathBuf) -> Option<PathBuf> {
    validate_exe(&path).is_ok().then_some(path)
}
pub fn resolve_vscode(configured: Option<&str>) -> Option<PathBuf> {
    configured
        .and_then(|path| existing_exe(PathBuf::from(path)))
        .or_else(discover_vscode)
}
pub fn resolve_codex(configured: Option<&str>) -> Option<PathBuf> {
    configured
        .and_then(|path| existing_exe(PathBuf::from(path)))
        .or_else(discover_codex)
}
pub fn discover_codex() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("CODEX_INSTALL_DIR")
        .map(PathBuf::from)
        .and_then(|dir| existing_exe(dir.join("codex.exe")))
    {
        return Some(path);
    }
    let dirs = path_dirs();
    if let Some(path) = dirs
        .iter()
        .find_map(|dir| existing_exe(dir.join("codex.exe")))
    {
        return Some(path);
    }
    // The official standalone installer makes this directory a junction.
    if let Some(path) = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .and_then(|dir| existing_exe(dir.join("Programs/OpenAI/Codex/bin/codex.exe")))
    {
        return Some(path);
    }
    let npm_dir = std::env::var_os("APPDATA").map(|dir| PathBuf::from(dir).join("npm"));
    if let Some(path) = dirs
        .iter()
        .chain(npm_dir.iter())
        .find_map(|dir| find_npm_codex(&dir.join("node_modules/@openai")))
    {
        return Some(path);
    }
    let user = PathBuf::from(std::env::var_os("USERPROFILE")?);
    discover_extension_codex(&user)
}

fn windows_targets() -> [(&'static str, &'static str, &'static str); 2] {
    let x64 = ("win32-x64", "x86_64-pc-windows-msvc", "windows-x86_64");
    let arm = ("win32-arm64", "aarch64-pc-windows-msvc", "windows-aarch64");
    if cfg!(target_arch = "aarch64")
        || std::env::var("PROCESSOR_ARCHITEW6432")
            .is_ok_and(|arch| arch.eq_ignore_ascii_case("ARM64"))
    {
        [arm, x64]
    } else {
        [x64, arm]
    }
}
fn find_npm_codex(scope: &Path) -> Option<PathBuf> {
    // Resolve npm shims to the native binary. The latest and legacy packages
    // arrange their platform binary differently.
    for (platform, target, _) in windows_targets() {
        let platform_package = format!("codex-{platform}");
        for dir in [
            scope.join(&platform_package),
            scope
                .join("codex/node_modules/@openai")
                .join(&platform_package),
            scope.join("codex"),
        ] {
            for suffix in ["bin", "codex"] {
                if let Some(exe) = existing_exe(
                    dir.join("vendor")
                        .join(target)
                        .join(suffix)
                        .join("codex.exe"),
                ) {
                    return Some(exe);
                }
            }
        }
    }
    None
}

fn discover_extension_codex(user: &Path) -> Option<PathBuf> {
    let mut latest = None;
    for folder in [".vscode/extensions", ".vscode-insiders/extensions"] {
        let root = user.join(folder);
        let Ok(entries) = std::fs::read_dir(&root) else {
            continue;
        };
        let obsolete = std::fs::read(root.join(".obsolete"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
            .unwrap_or_default();
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name) = name
                .to_str()
                .filter(|name| name.starts_with("openai.chatgpt-"))
            else {
                continue;
            };
            if obsolete.get(name).and_then(serde_json::Value::as_bool) == Some(true) {
                continue;
            }
            let path = entry.path();
            let Some(version) = codex_extension_manifest(&path)
                .and_then(|manifest| extension_version(manifest["version"].as_str()?))
            else {
                continue;
            };
            let exe = windows_targets().into_iter().find_map(|(_, _, target)| {
                existing_exe(path.join("bin").join(target).join("codex.exe"))
            });
            if let Some(exe) = exe {
                if latest
                    .as_ref()
                    .is_none_or(|(current, _)| version > *current)
                {
                    latest = Some((version, exe));
                }
            }
        }
    }
    latest.map(|(_, exe)| exe)
}
fn extension_version(version: &str) -> Option<(u32, u32, u32)> {
    let mut parts = version.split('.');
    Some((
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    ))
}
pub(crate) fn clean_env(cmd: &mut Command) {
    // Authentication overrides would defeat profile selection in the child process.
    for key in [
        "OPENAI_API_KEY",
        "CODEX_API_KEY",
        "CODEX_ACCESS_TOKEN",
        "OPENAI_ACCESS_TOKEN",
        "OPENAI_IDENTITY_TOKEN_FILE",
        "OPENAI_FEDERATION_ISSUER",
        // Code.exe must start Electron's GUI, not inherit the caller's Node host.
        "ELECTRON_RUN_AS_NODE",
        "ELECTRON_NO_ASAR",
        "NODE_OPTIONS",
        "NODE_PATH",
        "VSCODE_IPC_HOOK_CLI",
        "VSCODE_PID",
        "VSCODE_CWD",
    ] {
        cmd.env_remove(key);
    }
}
const CODEX_EXTENSION: &str = "openai.chatgpt";
fn editor_command(exe: &Path, home: &Path, data: &Path, extensions: &Path) -> Command {
    let mut cmd = Command::new(exe);
    clean_env(&mut cmd);
    // A terminal opened by VS Code can inherit routing to the original instance.
    cmd.env_remove("VSCODE_DEV")
        .env_remove("VSCODE_IPC_HOOK_CLI")
        .env_remove("ELECTRON_RUN_AS_NODE")
        .env("CODEX_HOME", home)
        .arg("--user-data-dir")
        .arg(data)
        .arg("--extensions-dir")
        .arg(extensions);
    cmd
}
fn codex_install_command(
    exe: &Path,
    home: &Path,
    data: &Path,
    extensions: &Path,
) -> Option<Command> {
    if codex_installed(extensions) {
        return None;
    }
    let cli = exe.parent()?.join("resources/app/out/cli.js");
    if !cli.is_file() {
        return None;
    }
    let mut cmd = Command::new(exe);
    clean_env(&mut cmd);
    cmd.env_remove("VSCODE_DEV")
        .env_remove("VSCODE_IPC_HOOK_CLI")
        .env("ELECTRON_RUN_AS_NODE", "1")
        .env("CODEX_HOME", home)
        .arg(cli)
        .arg("--user-data-dir")
        .arg(data)
        .arg("--extensions-dir")
        .arg(extensions)
        .arg("--install-extension")
        .arg(CODEX_EXTENSION)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    }
    Some(cmd)
}
fn try_install_codex_extension(exe: &Path, home: &Path, data: &Path, extensions: &Path) {
    // Extension setup is best-effort. It must not keep an account's editor window from opening.
    if let Some(mut command) = codex_install_command(exe, home, data, extensions) {
        let _ = command.spawn();
    }
}
fn codex_installed(extensions: &Path) -> bool {
    std::fs::read_dir(extensions)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| codex_extension_manifest(&entry.path()).is_some())
}
fn codex_extension_manifest(root: &Path) -> Option<serde_json::Value> {
    let bytes = std::fs::read(root.join("package.json")).ok()?;
    let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    (value["publisher"].as_str()?.eq_ignore_ascii_case("openai")
        && value["name"].as_str()? == "chatgpt")
        .then_some(value)
}
pub fn launch_vscode(exe: &Path, home: &Path, data: &Path) -> Result<()> {
    validate_exe(exe)?;
    profile_vault::private_dir(data)?;
    let extensions = data.join("extensions");
    profile_vault::private_dir(&extensions)?;
    let mut child = editor_command(exe, home, data, &extensions)
        .arg("--new-window")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    // Spawn success alone used to report a window even when Electron exited
    // immediately (for example, after inheriting ELECTRON_RUN_AS_NODE).
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(800);
    while std::time::Instant::now() < deadline {
        if let Some(status) = child.try_wait()? {
            if !status.success() {
                return Err(Error::Launch);
            }
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    // Provision Codex only after the editor has started. Marketplace or installer
    // failures are best-effort and must never prevent the requested window opening.
    try_install_codex_extension(exe, home, data, &extensions);
    Ok(())
}
fn login_command(exe: &Path, home: &Path) -> Result<Command> {
    validate_exe(exe)?;
    let mut cmd = Command::new(exe);
    clean_env(&mut cmd);
    cmd.env("CODEX_HOME", home)
        .args(["-c", "cli_auth_credentials_store=\"file\"", "login"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(windows_sys::Win32::System::Threading::CREATE_NEW_CONSOLE);
    }
    Ok(cmd)
}

pub fn launch_login(exe: &Path, home: &Path) -> Result<()> {
    login_command(exe, home)?.spawn()?;
    Ok(())
}

pub fn start_studio_login(exe: &Path, home: &Path) -> Result<std::process::Child> {
    Ok(login_command(exe, home)?.current_dir(home).spawn()?)
}
pub fn guard_auth(path: &Path) -> Result<Option<File>> {
    if !path.exists() {
        return Ok(None);
    }
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_DELETE, FILE_SHARE_READ};
        options.share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE);
    }
    Ok(Some(
        options.open(path).map_err(|_| Error::ConcurrentWrite)?,
    ))
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostics {
    pub windows: bool,
    pub home: String,
    pub auth_present: bool,
    pub config_present: bool,
    pub storage: codex_auth::CredentialStore,
    pub vscode_path: Option<String>,
    pub codex_path: Option<String>,
    pub legacy_maintenance_present: bool,
    pub legacy_profiles_present: bool,
    pub recovery_pending: bool,
}
pub fn diagnostics(manager: &Manager, user: &Path) -> Result<Diagnostics> {
    let settings = manager.settings()?;
    Ok(Diagnostics {
        windows: cfg!(windows),
        home: manager.home.display().to_string(),
        auth_present: manager.home.join("auth.json").is_file(),
        config_present: manager.home.join("config.toml").is_file(),
        storage: manager.storage()?,
        vscode_path: resolve_vscode(settings.vscode_path.as_deref())
            .map(|path| path.display().to_string()),
        codex_path: resolve_codex(settings.codex_path.as_deref())
            .map(|path| path.display().to_string()),
        legacy_maintenance_present: user.join(".codex-switch/maintenance/v1").exists(),
        legacy_profiles_present: user.join(".codex-switch/profiles.json").is_file()
            && user.join(".codex-switch/profiles").is_dir(),
        recovery_pending: manager.root.join("transaction.json").exists(),
    })
}

#[cfg(test)]
mod editor_tests {
    use super::*;
    #[test]
    fn finds_current_native_npm_layout_and_the_latest_non_obsolete_extension() {
        let dir = tempfile::tempdir().unwrap();
        let (platform, target, extension_target) = windows_targets()[0];
        let npm = dir.path().join("npm/node_modules/@openai");
        let exe = npm.join(format!("codex-{platform}/vendor/{target}/bin/codex.exe"));
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        std::fs::write(&exe, []).unwrap();
        assert_eq!(find_npm_codex(&npm), Some(exe));
        let extensions = dir.path().join(".vscode/extensions");
        for version in ["26.1119.5", "26.1119.10", "26.1120.1"] {
            let root = extensions.join(format!("openai.chatgpt-{version}-{platform}"));
            let native = root.join("bin").join(extension_target);
            std::fs::create_dir_all(&native).unwrap();
            std::fs::write(native.join("codex.exe"), []).unwrap();
            std::fs::write(
                root.join("package.json"),
                serde_json::json!({
                    "publisher": "openai", "name": "chatgpt", "version": version
                })
                .to_string(),
            )
            .unwrap();
        }
        std::fs::write(
            extensions.join(".obsolete"),
            format!(r#"{{"openai.chatgpt-26.1120.1-{platform}":true}}"#),
        )
        .unwrap();
        let discovered = discover_extension_codex(dir.path()).unwrap();
        assert!(discovered
            .starts_with(extensions.join(format!("openai.chatgpt-26.1119.10-{platform}"))));
    }
    #[test]
    fn installation_is_checked_by_manifest_not_folder_name() {
        let dir = tempfile::tempdir().unwrap();
        let extension = dir.path().join("openai.chatgpt-fake");
        std::fs::create_dir(&extension).unwrap();
        assert!(!codex_installed(dir.path()));
        std::fs::write(
            extension.join("package.json"),
            br#"{"publisher":"other","name":"chatgpt"}"#,
        )
        .unwrap();
        assert!(!codex_installed(dir.path()));
        std::fs::write(
            extension.join("package.json"),
            br#"{"publisher":"OpenAI","name":"chatgpt"}"#,
        )
        .unwrap();
        assert!(codex_installed(dir.path()));
    }
    #[test]
    fn missing_extension_installer_does_not_block_setup_or_touch_authentication() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("Code.exe");
        let home = dir.path().join("home");
        std::fs::create_dir(&home).unwrap();
        let auth = home.join("auth.json");
        std::fs::write(&auth, b"TEST_ONLY_UNCHANGED").unwrap();
        let data = dir.path().join("data");
        let extensions = data.join("extensions");
        profile_vault::private_dir(&extensions).unwrap();
        assert!(codex_install_command(&exe, &home, &data, &extensions).is_none());
        try_install_codex_extension(&exe, &home, &data, &extensions);
        assert_eq!(std::fs::read(auth).unwrap(), b"TEST_ONLY_UNCHANGED");
    }
    #[test]
    fn launch_keeps_account_and_extension_directories_together() {
        let cmd = editor_command(
            Path::new("Code.exe"),
            Path::new("account-home"),
            Path::new("account-data"),
            Path::new("account-data/extensions"),
        );
        let args: Vec<_> = cmd
            .get_args()
            .map(|v| v.to_string_lossy().to_string())
            .collect();
        assert_eq!(
            args,
            [
                "--user-data-dir",
                "account-data",
                "--extensions-dir",
                "account-data/extensions"
            ]
        );
        let env: Vec<_> = cmd.get_envs().collect();
        assert!(env
            .iter()
            .any(|(key, value)| *key == "VSCODE_IPC_HOOK_CLI" && value.is_none()));
        assert!(env.iter().any(|(key, value)| *key == "CODEX_HOME"
            && *value == Some(std::ffi::OsStr::new("account-home"))));
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn child_launch_drops_electron_node_mode() {
        let shell = std::env::var_os("ComSpec").unwrap_or_else(|| "cmd.exe".into());
        let mut command = Command::new(shell);
        command.env("ELECTRON_RUN_AS_NODE", "1").args([
            "/d",
            "/c",
            "if defined ELECTRON_RUN_AS_NODE (exit /b 17) else (exit /b 0)",
        ]);

        clean_env(&mut command);
        let status = command.status().expect("run child environment probe");

        assert_eq!(
            status.code(),
            Some(0),
            "Code.exe must not inherit ELECTRON_RUN_AS_NODE, which prevents an editor window from opening"
        );
    }

    #[test]
    fn child_launch_drops_node_options() {
        let shell = std::env::var_os("ComSpec").unwrap_or_else(|| "cmd.exe".into());
        let mut command = Command::new(shell);
        command.env("NODE_OPTIONS", "--tls-max-v1.2").args([
            "/d",
            "/c",
            "if defined NODE_OPTIONS (exit /b 18) else (exit /b 0)",
        ]);

        clean_env(&mut command);
        let status = command.status().expect("run child environment probe");

        assert_eq!(
            status.code(),
            Some(0),
            "Code.exe must not inherit NODE_OPTIONS from the account manager's parent process"
        );
    }
}
