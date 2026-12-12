//! Compatibility checks for the official Codex App Server over local stdio.

mod transport;

use serde::{de::IgnoredAny, Deserialize};
use serde_json::json;
use std::{
    fs,
    io::{BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};
use transport::{read_frame, Transport, QUEUE_DEPTH};

const TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ProbeError {
    #[error("Choose the absolute path to the native Codex executable.")]
    Executable,
    #[error("Could not create the isolated Codex probe directory.")]
    Home,
    #[error("Could not start the Codex App Server.")]
    Launch,
    #[error("The Codex App Server disconnected.")]
    Disconnected,
    #[error("The Codex App Server did not answer in time.")]
    Timeout,
    #[error("The Codex App Server returned an invalid or unexpected frame.")]
    Protocol,
    #[error("The Codex App Server rejected the request.")]
    Rejected,
    #[error("The installed Codex App Server does not support this request.")]
    Unsupported,
    #[error("The Codex App Server requested an action during the read-only compatibility check.")]
    ServerRequest,
    #[error("The Codex App Server response did not match the isolated probe scope.")]
    Scope,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InitializeResponse {
    codex_home: PathBuf,
    platform_family: String,
    platform_os: String,
    user_agent: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ThreadListResponse {
    data: Vec<IgnoredAny>,
    next_cursor: Option<String>,
}

struct AppServer(Child);

impl Drop for AppServer {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Check a caller-selected, trusted native executable in a fresh Codex home.
/// The probe sends only the startup handshake and returns no server payloads.
pub fn probe(executable: &Path) -> Result<(), ProbeError> {
    run_isolated(executable, false)
}

/// Check the first page of the local session catalog in a new private Codex home.
/// A successful result confirms the server returned an empty catalog.
pub fn probe_thread_catalog(executable: &Path) -> Result<(), ProbeError> {
    run_isolated(executable, true)
}

fn run_isolated(executable: &Path, check_catalog: bool) -> Result<(), ProbeError> {
    if !executable.is_absolute() {
        return Err(ProbeError::Executable);
    }
    let executable = fs::canonicalize(executable)
        .ok()
        .filter(|path| path.is_file())
        .ok_or(ProbeError::Executable)?;
    #[cfg(windows)]
    if !executable
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
    {
        return Err(ProbeError::Executable);
    }

    let temp = tempfile::Builder::new()
        .prefix("codex-studio-probe-")
        .tempdir()
        .map_err(|_| ProbeError::Home)?;
    profile_vault::private_dir(temp.path()).map_err(|_| ProbeError::Home)?;
    let home = fs::canonicalize(temp.path()).map_err(|_| ProbeError::Home)?;
    let mut command = Command::new(executable);
    command
        .env_clear()
        .env("CODEX_HOME", &home)
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("APPDATA", &home)
        .env("LOCALAPPDATA", &home)
        .env("XDG_CONFIG_HOME", &home)
        .env("TMPDIR", &home)
        .env("TMP", &home)
        .env("TEMP", &home)
        .current_dir(&home)
        .args([
            "-c",
            "cli_auth_credentials_store=\"ephemeral\"",
            "-c",
            "features.plugins=false",
            "app-server",
            "--listen",
            "stdio://",
        ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        if let Some(root) = std::env::var_os("SystemRoot") {
            command.env("SystemRoot", root);
        }
        command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    }
    run_probe(command, &home, check_catalog)
}

fn run_probe(mut command: Command, home: &Path, check_catalog: bool) -> Result<(), ProbeError> {
    let mut server = AppServer(
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| ProbeError::Launch)?,
    );
    let input = server.0.stdin.take().ok_or(ProbeError::Launch)?;
    let output = server.0.stdout.take().ok_or(ProbeError::Launch)?;
    let (sender, receiver) = mpsc::sync_channel(QUEUE_DEPTH);
    let reader = thread::Builder::new()
        .name("codex-probe-output".into())
        .spawn(move || {
            let mut reader = BufReader::new(output);
            let mut line = Vec::new();
            loop {
                let frame = read_frame(&mut reader, &mut line);
                let terminal = frame.is_err();
                if sender.send(frame).is_err() || terminal {
                    break;
                }
            }
        })
        .map_err(|_| ProbeError::Launch)?;
    let mut transport = Transport::new(input, receiver);
    let result = verify_server(&mut transport, home, check_catalog);
    drop(transport);
    drop(server);
    // On a timeout an unexpected child descendant could still hold stdout open.
    // Only join after the worker finishes rather than extending the deadline.
    if reader.is_finished() {
        let _ = reader.join();
    }
    result
}

fn verify_server(
    transport: &mut Transport<impl Write>,
    home: &Path,
    check_catalog: bool,
) -> Result<(), ProbeError> {
    let response: InitializeResponse = transport.request(
        "initialize",
        json!({
            "clientInfo": {"name": "webtanan_codex_studio", "version": env!("CARGO_PKG_VERSION")}
        }),
        TIMEOUT,
    )?;
    if !response.codex_home.is_absolute()
        || fs::canonicalize(response.codex_home).as_deref().ok() != Some(home)
    {
        return Err(ProbeError::Scope);
    }
    if response.user_agent.is_empty()
        || response.platform_family.is_empty()
        || response.platform_os.is_empty()
    {
        return Err(ProbeError::Protocol);
    }
    transport.ready()?;
    if check_catalog {
        let page: ThreadListResponse =
            transport.request("thread/list", json!({"limit": 1}), TIMEOUT)?;
        if !page.data.is_empty() || page.next_cursor.is_some() {
            return Err(ProbeError::Scope);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
