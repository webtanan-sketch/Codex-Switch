//! Compatibility checks for the official Codex App Server over local stdio.

mod approval;
mod chat;
mod command_output;
mod compatibility;
mod history;
mod models;
mod resources;
mod server_slots;
mod skills;
mod steer;
mod test_output;
mod transport;
mod usage;
pub use approval::{ApprovalFile, ApprovalKind, ApprovalPrompt, ReviewDecision};
pub use chat::{
    run_text_turn, TextEvent, TextTurnOutcome, TurnAttachment, TurnControl, TurnInput,
    MAX_PROMPT_BYTES,
};
pub use command_output::{CapturedCommandLog, CommandActivity, CommandState};
pub use compatibility::{
    inspect_project_configuration, ConfigurationReport, McpStartup, McpStartupState,
};
pub use history::{read_current_account_project_history, read_project_history, ThreadHistory};
pub use models::{list_project_models, ModelCatalog, ModelChoice, ModelOption, ReasoningOption};
pub use resources::{sample_host_resources, HostResources, CURRENT_DISPATCH_LIMIT};
pub use skills::{list_project_skills, ProjectSkills, SkillOptions, SkillSummary};
pub use steer::{SteerRequest, SteerResult};
pub use usage::{TokenCounts, TurnUsage, MAX_STUDIO_TOKENS};

use serde::{de::IgnoredAny, Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::{HashMap, VecDeque},
    fs,
    io::{BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use transport::{read_frame, Frame, Transport, QUEUE_DEPTH};

const TIMEOUT: Duration = Duration::from_secs(10);
const STARTUP_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_USAGE_CHECKPOINTS: usize = 256;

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
    #[error("Codex did not select the requested execution policy and provider.")]
    Policy,
    #[error("The message is empty or exceeds the UTF-8 input limit.")]
    Input,
    #[error("The caller could not safely record the turn before sending it.")]
    Checkpoint,
    #[error("The saved conversation already has an active turn.")]
    ThreadBusy,
    #[error("A managed App Server already uses this home, or local connection capacity is full.")]
    RuntimeBusy,
    #[error("The selected skill is unavailable or has changed.")]
    SkillUnavailable,
    #[error("Sharing a skill from outside the project requires consent.")]
    SkillConsent,
    #[error("The selected model or reasoning effort is unavailable in this runtime.")]
    ModelUnavailable,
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
struct ThreadListResponse<T> {
    data: Vec<T>,
    next_cursor: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListedThread {
    id: String,
    name: Option<String>,
    cwd: PathBuf,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectThreads {
    pub threads: Vec<ProjectThread>,
    pub has_more: bool,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ProjectThread {
    pub id: String,
    pub name: Option<String>,
}

struct AppServer(Child);

impl AppServer {
    fn allow_graceful_exit(&mut self, output: &mpsc::Receiver<Result<Frame, ProbeError>>) {
        let deadline = Instant::now() + Duration::from_millis(500);
        let interval = Duration::from_millis(20);
        while Instant::now() < deadline {
            if !matches!(self.0.try_wait(), Ok(None)) {
                return;
            }
            if matches!(
                output.recv_timeout(interval),
                Err(mpsc::RecvTimeoutError::Disconnected)
            ) {
                thread::sleep(interval);
            }
        }
    }
}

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
    let temp = tempfile::Builder::new()
        .prefix("codex-studio-probe-")
        .tempdir()
        .map_err(|_| ProbeError::Home)?;
    profile_vault::private_dir(temp.path()).map_err(|_| ProbeError::Home)?;
    let home = fs::canonicalize(temp.path()).map_err(|_| ProbeError::Home)?;
    let command = app_server_command(
        executable,
        &home,
        "cli_auth_credentials_store=\"ephemeral\"",
    )?;
    run_probe(command, &home, check_catalog)
}

/// Read the first page of saved conversations for one validated project from a
/// caller-authorized, Studio-owned Codex home. No conversation is resumed.
pub fn list_project_threads(
    executable: &Path,
    home: &Path,
    project: &Path,
) -> Result<ProjectThreads, ProbeError> {
    list_project_threads_page(executable, home, project, None, None)
}

/// Read a bounded page of conversations for a single project from an authorized Codex home.
/// The opaque cursor and optional title filter are passed through to the official App Server.
pub fn list_project_threads_page(
    executable: &Path,
    home: &Path,
    project: &Path,
    cursor: Option<&str>,
    search_term: Option<&str>,
) -> Result<ProjectThreads, ProbeError> {
    list_project_threads_page_scoped(executable, home, project, cursor, search_term, false)
}

/// Read history visible to the currently authenticated Codex account only.
/// Requires the official `thread/list.currentAccountOnly` capability.
pub fn list_current_account_threads_page(
    executable: &Path,
    home: &Path,
    project: &Path,
    cursor: Option<&str>,
    search_term: Option<&str>,
) -> Result<ProjectThreads, ProbeError> {
    list_project_threads_page_scoped(executable, home, project, cursor, search_term, true)
}

fn list_project_threads_page_scoped(
    executable: &Path,
    home: &Path,
    project: &Path,
    cursor: Option<&str>,
    search_term: Option<&str>,
    current_account_only: bool,
) -> Result<ProjectThreads, ProbeError> {
    validate_thread_catalog_request(cursor, search_term)?;
    let home = scoped_home(home, project)?;
    let command = app_server_command(executable, &home, "cli_auth_credentials_store=\"file\"")?;
    run_server(command, |transport| {
        read_project_threads(
            transport,
            &home,
            project,
            cursor,
            search_term,
            current_account_only,
        )
    })
}

fn validate_thread_catalog_request(
    cursor: Option<&str>,
    search_term: Option<&str>,
) -> Result<(), ProbeError> {
    if cursor.is_some_and(|value| !history::valid_cursor(value))
        || search_term.is_some_and(|value| {
            value.len() > 800 || value.chars().count() > 200 || value.chars().any(char::is_control)
        })
    {
        return Err(ProbeError::Input);
    }
    Ok(())
}

fn scoped_home(home: &Path, project: &Path) -> Result<PathBuf, ProbeError> {
    if !home.is_absolute() || !project.is_absolute() || !home.is_dir() || !project.is_dir() {
        return Err(ProbeError::Scope);
    }
    fs::canonicalize(home).map_err(|_| ProbeError::Home)
}

fn app_server_command(
    executable: &Path,
    home: &Path,
    storage: &str,
) -> Result<Command, ProbeError> {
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

    let mut command = Command::new(executable);
    command
        .env_clear()
        .env("CODEX_HOME", home)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("XDG_CONFIG_HOME", home)
        .env("APPDATA", home)
        .env("LOCALAPPDATA", home)
        .env("TMPDIR", home)
        .env("TMP", home)
        .env("TEMP", home)
        .current_dir(home)
        .args([
            "-c",
            storage,
            "-c",
            "features.plugins=false",
            "app-server",
            "--listen",
            "stdio://",
        ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        for key in ["SystemRoot", "ProgramData"] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    }
    Ok(command)
}

fn run_probe(command: Command, home: &Path, check_catalog: bool) -> Result<(), ProbeError> {
    run_probe_with_startup_timeout(command, home, check_catalog, STARTUP_TIMEOUT)
}

fn run_probe_with_startup_timeout(
    command: Command,
    home: &Path,
    check_catalog: bool,
    startup_timeout: Duration,
) -> Result<(), ProbeError> {
    run_server(command, |transport| {
        verify_server_with_startup_timeout(transport, home, check_catalog, startup_timeout)
    })
}

/// Owns the child, its single transport and the bounded stdout reader.
/// Connection ownership is separate from individual protocol operations.
/// This type is deliberately private: a future pool must prove scope,
/// policy and idle protocol safety before retaining a connection.
struct ServerConnection {
    server: Option<AppServer>,
    transport: Option<Transport<ChildStdin>>,
    reader: Option<thread::JoinHandle<()>>,
    // Declared last so the child/transport/reader are released first.
    _lease: server_slots::ServerLease<'static>,
}

impl ServerConnection {
    fn open(mut command: Command) -> Result<Self, ProbeError> {
        // Every managed caller (probe, history, skills, configuration, chat)
        // declares CODEX_HOME explicitly. Do not infer it from ambient env.
        let home = command
            .get_envs()
            .find(|(key, _)| *key == std::ffi::OsStr::new("CODEX_HOME"))
            .and_then(|(_, value)| value)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .ok_or(ProbeError::Home)?;
        let home = fs::canonicalize(home).map_err(|_| ProbeError::Home)?;
        if !home.is_dir() {
            return Err(ProbeError::Home);
        }
        let lease = server_slots::SERVER_SLOTS
            .acquire(home)
            .map_err(|error| match error {
                server_slots::AdmissionError::HomeBusy | server_slots::AdmissionError::Capacity => {
                    ProbeError::RuntimeBusy
                }
                server_slots::AdmissionError::Poisoned => ProbeError::Launch,
            })?;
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
            .name("codex-server-output".into())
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
        Ok(Self {
            server: Some(server),
            transport: Some(Transport::new(input, receiver)),
            reader: Some(reader),
            _lease: lease,
        })
    }

    fn transport(&mut self) -> Result<&mut Transport<ChildStdin>, ProbeError> {
        self.transport.as_mut().ok_or(ProbeError::Disconnected)
    }

    fn shutdown(&mut self, graceful: bool) {
        if let Some(transport) = self.transport.take() {
            let remaining_output = transport.close_input();
            if graceful {
                if let Some(server) = self.server.as_mut() {
                    server.allow_graceful_exit(&remaining_output);
                }
            }
            // Unblock a reader waiting on the bounded channel before killing
            // the child. Never extend the deadline by joining an open pipe.
            drop(remaining_output);
        }
        drop(self.server.take());
        if let Some(reader) = self.reader.take() {
            if reader.is_finished() {
                let _ = reader.join();
            }
        }
    }

    fn finish(mut self, graceful: bool) {
        self.shutdown(graceful);
    }
}

impl Drop for ServerConnection {
    fn drop(&mut self) {
        // Also handle early returns and unwinding without leaking the child.
        // Idempotent after finish() has taken the owned resources.
        self.shutdown(false);
    }
}

/// A persistent App Server connection bound to one authorized Codex home and
/// one project directory. Reuse it for successive turns in that scope.
pub struct TextSession {
    connection: Option<ServerConnection>,
    home: PathBuf,
    project: PathBuf,
    user_agent: String,
    usage_checkpoints: HashMap<String, TokenCounts>,
    usage_checkpoint_order: VecDeque<String>,
}

impl TextSession {
    pub fn open(executable: &Path, home: &Path, project: &Path) -> Result<Self, ProbeError> {
        let home = scoped_home(home, project)?;
        let project = fs::canonicalize(project).map_err(|_| ProbeError::Scope)?;
        let mut command =
            app_server_command(executable, &home, "cli_auth_credentials_store=\"file\"")?;
        command.args(["-c", "features.hooks=false"]);
        let mut connection = ServerConnection::open(command)?;
        let user_agent = initialize(connection.transport()?, &home)?;
        Ok(Self {
            connection: Some(connection),
            home,
            project,
            user_agent,
            usage_checkpoints: HashMap::new(),
            usage_checkpoint_order: VecDeque::new(),
        })
    }

    pub fn run_text_turn<'a, 'b>(
        &mut self,
        thread_id: Option<&str>,
        input: impl Into<TurnInput<'a>>,
        control: impl Into<TurnControl<'b>>,
        mut event: impl FnMut(TextEvent) -> Result<(), ProbeError>,
    ) -> Result<TextTurnOutcome, ProbeError> {
        let mut active_thread = thread_id.map(str::to_owned);
        let checkpoint = thread_id.and_then(|id| self.usage_checkpoints.get(id).copied());
        if checkpoint.is_some() {
            if let Some(thread) = thread_id {
                self.usage_checkpoint_order
                    .retain(|candidate| candidate != thread);
                self.usage_checkpoint_order.push_back(thread.to_owned());
            }
        }
        let result = (|| {
            let Some(connection) = self.connection.as_mut() else {
                return Err(ProbeError::Disconnected);
            };
            let usage_checkpoints = &mut self.usage_checkpoints;
            let usage_checkpoint_order = &mut self.usage_checkpoint_order;
            chat::run_text_turn_on_initialized_transport(
                connection.transport()?,
                chat::TurnWorkspace {
                    home: &self.home,
                    project: &self.project,
                    resume_checkpoint: checkpoint,
                },
                thread_id,
                input,
                control,
                |update| {
                    match &update {
                        TextEvent::Thread { id, .. } => active_thread = Some(id.clone()),
                        TextEvent::Usage(usage) => {
                            if let Some(thread) = active_thread.as_ref() {
                                usage_checkpoint_order.retain(|candidate| candidate != thread);
                                usage_checkpoint_order.push_back(thread.clone());
                                usage_checkpoints.insert(thread.clone(), usage.thread);
                                while usage_checkpoints.len() > MAX_USAGE_CHECKPOINTS {
                                    let Some(evicted) = usage_checkpoint_order.pop_front() else {
                                        break;
                                    };
                                    usage_checkpoints.remove(&evicted);
                                }
                            }
                        }
                        _ => (),
                    }
                    event(update)
                },
            )
        })();
        if result.is_err() {
            self.connection.take();
        } else {
            self.settle_idle();
        }
        result
    }

    pub fn read_thread_history(
        &mut self,
        thread: &str,
        cursor: Option<&str>,
    ) -> Result<ThreadHistory, ProbeError> {
        self.with_transport(|transport, _, project, _| {
            history::read_project_history_on_transport(transport, project, thread, cursor)
        })
    }

    pub fn list_project_threads_page(
        &mut self,
        cursor: Option<&str>,
        search_term: Option<&str>,
    ) -> Result<ProjectThreads, ProbeError> {
        validate_thread_catalog_request(cursor, search_term)?;
        self.with_transport(|transport, _, project, user_agent| {
            read_project_threads_on_initialized_transport(
                transport,
                project,
                cursor,
                search_term,
                false,
                user_agent,
            )
        })
    }

    pub fn list_project_models(&mut self) -> Result<ModelCatalog, ProbeError> {
        self.with_transport(|transport, _, _, _| models::read_catalog(transport))
    }

    pub fn list_project_skills(&mut self) -> Result<ProjectSkills, ProbeError> {
        self.with_transport(|transport, home, project, _| {
            skills::read_project_skills_on_transport(transport, home, project)
        })
    }

    pub fn inspect_configuration(&mut self) -> Result<ConfigurationReport, ProbeError> {
        self.with_transport(|transport, home, project, _| {
            compatibility::inspect(transport, home, project)
        })
    }

    fn with_transport<T>(
        &mut self,
        operation: impl FnOnce(&mut Transport<ChildStdin>, &Path, &Path, &str) -> Result<T, ProbeError>,
    ) -> Result<T, ProbeError> {
        let result = (|| {
            let Some(connection) = self.connection.as_mut() else {
                return Err(ProbeError::Disconnected);
            };
            operation(
                connection.transport()?,
                &self.home,
                &self.project,
                &self.user_agent,
            )
        })();
        if result.is_err() {
            self.connection.take();
        } else {
            self.settle_idle();
        }
        result
    }

    fn settle_idle(&mut self) {
        let reusable = self
            .connection
            .as_mut()
            .and_then(|connection| connection.transport().ok())
            .is_some_and(|transport| {
                transport.settle_before_close(Duration::from_millis(100));
                transport.reusable()
            });
        if !reusable {
            self.connection.take();
        }
    }

    #[cfg(test)]
    fn process_id(&self) -> Option<u32> {
        self.connection
            .as_ref()?
            .server
            .as_ref()
            .map(|server| server.0.id())
    }
}

fn run_server<T>(
    command: Command,
    operation: impl FnOnce(&mut Transport<ChildStdin>) -> Result<T, ProbeError>,
) -> Result<T, ProbeError> {
    let mut connection = ServerConnection::open(command)?;
    let result = operation(connection.transport()?);
    if result.is_ok() {
        // Preserve the authoritative operation result; the short settlement
        // window only consumes late wire replies before one-shot shutdown.
        connection
            .transport()?
            .settle_before_close(Duration::from_millis(100));
    }
    connection.finish(result.is_ok());
    result
}

#[cfg(test)]
fn verify_server(
    transport: &mut Transport<impl Write>,
    home: &Path,
    check_catalog: bool,
) -> Result<(), ProbeError> {
    verify_server_with_startup_timeout(transport, home, check_catalog, STARTUP_TIMEOUT)
}

fn verify_server_with_startup_timeout(
    transport: &mut Transport<impl Write>,
    home: &Path,
    check_catalog: bool,
    startup_timeout: Duration,
) -> Result<(), ProbeError> {
    initialize_with_startup_timeout(transport, home, startup_timeout)?;
    if check_catalog {
        let page: ThreadListResponse<IgnoredAny> =
            transport.request("thread/list", json!({"limit": 1}), TIMEOUT)?;
        if !page.data.is_empty() || page.next_cursor.is_some() {
            return Err(ProbeError::Scope);
        }
    }
    Ok(())
}

fn initialize(transport: &mut Transport<impl Write>, home: &Path) -> Result<String, ProbeError> {
    initialize_with_startup_timeout(transport, home, STARTUP_TIMEOUT)
}

fn initialize_with_startup_timeout(
    transport: &mut Transport<impl Write>,
    home: &Path,
    startup_timeout: Duration,
) -> Result<String, ProbeError> {
    let response: InitializeResponse = transport.request(
        "initialize",
        json!({
            "clientInfo": {
                "name": "webtanan_codex_studio",
                "title": "Webtanan Codex Studio",
                "version": env!("CARGO_PKG_VERSION")
            }
        }),
        startup_timeout,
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
    Ok(response.user_agent)
}

fn read_project_threads(
    transport: &mut Transport<impl Write>,
    home: &Path,
    project: &Path,
    cursor: Option<&str>,
    search_term: Option<&str>,
    current_account_only: bool,
) -> Result<ProjectThreads, ProbeError> {
    let user_agent = initialize(transport, home)?;
    read_project_threads_on_initialized_transport(
        transport,
        project,
        cursor,
        search_term,
        current_account_only,
        &user_agent,
    )
}

fn read_project_threads_on_initialized_transport(
    transport: &mut Transport<impl Write>,
    project: &Path,
    cursor: Option<&str>,
    search_term: Option<&str>,
    current_account_only: bool,
    user_agent: &str,
) -> Result<ProjectThreads, ProbeError> {
    if current_account_only && !history::supports_account_scoped_history(user_agent) {
        return Err(ProbeError::Unsupported);
    }
    let mut params = json!({
        "cwd": project,
        "limit": 20,
        "cursor": cursor,
        "searchTerm": search_term,
        "sortKey": "updated_at",
        "sourceKinds": ["cli", "vscode", "appServer", "unknown"],
        "useStateDbOnly": true
    });
    if current_account_only {
        params["currentAccountOnly"] = json!(true);
    }
    let page: ThreadListResponse<ListedThread> =
        transport.request("thread/list", params, TIMEOUT)?;
    if page.data.len() > 20
        || !page
            .next_cursor
            .as_deref()
            .is_none_or(history::valid_cursor)
        || page
            .next_cursor
            .as_deref()
            .is_some_and(|next| Some(next) == cursor)
        || page
            .data
            .iter()
            .any(|entry| !history::valid_id(&entry.id) || !same_project(&entry.cwd, project))
    {
        return Err(ProbeError::Scope);
    }
    let next_cursor = page.next_cursor;
    Ok(ProjectThreads {
        has_more: next_cursor.is_some(),
        next_cursor,
        threads: page
            .data
            .into_iter()
            .map(|entry| ProjectThread {
                id: entry.id,
                name: entry.name,
            })
            .collect(),
    })
}

fn same_project(reported: &Path, expected: &Path) -> bool {
    #[cfg(windows)]
    {
        fn drive_path(path: &Path) -> Option<&str> {
            let path = path.to_str()?;
            Some(path.strip_prefix(r"\\?\").unwrap_or(path))
        }

        // Codex can report the long form of a Windows path while the caller
        // supplied its 8.3 alias (for example RUNNER~1 vs runneradmin).
        if !reported.is_absolute() || !expected.is_absolute() {
            return false;
        }
        let Ok(reported) = fs::canonicalize(reported) else {
            return false;
        };
        let Ok(expected) = fs::canonicalize(expected) else {
            return false;
        };
        drive_path(&reported)
            .zip(drive_path(&expected))
            .is_some_and(|(reported, expected)| reported == expected)
    }
    #[cfg(not(windows))]
    {
        reported == expected
    }
}

#[cfg(test)]
mod tests;
