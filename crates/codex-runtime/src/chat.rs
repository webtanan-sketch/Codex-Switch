use crate::{
    app_server_command,
    approval::Reviews,
    command_output::{CommandUpdate, Commands},
    compatibility::{mcp_startup, MCP_STARTUP_LIMIT},
    history::{valid_id, verify_thread},
    initialize, models, run_server, same_project, scoped_home, skills,
    steer::{PendingSteer, SteerRequest},
    transport::{Frame, Transport},
    usage::{usage_update, UsageTracker, UsageUpdate, USAGE_METHOD},
    ApprovalPrompt, CapturedCommandLog, CommandActivity, McpStartup, ModelChoice, ProbeError,
    ReviewDecision, SkillOptions, TurnUsage, MAX_STUDIO_TOKENS, TIMEOUT,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    io::Write,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

#[cfg(test)]
#[path = "approval_test.rs"]
mod approval_test;
#[cfg(test)]
#[path = "native_history_test.rs"]
mod native_history_test;

pub const MAX_PROMPT_BYTES: usize = 16 * 1024;
const MAX_INPUT_BYTES: usize = 320 * 1024;
const MAX_TURN_TIME: Duration = Duration::from_secs(600);
const STOP_CHECK: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum TextTurnOutcome {
    Completed,
    Interrupted,
    Failed,
    Quota,
    SignInRequired,
}

#[derive(Debug, PartialEq, Eq)]
pub enum TextEvent {
    Thread { id: String, model: String },
    Turn { id: String },
    Delta { item: String, text: String },
    Message { item: String, text: String },
    Approval(Option<ApprovalPrompt>),
    Command(CommandActivity),
    CommandLimit,
    Skills(Vec<String>),
    McpStartup(McpStartup),
    Usage(TurnUsage),
}

pub struct TurnControl<'a> {
    stop: &'a AtomicBool,
    review: Option<&'a mpsc::Receiver<ReviewDecision>>,
    full_access: bool,
    workspace_write: bool,
    steering: Option<&'a mpsc::Receiver<SteerRequest>>,
    token_budget: Option<u64>,
    command_logs: Option<&'a mut Vec<CapturedCommandLog>>,
    model_choice: Option<&'a ModelChoice>,
}

impl<'a> TurnControl<'a> {
    pub fn reviewed(stop: &'a AtomicBool, decisions: &'a mpsc::Receiver<ReviewDecision>) -> Self {
        Self {
            stop,
            review: Some(decisions),
            full_access: false,
            workspace_write: false,
            steering: None,
            token_budget: None,
            command_logs: None,
            model_choice: None,
        }
    }

    /// Explicit caller opt-in. The native sandbox is disabled for this turn;
    /// the process retains its OS user privileges. Never use as a fallback.
    pub fn full_access(stop: &'a AtomicBool) -> Self {
        Self {
            full_access: true,
            ..Self::from(stop)
        }
    }

    /// Explicit opt-in for writes inside the selected project. Server requests
    /// that require approval still pass through the per-action review channel.
    pub fn workspace_write(
        stop: &'a AtomicBool,
        decisions: &'a mpsc::Receiver<ReviewDecision>,
    ) -> Self {
        Self {
            review: Some(decisions),
            workspace_write: true,
            ..Self::from(stop)
        }
    }

    /// Optional text steering channel; the caller owns draft recovery and
    /// should bound the queue. Review-mode turns do not accept steering yet.
    pub fn with_steering(mut self, requests: &'a mpsc::Receiver<SteerRequest>) -> Self {
        self.steering = Some(requests);
        self
    }

    pub fn with_token_budget(mut self, token_budget: Option<u64>) -> Self {
        self.token_budget = token_budget;
        self
    }

    pub fn with_model_choice(mut self, choice: Option<&'a ModelChoice>) -> Self {
        self.model_choice = choice;
        self
    }

    pub fn with_command_logs(mut self, logs: &'a mut Vec<CapturedCommandLog>) -> Self {
        self.command_logs = Some(logs);
        self
    }
}

impl<'a> From<&'a AtomicBool> for TurnControl<'a> {
    fn from(stop: &'a AtomicBool) -> Self {
        Self {
            stop,
            review: None,
            full_access: false,
            workspace_write: false,
            steering: None,
            token_budget: None,
            command_logs: None,
            model_choice: None,
        }
    }
}

fn approval_policy(review: bool) -> &'static str {
    if review {
        "on-request"
    } else {
        "never"
    }
}

pub struct TurnInput<'a> {
    pub prompt: &'a str,
    pub attachments: &'a [TurnAttachment<'a>],
    pub skills: SkillOptions<'a>,
}

pub(super) struct TurnWorkspace<'a> {
    pub(super) home: &'a Path,
    pub(super) project: &'a Path,
    pub(super) resume_checkpoint: Option<crate::TokenCounts>,
}

pub enum TurnAttachment<'a> {
    Image(&'a Path),
    Text { name: &'a str, content: &'a str },
}

impl<'a> From<&'a str> for TurnInput<'a> {
    fn from(prompt: &'a str) -> Self {
        Self {
            prompt,
            attachments: &[],
            skills: SkillOptions::default(),
        }
    }
}

impl TurnInput<'_> {
    fn encode(&self) -> Result<Vec<Value>, ProbeError> {
        self.skills.validate()?;
        if self.prompt.len() > MAX_PROMPT_BYTES
            || (self.prompt.trim().is_empty() && self.attachments.is_empty())
        {
            return Err(ProbeError::Input);
        }
        let mut items = Vec::new();
        if !self.prompt.trim().is_empty() {
            items.push(text_item(self.prompt));
        }
        for attachment in self.attachments {
            match attachment {
                TurnAttachment::Image(path) if path.is_absolute() => {
                    items.push(json!({"type": "localImage", "path": path}));
                }
                TurnAttachment::Image(_) => return Err(ProbeError::Scope),
                TurnAttachment::Text { name, content } => {
                    let file = format!("User-selected file {name}:\n\n{content}");
                    items.push(text_item(&file));
                }
            }
        }
        enforce_input_size(&items)?;
        Ok(items)
    }
}

struct PreparedTurn<'a, 'b> {
    input: TurnInput<'a>,
    items: Vec<Value>,
    control: TurnControl<'b>,
}

fn prepare_turn<'a, 'b>(
    input: TurnInput<'a>,
    control: TurnControl<'b>,
) -> Result<PreparedTurn<'a, 'b>, ProbeError> {
    let items = input.encode()?;
    if control
        .token_budget
        .is_some_and(|budget| !(1..=MAX_STUDIO_TOKENS).contains(&budget))
    {
        return Err(ProbeError::Input);
    }
    Ok(PreparedTurn {
        input,
        items,
        control,
    })
}

fn enforce_input_size(items: &[Value]) -> Result<(), ProbeError> {
    let size = serde_json::to_vec(items)
        .map_err(|_| ProbeError::Protocol)?
        .len();
    if size > MAX_INPUT_BYTES {
        return Err(ProbeError::Input);
    }
    Ok(())
}

fn text_item(text: &str) -> Value {
    json!({"type":"text", "text":text, "text_elements":[]})
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ThreadStart {
    thread: Thread,
    cwd: PathBuf,
    model: String,
    model_provider: String,
    approval_policy: String,
    approvals_reviewer: Option<String>,
    sandbox: Sandbox,
    #[serde(skip)]
    mcp_startup: Vec<McpStartup>,
    #[serde(skip)]
    restored_usage: Option<UsageUpdate>,
}

#[derive(Deserialize)]
struct Thread {
    id: String,
    cwd: PathBuf,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Sandbox {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    network_access: bool,
    #[serde(default)]
    writable_roots: Vec<PathBuf>,
}

#[derive(Deserialize)]
struct TurnInfo {
    turn: Turn,
}

#[derive(Deserialize)]
struct Turn {
    id: String,
    status: String,
    error: Option<TurnError>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TurnError {
    codex_error_info: Option<Value>,
}

impl Turn {
    fn outcome(&self) -> Result<Option<TextTurnOutcome>, ProbeError> {
        use TextTurnOutcome::*;
        let result = match self.status.as_str() {
            "inProgress" => return Ok(None),
            "completed" => Completed,
            "interrupted" => Interrupted,
            "failed" => match self
                .error
                .as_ref()
                .and_then(|error| error.codex_error_info.as_ref())
                .and_then(Value::as_str)
            {
                Some("usageLimitExceeded") => Quota,
                Some("unauthorized") => SignInRequired,
                _ => Failed,
            },
            _ => return Err(ProbeError::Protocol),
        };
        Ok(Some(result))
    }
}

/// Run one explicit text message with the caller-selected native policy.
/// The caller checks local account ownership and provides a private, scoped home.
/// This entry point still owns a one-shot connection; it never reuses a process.
pub fn run_text_turn<'a, 'b>(
    executable: &Path,
    home: &Path,
    project: &Path,
    thread_id: Option<&str>,
    input: impl Into<TurnInput<'a>>,
    control: impl Into<TurnControl<'b>>,
    mut event: impl FnMut(TextEvent) -> Result<(), ProbeError>,
) -> Result<TextTurnOutcome, ProbeError> {
    let prepared = prepare_turn(input.into(), control.into())?;
    if prepared.control.stop.load(Ordering::Relaxed) {
        return Ok(TextTurnOutcome::Interrupted);
    }
    let home = scoped_home(home, project)?;
    let mut command = app_server_command(executable, &home, "cli_auth_credentials_store=\"file\"")?;
    command.args(["-c", "features.hooks=false"]);
    run_server(command, |transport| {
        initialize(transport, &home)?;
        run_prepared_turn(
            transport,
            TurnWorkspace {
                home: &home,
                project,
                resume_checkpoint: None,
            },
            thread_id,
            prepared,
            &mut event,
        )
    })
}

/// Execute another turn on an already initialized App Server connection.
/// The caller owns the connection, authorized scope and idle-session policy.
pub(super) fn run_text_turn_on_initialized_transport<'a, 'b>(
    transport: &mut Transport<impl Write>,
    workspace: TurnWorkspace<'_>,
    thread_id: Option<&str>,
    input: impl Into<TurnInput<'a>>,
    control: impl Into<TurnControl<'b>>,
    mut event: impl FnMut(TextEvent) -> Result<(), ProbeError>,
) -> Result<TextTurnOutcome, ProbeError> {
    let prepared = prepare_turn(input.into(), control.into())?;
    if prepared.control.stop.load(Ordering::Relaxed) {
        return Ok(TextTurnOutcome::Interrupted);
    }
    run_prepared_turn(transport, workspace, thread_id, prepared, &mut event)
}

fn run_prepared_turn(
    transport: &mut Transport<impl Write>,
    workspace: TurnWorkspace<'_>,
    thread_id: Option<&str>,
    prepared: PreparedTurn<'_, '_>,
    event: &mut impl FnMut(TextEvent) -> Result<(), ProbeError>,
) -> Result<TextTurnOutcome, ProbeError> {
    run_initialized_turn(
        transport,
        workspace,
        thread_id,
        prepared.input,
        prepared.items,
        prepared.control,
        event,
    )
}

/// Execute a single explicitly requested turn on an already initialized
/// transport. No process spawn, initialization, retries or account selection
/// here. The owner is responsible for serial access and connection lifetime.
fn run_initialized_turn(
    transport: &mut Transport<impl Write>,
    workspace: TurnWorkspace<'_>,
    thread_id: Option<&str>,
    input: TurnInput<'_>,
    mut items: Vec<Value>,
    control: TurnControl<'_>,
    event: &mut impl FnMut(TextEvent) -> Result<(), ProbeError>,
) -> Result<TextTurnOutcome, ProbeError> {
    let TurnWorkspace {
        home,
        project,
        resume_checkpoint,
    } = workspace;
    let stop = control.stop;
    if stop.load(Ordering::Relaxed) {
        return Ok(TextTurnOutcome::Interrupted);
    }
    if let Some(choice) = control.model_choice {
        // Use the same initialized connection and account for discovery and
        // execution. Never substitute another model on catalog failure.
        let catalog = models::read_catalog(transport)?;
        let image = input
            .attachments
            .iter()
            .any(|item| matches!(item, TurnAttachment::Image(_)));
        choice.validate(&catalog, image)?;
    }
    let selected = skills::select(transport, home, project, input.skills)?;
    if !selected.names.is_empty() {
        let mentions = selected
            .names
            .iter()
            .map(|name| format!("${name}"))
            .collect::<Vec<_>>();
        items.push(text_item(&mentions.join(" ")));
        items.extend(selected.inputs);
        enforce_input_size(&items)?;
    }
    if stop.load(Ordering::Relaxed) {
        return Ok(TextTurnOutcome::Interrupted);
    }
    let thread = open_thread(
        transport,
        project,
        thread_id,
        approval_policy(control.review.is_some()),
        control.full_access,
        control.workspace_write,
        control.model_choice.map(|choice| choice.model.as_str()),
    )?;
    event(TextEvent::Thread {
        id: thread.thread.id.clone(),
        model: thread.model,
    })?;
    for update in thread.mcp_startup {
        event(TextEvent::McpStartup(update))?;
    }
    if stop.load(Ordering::Relaxed) {
        return Ok(TextTurnOutcome::Interrupted);
    }
    if !selected.names.is_empty() {
        event(TextEvent::Skills(selected.names))?;
    }
    let usage = UsageTracker::with_checkpoint(
        thread_id.is_some(),
        thread.restored_usage,
        resume_checkpoint,
        control.token_budget,
    );
    run_turn(
        transport,
        &thread.thread.id,
        project,
        Value::Array(items),
        control,
        usage,
        event,
    )
}

fn open_thread(
    transport: &mut Transport<impl Write>,
    project: &Path,
    thread_id: Option<&str>,
    policy: &str,
    full_access: bool,
    workspace_write: bool,
    requested_model: Option<&str>,
) -> Result<ThreadStart, ProbeError> {
    if full_access && (policy != "never" || workspace_write)
        || workspace_write && policy != "on-request"
    {
        return Err(ProbeError::Policy);
    }
    let sandbox = if full_access {
        "danger-full-access"
    } else if workspace_write {
        "workspace-write"
    } else {
        "read-only"
    };
    let mut params = json!({
        "cwd": project, "modelProvider": "openai", "approvalPolicy": policy, "sandbox": sandbox,
    });
    if let Some(model) = requested_model {
        params["model"] = json!(model);
    }
    if policy == "on-request" {
        params["approvalsReviewer"] = json!("user");
    }
    let method = if let Some(thread) = thread_id {
        verify_thread(transport, project, thread)?;
        params["threadId"] = json!(thread);
        params["excludeTurns"] = json!(true);
        "thread/resume"
    } else {
        params["ephemeral"] = json!(false);
        "thread/start"
    };
    let mut updates: Vec<(String, McpStartup)> = Vec::new();
    let mut restored_usage = None;
    let mut result: ThreadStart =
        transport.request_observing(method, params, TIMEOUT, |method, params| {
            if method == USAGE_METHOD {
                if let Some(update) = thread_id.and_then(|thread| usage_update(thread, params)) {
                    restored_usage = Some(update);
                }
                return;
            }
            if method != "mcpServer/startupStatus/updated" {
                return;
            }
            let Some((thread, update)) = mcp_startup(params) else {
                return;
            };
            if thread_id.is_some_and(|expected| expected != thread) {
                return;
            }
            if let Some((_, previous)) = updates
                .iter_mut()
                .find(|(id, previous)| id == thread && previous.same_registration(&update))
            {
                *previous = update;
            } else if updates.len() < MCP_STARTUP_LIMIT {
                updates.push((thread.to_owned(), update));
            }
        })?;
    if !valid_id(&result.thread.id)
        || thread_id.is_some_and(|expected| result.thread.id != expected)
        || !same_project(&result.thread.cwd, project)
        || !same_project(&result.cwd, project)
    {
        return Err(ProbeError::Scope);
    }
    if requested_model.is_some_and(|model| result.model != model) {
        return Err(ProbeError::ModelUnavailable);
    }
    // A resumed thread reports its saved permissions. The requested policy
    // for this operation is supplied again on turn/start below; the App Server
    // schema defines approvalPolicy and sandboxPolicy as current-turn overrides:
    // https://github.com/openai/codex/blob/rust-v0.179.0/codex-rs/app-server-protocol/schema/typescript/v2/TurnStartParams.ts
    // New threads must acknowledge their initial policy before we continue.
    let must_match_initial_policy = thread_id.is_none();
    if result.model_provider != "openai"
        || (must_match_initial_policy
            && (result.approval_policy != policy
                || (policy == "on-request"
                    && result.approvals_reviewer.as_deref() != Some("user"))
                || !sandbox_matches(&result.sandbox, full_access, workspace_write, project)))
    {
        return Err(ProbeError::Policy);
    }
    for (thread, update) in updates {
        if thread == result.thread.id {
            update.record(&mut result.mcp_startup);
        }
    }
    result.restored_usage = restored_usage;
    Ok(result)
}

fn sandbox_matches(
    sandbox: &Sandbox,
    full_access: bool,
    workspace_write: bool,
    project: &Path,
) -> bool {
    if full_access {
        sandbox.kind == "dangerFullAccess"
    } else if workspace_write {
        sandbox.kind == "workspaceWrite"
            && !sandbox.network_access
            && sandbox
                .writable_roots
                .iter()
                .all(|root| same_project(root, project))
    } else {
        sandbox.kind == "readOnly" && !sandbox.network_access
    }
}

fn run_turn(
    transport: &mut Transport<impl Write>,
    thread: &str,
    project: &Path,
    input: Value,
    control: TurnControl<'_>,
    mut usage: UsageTracker,
    event: &mut impl FnMut(TextEvent) -> Result<(), ProbeError>,
) -> Result<TextTurnOutcome, ProbeError> {
    let TurnControl {
        stop,
        review,
        full_access,
        workspace_write,
        steering,
        command_logs,
        model_choice,
        ..
    } = control;
    if full_access && (review.is_some() || workspace_write) || workspace_write && review.is_none() {
        return Err(ProbeError::Policy);
    }
    let sandbox = if full_access {
        json!({"type": "dangerFullAccess"})
    } else if workspace_write {
        json!({"type": "workspaceWrite", "writableRoots": [project], "networkAccess": false})
    } else {
        json!({"type": "readOnly", "networkAccess": false})
    };
    let mut params = json!({
        "threadId": thread, "input": input,
        "approvalPolicy": approval_policy(review.is_some()),
        "sandboxPolicy": sandbox
    });
    if review.is_some() {
        params["approvalsReviewer"] = json!("user");
    }
    if let Some(choice) = model_choice {
        params["model"] = json!(choice.model);
        params["effort"] = json!(choice.effort);
    }
    let request = transport.dispatch("turn/start", params)?;
    let started_at = Instant::now();
    let mut acknowledged = false;
    let mut observed_turn = None;
    let mut interrupt = None;
    let mut pending_steer: Option<PendingSteer> = None;
    let mut steering_closed = false;
    let mut terminal = None;
    let mut approvals = review.map(|_| Reviews::new(project));
    let mut commands = Commands::new(project).with_log_capture(command_logs.is_some());
    let result = (|| loop {
        if acknowledged {
            if let Some(result) = terminal {
                // A terminal notification can arrive before the reply to a
                // steering request already on the wire. Retain the outcome
                // and allow that reply its original bounded acknowledgement
                // window. No new request is sent after terminal status.
                match pending_steer.as_mut() {
                    None => return Ok(result),
                    Some(pending) => {
                        if pending.check_timeout() {
                            return Ok(result);
                        }
                    }
                }
            }
        }
        let elapsed = started_at.elapsed();
        if (!acknowledged && elapsed >= TIMEOUT)
            || (terminal.is_none()
                && interrupt.is_some_and(|(_, sent, _): (_, Instant, _)| sent.elapsed() >= TIMEOUT))
        {
            return Err(ProbeError::Timeout);
        }
        let stopping = interrupt.is_some()
            || stop.load(Ordering::Relaxed)
            || usage.budget_reached()
            || elapsed >= MAX_TURN_TIME;
        if terminal.is_none() {
            if let Some(approvals) = approvals.as_mut() {
                let decision = review
                    .filter(|_| acknowledged)
                    .and_then(|decisions| decisions.try_recv().ok());
                approvals.update(transport, stopping, decision, event)?;
            }
        }
        if interrupt.is_none() && terminal.is_none() && stopping {
            if let Some(turn) = &observed_turn {
                let id = transport.dispatch(
                    "turn/interrupt",
                    json!({"threadId": thread, "turnId": turn}),
                )?;
                interrupt = Some((id, Instant::now(), false));
            }
        }
        if let Some(pending) = pending_steer.as_mut() {
            if pending.check_timeout() {
                steering_closed = true;
            }
        }
        if steering_closed || stopping || review.is_some() {
            // Do not leave an unsent request waiting for the end of a long turn.
            if let Some(requests) = steering {
                if let Ok(request) = requests.try_recv() {
                    drop(request);
                }
            }
        }
        // Only an acknowledged, live turn can receive user steering. Keep one
        // wire request in flight. Do not change sandbox, model or account.
        if acknowledged
            && terminal.is_none()
            && !stopping
            && review.is_none()
            && !steering_closed
            && pending_steer.is_none()
        {
            if let (Some(requests), Some(turn)) = (steering, observed_turn.as_deref()) {
                if let Ok(request) = requests.try_recv() {
                    pending_steer = request.dispatch(transport, thread, turn)?;
                }
            }
        }
        let frame = match transport.receive(STOP_CHECK) {
            Ok(Some(frame)) => frame,
            Ok(None) => continue,
            // A confirmed terminal result is still authoritative if the
            // process closes while a steering acknowledgement is outstanding.
            // PendingSteer::drop reports Unknown, not Accepted or NotSent.
            Err(ProbeError::Disconnected) if acknowledged && terminal.is_some() => {
                return terminal.ok_or(ProbeError::Protocol);
            }
            Err(error) => return Err(error),
        };
        match frame {
            Frame::Result(id, value) if id == request && !acknowledged => {
                let response: TurnInfo =
                    serde_json::from_value(value).map_err(|_| ProbeError::Protocol)?;
                observe_turn(&mut observed_turn, &response.turn.id)?;
                event(TextEvent::Turn {
                    id: response.turn.id.clone(),
                })?;
                acknowledged = true;
                if let Some(sample) = usage.acknowledged(&response.turn.id) {
                    event(TextEvent::Usage(sample))?;
                }
                let outcome = response.turn.outcome()?;
                if terminal.is_none() {
                    terminal = outcome;
                } else if outcome.is_some() && terminal != outcome {
                    return Err(ProbeError::Protocol);
                }
            }
            Frame::Result(id, value)
                if pending_steer
                    .as_ref()
                    .is_some_and(|pending| pending.id == id) =>
            {
                pending_steer
                    .take()
                    .ok_or(ProbeError::Protocol)?
                    .accepted(&value)?;
            }
            Frame::Rejected(id, code)
                if pending_steer
                    .as_ref()
                    .is_some_and(|pending| pending.id == id) =>
            {
                pending_steer
                    .take()
                    .ok_or(ProbeError::Protocol)?
                    .rejected(code);
                if code == -32601 {
                    steering_closed = true;
                }
            }
            Frame::Result(id, value)
                if interrupt.is_some_and(|(request, _, ack)| id == request && !ack) =>
            {
                if !value.is_object() {
                    return Err(ProbeError::Protocol);
                }
                if let Some((_, _, ack)) = &mut interrupt {
                    *ack = true;
                }
            }
            Frame::Rejected(id, code) if id == request && !acknowledged => {
                return Err(if code == -32601 {
                    ProbeError::Unsupported
                } else {
                    ProbeError::Rejected
                })
            }
            Frame::Rejected(id, _) if interrupt.is_some_and(|(request, _, _)| id == request) => {
                // The turn may have finished while the stop request crossed the wire.
                // Wait for its authoritative terminal notification within the same deadline.
            }
            Frame::Notification { method, params }
                if method == USAGE_METHOD && terminal.is_none() =>
            {
                let turn = if acknowledged {
                    observed_turn.as_deref()
                } else {
                    None
                };
                if let Some(sample) =
                    usage_update(thread, &params).and_then(|update| usage.received(update, turn))
                {
                    event(TextEvent::Usage(sample))?;
                }
            }
            Frame::Notification { method, params } if terminal.is_none() => {
                if let Some(approvals) = approvals.as_mut() {
                    if method == "serverRequest/resolved" {
                        if params["threadId"] != thread {
                            return Err(ProbeError::Scope);
                        }
                        if approvals.resolved(&params["requestId"]) {
                            event(TextEvent::Approval(None))?;
                        }
                    }
                    if params["item"]["type"] == "fileChange"
                        && matches!(method.as_str(), "item/started" | "item/completed")
                    {
                        observe_item(thread, &mut observed_turn, &params)?;
                        if method == "item/started" {
                            approvals.started(&params["item"])?;
                        } else if approvals.completed(&params["item"]["id"]) {
                            event(TextEvent::Approval(None))?;
                        }
                    }
                }
                terminal = notification(
                    thread,
                    &mut observed_turn,
                    &method,
                    params,
                    &mut commands,
                    event,
                )?;
            }
            Frame::Notification { .. } => (),
            Frame::ServerRequest { id, method, params } if terminal.is_none() => {
                let approvals = approvals.as_mut().ok_or(ProbeError::ServerRequest)?;
                observe_item(thread, &mut observed_turn, &params)?;
                let prompt = approvals.take_request(id.clone(), &method, &params)?;
                if stopping || stop.load(Ordering::Relaxed) {
                    if prompt.is_some() {
                        approvals.resolved(&id);
                    }
                    transport.decide(&id, "cancel")?;
                } else if let Some(prompt) = prompt {
                    event(TextEvent::Approval(Some(prompt)))?;
                } else {
                    transport.decide(&id, "decline")?;
                }
            }
            Frame::ServerRequest { .. } => return Err(ProbeError::ServerRequest),
            _ => return Err(ProbeError::Protocol),
        }
    })();
    if acknowledged
        && (result.is_ok() || matches!(result, Err(ProbeError::Disconnected | ProbeError::Timeout)))
    {
        if let Some(logs) = command_logs {
            *logs = commands.into_logs();
        }
    }
    result
}

fn observe_item(
    thread: &str,
    observed_turn: &mut Option<String>,
    params: &Value,
) -> Result<(), ProbeError> {
    if params["threadId"] != thread {
        return Err(ProbeError::Scope);
    }
    observe_turn(
        observed_turn,
        params["turnId"].as_str().ok_or(ProbeError::Protocol)?,
    )
}

fn observe_turn(previous: &mut Option<String>, id: &str) -> Result<(), ProbeError> {
    if !valid_id(id) || previous.as_ref().is_some_and(|expected| id != expected) {
        return Err(ProbeError::Scope);
    }
    if previous.is_none() {
        *previous = Some(id.to_owned());
    }
    Ok(())
}

fn notification(
    thread: &str,
    observed_turn: &mut Option<String>,
    method: &str,
    params: Value,
    commands: &mut Commands<'_>,
    event: &mut impl FnMut(TextEvent) -> Result<(), ProbeError>,
) -> Result<Option<TextTurnOutcome>, ProbeError> {
    if method == "mcpServer/startupStatus/updated" {
        if let Some((_, update)) =
            mcp_startup(&params).filter(|(native_thread, _)| *native_thread == thread)
        {
            event(TextEvent::McpStartup(update))?;
        }
        return Ok(None);
    }
    let command_event = match method {
        "item/commandExecution/outputDelta" => {
            observe_item(thread, observed_turn, &params)?;
            commands
                .delta(&params)?
                .map_or(CommandUpdate::None, CommandUpdate::Activity)
        }
        "item/started" | "item/completed" if params["item"]["type"] == "commandExecution" => {
            observe_item(thread, observed_turn, &params)?;
            commands.item(&params["item"], method == "item/completed")?
        }
        _ => CommandUpdate::None,
    };
    match command_event {
        CommandUpdate::Activity(command) => {
            event(TextEvent::Command(command))?;
            return Ok(None);
        }
        CommandUpdate::Limited => {
            event(TextEvent::CommandLimit)?;
            return Ok(None);
        }
        CommandUpdate::None => (),
    }
    if !matches!(
        method,
        "turn/started" | "turn/completed" | "item/agentMessage/delta" | "item/completed"
    ) {
        return Ok(None);
    }
    if params["threadId"].as_str() != Some(thread) {
        return Err(ProbeError::Scope);
    }
    if matches!(method, "turn/started" | "turn/completed") {
        let payload: TurnInfo = serde_json::from_value(params).map_err(|_| ProbeError::Protocol)?;
        observe_turn(observed_turn, &payload.turn.id)?;
        let outcome = payload.turn.outcome()?;
        if (method == "turn/completed") != outcome.is_some() {
            return Err(ProbeError::Protocol);
        }
        return Ok(outcome);
    }
    observe_item(thread, observed_turn, &params)?;
    let (id, text) = if method == "item/agentMessage/delta" {
        (&params["itemId"], params["delta"].as_str())
    } else {
        let item = &params["item"];
        if item["type"].as_str() != Some("agentMessage") {
            return Ok(None);
        }
        (&item["id"], item["text"].as_str())
    };
    let item = id
        .as_str()
        .filter(|id| valid_id(id))
        .ok_or(ProbeError::Protocol)?
        .to_owned();
    let text = text.ok_or(ProbeError::Protocol)?.to_owned();
    event(if method == "item/agentMessage/delta" {
        TextEvent::Delta { item, text }
    } else {
        TextEvent::Message { item, text }
    })?;
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::read_frame;
    use std::{io::Cursor, sync::mpsc};

    #[test]
    fn initialized_turn_operations_share_request_sequence_without_reinitializing() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path().canonicalize().unwrap();
        let thread = |id: u64, name: &str| {
            json!({"id":id,"result":{
                "thread":{"id":name,"cwd":root},"cwd":root,"model":"fixture",
                "modelProvider":"openai","approvalPolicy":"never","sandbox":{"type":"readOnly"}
            }})
        };
        let completed = |id: u64, name: &str| {
            json!({"id":id,"result":{
                "turn":{"id":name,"status":"completed"}
            }})
        };
        let mut output = Vec::new();
        let mut transport = frames(
            &mut output,
            &[
                thread(1, "thread-one"),
                completed(2, "turn-one"),
                thread(3, "thread-two"),
                completed(4, "turn-two"),
            ],
        );
        let stop = AtomicBool::new(false);
        let mut observed = Vec::new();
        for prompt in ["first", "second"] {
            let input = TurnInput::from(prompt);
            let items = input.encode().unwrap();
            assert_eq!(
                run_initialized_turn(
                    &mut transport,
                    TurnWorkspace {
                        home: &root,
                        project: &root,
                        resume_checkpoint: None,
                    },
                    None,
                    input,
                    items,
                    TurnControl::from(&stop),
                    &mut |event| {
                        if let TextEvent::Thread { id, .. } = event {
                            observed.push(id);
                        }
                        Ok(())
                    },
                )
                .unwrap(),
                TextTurnOutcome::Completed
            );
        }
        drop(transport);
        assert_eq!(observed, ["thread-one", "thread-two"]);
        let sent: Vec<Value> = String::from_utf8(output)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(sent.len(), 4);
        for (index, request) in sent.iter().enumerate() {
            assert_eq!(request["id"], (index + 1) as u64);
            assert_eq!(
                request["method"],
                if index % 2 == 0 {
                    "thread/start"
                } else {
                    "turn/start"
                }
            );
        }
    }

    #[test]
    fn refuses_command_output_from_a_different_turn() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path().canonicalize().unwrap();
        let mut input = Vec::new();
        let mut connection = frames(
            &mut input,
            &[
                turn_reply("inProgress"),
                json!({"method":"item/started","params":{"threadId":"fixture-thread","turnId":"fixture-turn",
                "item":{"id":"fixture-command","cwd":root,"type":"commandExecution","command":"fixture","status":"inProgress"}}}),
                json!({"method":"item/commandExecution/outputDelta","params":{"threadId":"fixture-thread",
                    "turnId":"fixture-turn","itemId":"fixture-command","delta":"in-scope output\n"}}),
                json!({"method":"item/commandExecution/outputDelta","params":{"threadId":"fixture-thread",
                "turnId":"different-turn","itemId":"fixture-command","delta":"foreign output\n"}}),
            ],
        );
        let mut activity = Vec::new();
        let result = run_turn(
            &mut connection,
            "fixture-thread",
            &root,
            json!([]),
            (&AtomicBool::new(false)).into(),
            UsageTracker::new(false, None, None),
            &mut |event| {
                if let TextEvent::Command(command) = event {
                    activity.push(serde_json::to_value(command).unwrap());
                }
                Ok(())
            },
        );
        assert_eq!(result, Err(ProbeError::Scope));
        assert_eq!(activity.len(), 2);
        assert_eq!(activity[0]["output"], "");
        assert_eq!(activity[1]["output"], "in-scope output\n");
    }

    pub(super) fn frames<'a>(
        input: &'a mut Vec<u8>,
        values: &[Value],
    ) -> Transport<&'a mut Vec<u8>> {
        let (sender, receiver) = mpsc::channel();
        for value in values {
            let line = format!("{value}\n");
            sender
                .send(read_frame(&mut Cursor::new(line), &mut Vec::new()))
                .unwrap();
        }
        Transport::new(input, receiver)
    }

    pub(super) fn turn_reply(status: &str) -> Value {
        json!({"id":1,"result":{"turn":{"id":"fixture-turn","status":status}}})
    }

    pub(super) fn completed(status: &str, error: Value) -> Value {
        json!({"method":"turn/completed","params":{"threadId":"fixture-thread","turn":{
            "id":"fixture-turn","status":status,"error":error
        }}})
    }

    #[test]
    fn an_acknowledged_token_limit_interrupts_the_current_turn_only() {
        let reading = |thread: &str, turn: &str, count: u64| {
            let counts = json!({"inputTokens":count,"cachedInputTokens":0,"outputTokens":0,"reasoningOutputTokens":0,"totalTokens":count});
            json!({"method":USAGE_METHOD,"params":{"threadId":thread,"turnId":turn,"tokenUsage":{"total":counts,"last":counts}}})
        };
        let mut output = Vec::new();
        let mut transport = frames(
            &mut output,
            &[
                reading("fixture-thread", "previous-turn", 90),
                reading("fixture-thread", "fixture-turn", 100),
                turn_reply("inProgress"),
                reading("another-thread", "fixture-turn", 300),
                reading("fixture-thread", "fixture-turn", 100),
                reading("fixture-thread", "fixture-turn", 114),
                json!({"id":2,"result":{}}),
                completed("interrupted", Value::Null),
            ],
        );
        let mut readings = Vec::new();
        let stop = AtomicBool::new(false);
        let outcome = run_turn(
            &mut transport,
            "fixture-thread",
            Path::new("."),
            json!([]),
            TurnControl::from(&stop).with_token_budget(Some(20)),
            UsageTracker::new(true, None, Some(20)),
            &mut |event| {
                if let TextEvent::Usage(sample) = event {
                    readings.push((sample.turn.unwrap().total_tokens, sample.budget_reached));
                }
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(outcome, TextTurnOutcome::Interrupted);
        assert_eq!(readings, [(10, false), (24, true)]);
        let lines: Vec<Value> = String::from_utf8(output)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1]["method"], "turn/interrupt");
        assert_eq!(
            lines[1]["params"],
            json!({"threadId":"fixture-thread","turnId":"fixture-turn"})
        );
    }

    #[test]
    fn preserves_early_mcp_updates_only_for_the_acknowledged_thread() {
        let project = tempfile::tempdir().unwrap();
        let root = project.path().canonicalize().unwrap();
        let status = |thread: &str, name: &str, state: &str| {
            json!({"method":"mcpServer/startupStatus/updated","params":{"threadId":thread,
                "name":name,"status":state,"error":"synthetic private detail"}})
        };
        let mut input = Vec::new();
        let mut transport = frames(
            &mut input,
            &[
                status("foreign-thread", "foreign", "failed"),
                status("fixture-thread", "configured-mcp", "starting"),
                status("fixture-thread", "configured-mcp", "ready"),
                json!({"id":1,"result":{"thread":{"id":"fixture-thread","cwd":root},"cwd":root,
                "model":"fixture","modelProvider":"openai","approvalPolicy":"never","sandbox":{"type":"readOnly"}}}),
            ],
        );
        let opened = open_thread(&mut transport, &root, None, "never", false, false, None).unwrap();
        assert_eq!(opened.mcp_startup.len(), 1);
        assert_eq!(opened.mcp_startup[0].name, "configured-mcp");
        assert_eq!(opened.mcp_startup[0].state, crate::McpStartupState::Ready);
        assert!(!serde_json::to_string(&opened.mcp_startup)
            .unwrap()
            .contains("synthetic private detail"));
    }

    #[test]
    fn explicit_model_mismatch_stops_before_turn_dispatch() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path().canonicalize().unwrap();
        let mut output = Vec::new();
        let mut transport = frames(
            &mut output,
            &[json!({"id":1,"result":{
                "thread":{"id":"fixture-thread","cwd":root},"cwd":root,"model":"other-model",
                "modelProvider":"openai","approvalPolicy":"never","sandbox":{"type":"readOnly"}
            }})],
        );
        assert!(matches!(
            open_thread(
                &mut transport,
                &root,
                None,
                "never",
                false,
                false,
                Some("selected-model")
            ),
            Err(ProbeError::ModelUnavailable)
        ));
        drop(transport);
        let sent: Value = serde_json::from_slice(&output).unwrap();
        assert_eq!(sent["params"]["model"], "selected-model");
        assert_eq!(sent["method"], "thread/start");
    }

    #[test]
    fn explicit_effort_is_forwarded_to_native_turn() {
        let mut output = Vec::new();
        let mut transport = frames(
            &mut output,
            &[json!({"id":1,"result":{
                "turn":{"id":"fixture-turn","status":"completed"}
            }})],
        );
        let stop = AtomicBool::new(false);
        let choice = ModelChoice {
            model: "selected-model".into(),
            effort: "high".into(),
        };
        assert_eq!(
            run_turn(
                &mut transport,
                "fixture-thread",
                Path::new("."),
                json!([]),
                TurnControl::from(&stop).with_model_choice(Some(&choice)),
                UsageTracker::new(false, None, None),
                &mut |_| Ok(())
            )
            .unwrap(),
            TextTurnOutcome::Completed
        );
        drop(transport);
        let sent: Value = serde_json::from_slice(&output).unwrap();
        assert_eq!(sent["params"]["model"], "selected-model");
        assert_eq!(sent["params"]["effort"], "high");
    }

    #[test]
    fn full_access_requires_matching_native_policy_without_fallback() {
        let project = tempfile::tempdir().unwrap();
        let root = project.path().canonicalize().unwrap();
        for (requested, returned, accepted) in [
            (true, "dangerFullAccess", true),
            (true, "readOnly", false),
            (false, "dangerFullAccess", false),
        ] {
            let mut input = Vec::new();
            let mut transport = frames(
                &mut input,
                &[json!({"id":1,"result":{
                    "thread":{"id":"fixture-thread","cwd":root},"cwd":root,"model":"fixture",
                    "modelProvider":"openai","approvalPolicy":"never","sandbox":{"type":returned}
                }})],
            );
            let opened = open_thread(&mut transport, &root, None, "never", requested, false, None);
            assert_eq!(opened.is_ok(), accepted);
            if !accepted {
                assert!(matches!(opened, Err(ProbeError::Policy)));
            }
            drop(transport);
            let request: Value = serde_json::from_slice(&input).unwrap();
            assert_eq!(request["params"]["approvalPolicy"], "never");
            assert_eq!(
                request["params"]["sandbox"],
                if requested {
                    "danger-full-access"
                } else {
                    "read-only"
                }
            );
        }
    }

    #[test]
    fn full_access_turn_uses_native_policy() {
        let mut input = Vec::new();
        let mut connection = frames(
            &mut input,
            &[
                turn_reply("inProgress"),
                completed("completed", Value::Null),
            ],
        );
        assert_eq!(
            run_turn(
                &mut connection,
                "fixture-thread",
                Path::new("."),
                json!([]),
                TurnControl::full_access(&AtomicBool::new(false)),
                UsageTracker::new(false, None, None),
                &mut |_| Ok(()),
            )
            .unwrap(),
            TextTurnOutcome::Completed
        );
        drop(connection);
        let request: Value = serde_json::from_slice(&input).unwrap();
        assert_eq!(request["params"]["approvalPolicy"], "never");
        assert_eq!(
            request["params"]["sandboxPolicy"],
            json!({"type":"dangerFullAccess"})
        );
        assert!(request["params"].get("approvalsReviewer").is_none());
    }

    #[test]
    fn workspace_write_requires_the_matching_native_policy_without_fallback() {
        let project = tempfile::tempdir().unwrap();
        let root = project.path().canonicalize().unwrap();
        for (requested, returned, accepted) in [
            (true, "workspaceWrite", true),
            (true, "readOnly", false),
            (false, "workspaceWrite", false),
        ] {
            let mut input = Vec::new();
            let mut transport = frames(
                &mut input,
                &[json!({"id":1,"result":{
                    "thread":{"id":"fixture-thread","cwd":root},"cwd":root,"model":"fixture",
                    "modelProvider":"openai","approvalPolicy":"on-request","approvalsReviewer":"user",
                    "sandbox":{"type":returned,"networkAccess":false}
                }})],
            );
            let opened = open_thread(
                &mut transport,
                &root,
                None,
                "on-request",
                false,
                requested,
                None,
            );
            assert_eq!(opened.is_ok(), accepted);
            if !accepted {
                assert!(matches!(opened, Err(ProbeError::Policy)));
            }
            drop(transport);
            let request: Value = serde_json::from_slice(&input).unwrap();
            assert_eq!(request["params"]["approvalPolicy"], "on-request");
            assert_eq!(request["params"]["approvalsReviewer"], "user");
            assert_eq!(
                request["params"]["sandbox"],
                if requested {
                    "workspace-write"
                } else {
                    "read-only"
                }
            );
        }
    }

    #[test]
    fn workspace_write_rejects_extra_native_writable_roots() {
        let project = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let root = project.path().canonicalize().unwrap();
        let outside = outside.path().canonicalize().unwrap();
        let mut input = Vec::new();
        let mut transport = frames(
            &mut input,
            &[json!({"id":1,"result":{
                "thread":{"id":"fixture-thread","cwd":root},"cwd":root,"model":"fixture",
                "modelProvider":"openai","approvalPolicy":"on-request","approvalsReviewer":"user",
                "sandbox":{"type":"workspaceWrite","networkAccess":false,"writableRoots":[outside]}
            }})],
        );
        assert!(matches!(
            open_thread(&mut transport, &root, None, "on-request", false, true, None),
            Err(ProbeError::Policy)
        ));
    }

    #[test]
    fn workspace_write_turn_uses_native_sandbox_and_user_approvals() {
        let mut input = Vec::new();
        let mut connection = frames(
            &mut input,
            &[
                turn_reply("inProgress"),
                completed("completed", Value::Null),
            ],
        );
        let (_sender, receiver) = mpsc::sync_channel(1);
        assert_eq!(
            run_turn(
                &mut connection,
                "fixture-thread",
                Path::new("."),
                json!([]),
                TurnControl::workspace_write(&AtomicBool::new(false), &receiver),
                UsageTracker::new(false, None, None),
                &mut |_| Ok(()),
            )
            .unwrap(),
            TextTurnOutcome::Completed
        );
        drop(connection);
        let request: Value = serde_json::from_slice(&input).unwrap();
        assert_eq!(request["params"]["approvalPolicy"], "on-request");
        assert_eq!(request["params"]["approvalsReviewer"], "user");
        assert_eq!(
            request["params"]["sandboxPolicy"],
            json!({"type":"workspaceWrite","writableRoots":["."],"networkAccess":false})
        );
    }

    #[test]
    fn full_access_does_not_automatically_accept_unexpected_server_requests() {
        let mut input = Vec::new();
        let mut connection = frames(
            &mut input,
            &[
                turn_reply("inProgress"),
                json!({"id": "unexpected", "method":"item/commandExecution/requestApproval",
                "params":{"threadId":"fixture-thread","turnId":"fixture-turn","itemId":"command"}}),
            ],
        );
        let outcome = run_turn(
            &mut connection,
            "fixture-thread",
            Path::new("."),
            json!([]),
            TurnControl::full_access(&AtomicBool::new(false)),
            UsageTracker::new(false, None, None),
            &mut |_| Ok(()),
        );
        assert!(matches!(outcome, Err(ProbeError::ServerRequest)));
        drop(connection);
        let sent: Vec<Value> = String::from_utf8(input)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0]["method"], "turn/start");
    }

    #[test]
    fn steering_requires_acknowledged_turn_and_matching_wire_reply() {
        use crate::SteerResult;
        let (sender, receiver) = mpsc::sync_channel(1);
        let (steer, result) = SteerRequest::new("fixture-turn".into(), "focus on tests".into());
        sender.send(steer).unwrap();
        let mut input = Vec::new();
        let mut connection = frames(
            &mut input,
            &[
                turn_reply("inProgress"),
                json!({"id":2,"result":{"turnId":"fixture-turn"}}),
                completed("completed", Value::Null),
            ],
        );
        assert_eq!(
            run_turn(
                &mut connection,
                "fixture-thread",
                Path::new("."),
                json!([]),
                TurnControl::from(&AtomicBool::new(false)).with_steering(&receiver),
                UsageTracker::new(false, None, None),
                &mut |_| Ok(()),
            )
            .unwrap(),
            TextTurnOutcome::Completed
        );
        assert_eq!(result.try_recv().unwrap(), SteerResult::Accepted);
        drop(connection);
        let sent: Vec<Value> = String::from_utf8(input)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(sent.len(), 2);
        assert_eq!(
            sent[1],
            json!({"id":2,"method":"turn/steer","params":{
                "threadId":"fixture-thread","expectedTurnId":"fixture-turn",
                "input":[{"type":"text","text":"focus on tests","text_elements":[]}]
            }})
        );
    }

    #[test]
    fn steering_rejects_stale_turn_without_dispatch() {
        use crate::SteerResult;
        let (sender, receiver) = mpsc::sync_channel(1);
        let (steer, result) = SteerRequest::new("old-turn".into(), "do not replay".into());
        sender.send(steer).unwrap();
        let mut input = Vec::new();
        let mut connection = frames(
            &mut input,
            &[
                turn_reply("inProgress"),
                completed("completed", Value::Null),
            ],
        );
        assert_eq!(
            run_turn(
                &mut connection,
                "fixture-thread",
                Path::new("."),
                json!([]),
                TurnControl::from(&AtomicBool::new(false)).with_steering(&receiver),
                UsageTracker::new(false, None, None),
                &mut |_| Ok(()),
            )
            .unwrap(),
            TextTurnOutcome::Completed
        );
        assert_eq!(result.try_recv().unwrap(), SteerResult::NotSent);
        drop(connection);
        assert_eq!(String::from_utf8(input).unwrap().lines().count(), 1);
    }

    #[test]
    fn steering_distinguishes_unsupported_and_unacknowledged_completion() {
        use crate::SteerResult;
        for (reply, expected) in [
            (
                Some(json!({"id":2,"error":{"code":-32601}})),
                SteerResult::Unsupported,
            ),
            (None, SteerResult::Unknown),
        ] {
            let (sender, receiver) = mpsc::sync_channel(1);
            let (steer, result) = SteerRequest::new("fixture-turn".into(), "follow up".into());
            sender.send(steer).unwrap();
            let mut input = Vec::new();
            let mut events = vec![turn_reply("inProgress")];
            events.extend(reply);
            events.push(completed("completed", Value::Null));
            let mut connection = frames(&mut input, &events);
            assert_eq!(
                run_turn(
                    &mut connection,
                    "fixture-thread",
                    Path::new("."),
                    json!([]),
                    TurnControl::from(&AtomicBool::new(false)).with_steering(&receiver),
                    UsageTracker::new(false, None, None),
                    &mut |_| Ok(()),
                )
                .unwrap(),
                TextTurnOutcome::Completed
            );
            assert_eq!(result.try_recv().unwrap(), expected);
            drop(connection);
            assert_eq!(String::from_utf8(input).unwrap().lines().count(), 2);
        }
    }

    #[test]
    fn terminal_notification_before_steering_ack_preserves_both_outcomes() {
        use crate::SteerResult;
        for (reply, expected) in [
            (
                json!({"id":2,"result":{"turnId":"fixture-turn"}}),
                SteerResult::Accepted,
            ),
            (
                json!({"id":2,"error":{"code":-32602}}),
                SteerResult::Rejected,
            ),
        ] {
            let (sender, receiver) = mpsc::sync_channel(1);
            let (steer, result) = SteerRequest::new("fixture-turn".into(), "follow up".into());
            sender.send(steer).unwrap();
            let mut input = Vec::new();
            let mut connection = frames(
                &mut input,
                &[
                    turn_reply("inProgress"),
                    completed("completed", Value::Null),
                    reply,
                ],
            );
            assert_eq!(
                run_turn(
                    &mut connection,
                    "fixture-thread",
                    Path::new("."),
                    json!([]),
                    TurnControl::from(&AtomicBool::new(false)).with_steering(&receiver),
                    UsageTracker::new(false, None, None),
                    &mut |_| Ok(()),
                )
                .unwrap(),
                TextTurnOutcome::Completed
            );
            assert_eq!(result.try_recv().unwrap(), expected);
            drop(connection);
            let sent: Vec<Value> = String::from_utf8(input)
                .unwrap()
                .lines()
                .map(|line| serde_json::from_str(line).unwrap())
                .collect();
            assert_eq!(sent.len(), 2);
            assert_eq!(sent[1]["method"], "turn/steer");
        }
    }

    #[test]
    fn terminal_notification_does_not_authorize_foreign_steering_ack() {
        use crate::SteerResult;
        let (sender, receiver) = mpsc::sync_channel(1);
        let (steer, result) = SteerRequest::new("fixture-turn".into(), "follow up".into());
        sender.send(steer).unwrap();
        let mut input = Vec::new();
        let mut connection = frames(
            &mut input,
            &[
                turn_reply("inProgress"),
                completed("completed", Value::Null),
                json!({"id":2,"result":{"turnId":"foreign"}}),
            ],
        );
        assert_eq!(
            run_turn(
                &mut connection,
                "fixture-thread",
                Path::new("."),
                json!([]),
                TurnControl::from(&AtomicBool::new(false)).with_steering(&receiver),
                UsageTracker::new(false, None, None),
                &mut |_| Ok(()),
            ),
            Err(ProbeError::Protocol)
        );
        assert_eq!(result.try_recv().unwrap(), SteerResult::Unknown);
    }

    #[test]
    fn steering_never_accepts_a_reply_for_another_turn() {
        use crate::SteerResult;
        let (sender, receiver) = mpsc::sync_channel(1);
        let (steer, result) = SteerRequest::new("fixture-turn".into(), "follow up".into());
        sender.send(steer).unwrap();
        let mut input = Vec::new();
        let mut connection = frames(
            &mut input,
            &[
                turn_reply("inProgress"),
                json!({"id":2,"result":{"turnId":"foreign"}}),
            ],
        );
        assert_eq!(
            run_turn(
                &mut connection,
                "fixture-thread",
                Path::new("."),
                json!([]),
                TurnControl::from(&AtomicBool::new(false)).with_steering(&receiver),
                UsageTracker::new(false, None, None),
                &mut |_| Ok(()),
            ),
            Err(ProbeError::Protocol)
        );
        assert_eq!(result.try_recv().unwrap(), SteerResult::Unknown);
    }

    #[test]
    fn text_notifications_survive_out_of_order_start_and_replace_stream_with_final_item() {
        let mut input = Vec::new();
        let mut events = Vec::new();
        let mut connection = frames(
            &mut input,
            &[
                json!({"method":"item/agentMessage/delta","params":{"threadId":"fixture-thread",
                "turnId":"fixture-turn", "itemId":"answer","delta":"سلام"}}),
                json!({"method":"item/completed","params":{"threadId":"fixture-thread",
                "turnId":"fixture-turn","item":{"type":"agentMessage","id":"answer","text":"سلام دنیا"}}}),
                completed("completed", Value::Null),
                turn_reply("inProgress"),
            ],
        );
        assert_eq!(
            run_turn(
                &mut connection,
                "fixture-thread",
                Path::new("."),
                json!([text_item("سلام")]),
                (&AtomicBool::new(false)).into(),
                UsageTracker::new(false, None, None),
                &mut |event| {
                    events.push(event);
                    Ok(())
                }
            )
            .unwrap(),
            TextTurnOutcome::Completed
        );
        assert_eq!(
            events,
            vec![
                TextEvent::Delta {
                    item: "answer".into(),
                    text: "سلام".into()
                },
                TextEvent::Message {
                    item: "answer".into(),
                    text: "سلام دنیا".into()
                },
                TextEvent::Turn {
                    id: "fixture-turn".into()
                },
            ]
        );
        assert_eq!(
            serde_json::from_slice::<Value>(&input).unwrap(),
            json!({
                "id":1,"method":"turn/start","params":{
                    "threadId":"fixture-thread","input":[{"type":"text","text":"سلام","text_elements":[]}],
                    "approvalPolicy":"never","sandboxPolicy":{"type":"readOnly","networkAccess":false}
                }
            })
        );
    }

    #[test]
    fn stop_interrupts_only_acknowledged_turn_and_waits_for_terminal_status() {
        let mut input = Vec::new();
        let mut connection = frames(
            &mut input,
            &[
                turn_reply("inProgress"),
                json!({"id":2,"result":{}}),
                completed("interrupted", Value::Null),
            ],
        );
        assert_eq!(
            run_turn(
                &mut connection,
                "fixture-thread",
                Path::new("."),
                json!([text_item("Stop test")]),
                (&AtomicBool::new(true)).into(),
                UsageTracker::new(false, None, None),
                &mut |_| Ok(())
            )
            .unwrap(),
            TextTurnOutcome::Interrupted
        );
        let packet: Value =
            serde_json::from_slice(input.split(|byte| *byte == b'\n').nth(1).unwrap()).unwrap();
        assert_eq!(
            packet,
            json!({"id":2,"method":"turn/interrupt","params":{"threadId":"fixture-thread","turnId":"fixture-turn"}})
        );
    }

    #[test]
    fn explicit_quota_and_auth_errors_are_typed_and_scope_mismatches_fail_closed() {
        for (code, outcome) in [
            ("usageLimitExceeded", TextTurnOutcome::Quota),
            ("unauthorized", TextTurnOutcome::SignInRequired),
            ("unknown", TextTurnOutcome::Failed),
        ] {
            let mut input = Vec::new();
            let mut connection = frames(
                &mut input,
                &[
                    turn_reply("inProgress"),
                    completed(
                        "failed",
                        json!({"codexErrorInfo":code,"message":"DO_NOT_SHOW"}),
                    ),
                ],
            );
            assert_eq!(
                run_turn(
                    &mut connection,
                    "fixture-thread",
                    Path::new("."),
                    json!([text_item("Test")]),
                    (&AtomicBool::new(false)).into(),
                    UsageTracker::new(false, None, None),
                    &mut |_| Ok(())
                )
                .unwrap(),
                outcome
            );
        }
        let mut input = Vec::new();
        let mut connection = frames(
            &mut input,
            &[
                turn_reply("inProgress"),
                json!({"method":"item/agentMessage/delta","params":{"threadId":"different","turnId":"fixture-turn","itemId":"answer","delta":"private"}}),
            ],
        );
        assert_eq!(
            run_turn(
                &mut connection,
                "fixture-thread",
                Path::new("."),
                json!([text_item("Test")]),
                (&AtomicBool::new(false)).into(),
                UsageTracker::new(false, None, None),
                &mut |event| {
                    assert!(
                        matches!(event, TextEvent::Turn { .. }),
                        "cross-thread text exposed"
                    );
                    Ok(())
                }
            )
            .unwrap_err(),
            ProbeError::Scope
        );
    }

    #[test]
    #[ignore = "requires a native executable via CODEX_STUDIO_TEST_EXE"]
    fn official_read_only_thread_without_inference() {
        let exe = PathBuf::from(std::env::var_os("CODEX_STUDIO_TEST_EXE").unwrap());
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("studio-home");
        let project = temp.path().join("پروژهٔ گفت‌وگو");
        profile_vault::private_dir(&home).unwrap();
        std::fs::create_dir(&project).unwrap();
        let home = scoped_home(&home, &project).unwrap();
        let mut command =
            app_server_command(&exe, &home, "cli_auth_credentials_store=\"file\"").unwrap();
        command.args(["-c", "features.hooks=false"]);
        run_server(command, |transport| {
            initialize(transport, &home)?;
            let started = open_thread(transport, &project, None, "never", false, false, None)?;
            assert!(!started.model.is_empty());
            Ok(())
        })
        .unwrap();
        assert!(!home.join("auth.json").exists());
    }
}
