//! A compatibility probe for the official Codex App Server over local stdio.

use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

const INITIALIZE_ID: u64 = 1;
const MAX_FRAME: usize = 512 * 1024;
const TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ProbeError {
    #[error("Choose the absolute path to the native Codex executable.")]
    Executable,
    #[error("Could not create the isolated Codex probe directory.")]
    Home,
    #[error("Could not start the Codex App Server.")]
    Launch,
    #[error("The Codex App Server disconnected during initialization.")]
    Disconnected,
    #[error("The Codex App Server did not answer in time.")]
    Timeout,
    #[error("The Codex App Server returned an invalid initialization frame.")]
    Protocol,
    #[error("The Codex App Server rejected initialization.")]
    Rejected,
    #[error("The Codex App Server requested an action during initialization.")]
    ServerRequest,
    #[error("Codex did not use the isolated probe directory.")]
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
    run_probe(command, &home)
}

fn run_probe(mut command: Command, home: &Path) -> Result<(), ProbeError> {
    let mut server = AppServer(
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| ProbeError::Launch)?,
    );
    let mut input = server.0.stdin.take().ok_or(ProbeError::Launch)?;
    let output = server.0.stdout.take().ok_or(ProbeError::Launch)?;
    let (sender, receiver) = mpsc::sync_channel(1);
    let reader = thread::Builder::new()
        .name("codex-initialize".into())
        .spawn(move || {
            let _ = sender.send(read_initialize(BufReader::new(output)));
        })
        .map_err(|_| ProbeError::Launch)?;
    let result = handshake(&mut input, &receiver, home, TIMEOUT);
    drop(input);
    drop(server);
    // On a timeout an unexpected child descendant could still hold stdout open.
    // Only join after the worker finishes rather than extending the deadline.
    if reader.is_finished() {
        let _ = reader.join();
    }
    result
}

fn handshake(
    input: &mut impl Write,
    receiver: &mpsc::Receiver<Result<InitializeResponse, ProbeError>>,
    home: &Path,
    timeout: Duration,
) -> Result<(), ProbeError> {
    send(
        input,
        &json!({
            "id": INITIALIZE_ID,
            "method": "initialize",
            "params": {"clientInfo": {"name": "webtanan_codex_studio", "version": env!("CARGO_PKG_VERSION")}}
        }),
    )?;
    let response = receiver
        .recv_timeout(timeout)
        .map_err(|error| match error {
            mpsc::RecvTimeoutError::Timeout => ProbeError::Timeout,
            mpsc::RecvTimeoutError::Disconnected => ProbeError::Disconnected,
        })??;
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
    send(input, &json!({"method": "initialized"}))
}

fn read_initialize(mut output: impl BufRead) -> Result<InitializeResponse, ProbeError> {
    let mut line = Vec::new();
    loop {
        line.clear();
        let count = Read::take(&mut output, (MAX_FRAME + 1) as u64)
            .read_until(b'\n', &mut line)
            .map_err(|_| ProbeError::Disconnected)?;
        if count == 0 {
            return Err(ProbeError::Disconnected);
        }
        if count > MAX_FRAME || !line.ends_with(b"\n") {
            return Err(ProbeError::Protocol);
        }
        let frame: Value = serde_json::from_slice(&line).map_err(|_| ProbeError::Protocol)?;
        if let Some(method) = frame.get("method") {
            if frame.get("id").is_some() {
                return Err(ProbeError::ServerRequest);
            }
            if method.is_string() && frame.get("result").is_none() && frame.get("error").is_none() {
                continue;
            }
            return Err(ProbeError::Protocol);
        }
        if frame.get("id").and_then(Value::as_u64) != Some(INITIALIZE_ID) {
            return Err(ProbeError::Protocol);
        }
        return match (frame.get("result"), frame.get("error")) {
            (Some(result), None) => {
                InitializeResponse::deserialize(result).map_err(|_| ProbeError::Protocol)
            }
            (None, Some(_)) => Err(ProbeError::Rejected),
            _ => Err(ProbeError::Protocol),
        };
    }
}

fn send(input: &mut impl Write, frame: &Value) -> Result<(), ProbeError> {
    serde_json::to_writer(&mut *input, frame).map_err(|_| ProbeError::Disconnected)?;
    input
        .write_all(b"\n")
        .and_then(|()| input.flush())
        .map_err(|_| ProbeError::Disconnected)
}

#[cfg(test)]
mod tests;
