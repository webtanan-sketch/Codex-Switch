use crate::{
    studio::project_error,
    studio_scope::{
        catalog, enabled_profile, ensure_unchanged, executable, ready_scope, require_owned_thread,
        runtime_error,
    },
    App,
};
use codex_runtime::{
    ApprovalPrompt, CommandActivity, McpStartup, ProbeError, ReviewDecision, SkillOptions,
    SteerRequest, SteerResult, TextEvent, TextSession, TextTurnOutcome, ThreadHistory,
    TurnAttachment, TurnControl, TurnInput, TurnUsage, CURRENT_DISPATCH_LIMIT, MAX_PROMPT_BYTES,
    MAX_STUDIO_TOKENS,
};
use serde::{Deserialize, Serialize};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc, Mutex, MutexGuard,
};
use std::time::Duration;
use tauri::Manager as _;
use workspace_core::{
    AttachmentKind, Catalog, CommandLogPage, DraftSubmission, RecoveryIntent, RetainedCommandLog,
    RuntimeScope, SteeringIntent, SteeringOutcome, StoredCommandLog, TokenTally, TurnTokenRecord,
};

#[path = "studio_run_registry.rs"]
mod registry;
use registry::ScopedRuns;
#[path = "studio_admission.rs"]
mod admission;
use admission::{Access, Claim};

const MAX_MESSAGES: usize = 16;
const MAX_MESSAGE_BYTES: usize = 24 * 1024;
const MAX_STEER_MESSAGES: usize = 16;
const STEER_WAIT: Duration = Duration::from_secs(20);

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Message {
    id: String,
    text: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ChatSnapshot {
    id: String,
    thread_id: Option<String>,
    turn_id: Option<String>,
    revision: u32,
    prompt: String,
    steered_messages: Vec<Message>,
    attachment_names: Vec<String>,
    skill_names: Vec<String>,
    mcp_startup: Vec<McpStartup>,
    model: Option<String>,
    requested_reasoning_effort: Option<String>,
    usage: Option<TurnUsage>,
    usage_storage_problem: bool,
    token_budget: Option<u64>,
    messages: Vec<Message>,
    commands: Vec<CommandActivity>,
    commands_limited: bool,
    command_log_problem: bool,
    review_changes: bool,
    workspace_write: bool,
    full_access: bool,
    approval: Option<ApprovalPrompt>,
    truncated: bool,
    state: &'static str,
    problem: Option<&'static str>,
}

struct ChatJob {
    project: String,
    profile: String,
    stop: AtomicBool,
    review: Option<mpsc::SyncSender<ReviewDecision>>,
    steering: mpsc::SyncSender<SteerRequest>,
    steering_in_flight: Mutex<()>,
    identity: account_core::Profile,
    scope: RuntimeScope,
    runtime: Mutex<Option<TextSession>>,
    snapshot: Mutex<ChatSnapshot>,
}

impl ChatJob {
    fn snapshot(&self) -> Result<MutexGuard<'_, ChatSnapshot>, &'static str> {
        self.snapshot.lock().map_err(|_| "storage")
    }

    fn is_running(&self) -> Result<bool, &'static str> {
        Ok(matches!(
            self.snapshot()?.state,
            "starting" | "running" | "stopping"
        ))
    }

    /// A native terminal snapshot does not necessarily mean its steering
    /// caller finished the durable acknowledgement. Keep that run protected
    /// until the caller releases its in-flight guard. Never wait on it while
    /// the registry is locked.
    fn blocks_replacement(&self) -> Result<bool, &'static str> {
        if self.is_running()? {
            return Ok(true);
        }
        match self.steering_in_flight.try_lock() {
            Ok(_guard) => Ok(false),
            Err(std::sync::TryLockError::WouldBlock) => Ok(true),
            Err(std::sync::TryLockError::Poisoned(_)) => Err("storage"),
        }
    }

    fn request_stop(&self, snapshot: &mut ChatSnapshot) {
        if matches!(snapshot.state, "starting" | "running") {
            self.stop.store(true, Ordering::Relaxed);
            snapshot.state = "stopping";
            snapshot.approval = None;
            snapshot.revision = snapshot.revision.saturating_add(1);
        }
    }
}

#[derive(Default)]
pub(super) struct ChatJobs(ScopedRuns<Arc<ChatJob>>);

impl ChatJobs {
    fn admit(
        &self,
        project: &str,
        scope: &RuntimeScope,
        access: Access,
    ) -> Result<(), &'static str> {
        let mut active = Vec::new();
        for job in self.0.values() {
            if !job.blocks_replacement()? {
                continue;
            }
            let snapshot = job.snapshot()?;
            active.push(Claim {
                project: &job.project,
                scope: &job.scope.id,
                folder: &job.scope.project_folder,
                home: &job.scope.home,
                access: Access::from_flags(
                    snapshot.review_changes,
                    snapshot.workspace_write,
                    snapshot.full_access,
                ),
            });
        }
        let requested = Claim {
            project,
            scope: &scope.id,
            folder: &scope.project_folder,
            home: &scope.home,
            access,
        };
        admission::check(&requested, &active, CURRENT_DISPATCH_LIMIT).map_err(|block| block.code())
    }

    pub(super) fn running_for(&self, profile: &str) -> Result<bool, &'static str> {
        for job in self.0.values().filter(|job| job.profile == profile) {
            if job.blocks_replacement()? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub(super) fn stop_for(&self, profile: &str) {
        for job in self.0.values().filter(|job| job.profile == profile) {
            if let Ok(mut snapshot) = job.snapshot() {
                job.request_stop(&mut snapshot);
                let terminal = !matches!(snapshot.state, "starting" | "running" | "stopping");
                drop(snapshot);
                if terminal {
                    if let Ok(mut runtime) = job.runtime.lock() {
                        runtime.take();
                    }
                }
            }
        }
    }

    fn retire_idle_sessions_except(&self, scope_id: &str) -> Result<(), &'static str> {
        for job in self.0.values() {
            if job.scope.id != scope_id && !job.blocks_replacement()? {
                job.runtime.lock().map_err(|_| "storage")?.take();
            }
        }
        Ok(())
    }

    fn retire_profile_sessions(&self, profile: &str) -> Result<(), &'static str> {
        for job in self.0.values().filter(|job| job.profile == profile) {
            if job.blocks_replacement()? {
                return Err("turn-busy");
            }
            job.runtime.lock().map_err(|_| "storage")?.take();
        }
        Ok(())
    }

    fn read_history_on_session(
        &self,
        project: &str,
        profile: &str,
        identity_fingerprint: &str,
        scope: &RuntimeScope,
        thread: &str,
        cursor: Option<&str>,
    ) -> Result<Option<ThreadHistory>, &'static str> {
        self.with_idle_runtime(project, profile, identity_fingerprint, scope, |session| {
            session.read_thread_history(thread, cursor)
        })
    }

    fn with_idle_runtime<T>(
        &self,
        project: &str,
        profile: &str,
        identity_fingerprint: &str,
        scope: &RuntimeScope,
        operation: impl FnOnce(&mut TextSession) -> Result<T, ProbeError>,
    ) -> Result<Option<T>, &'static str> {
        let Some(job) = self.0.get(project, profile) else {
            return Ok(None);
        };
        if job.scope.id != scope.id
            || job.scope.home != scope.home
            || job.scope.project_folder != scope.project_folder
            || job.identity.identity.fingerprint != identity_fingerprint
        {
            if !job.blocks_replacement()? {
                job.runtime.lock().map_err(|_| "storage")?.take();
            }
            return Ok(None);
        }
        if job.blocks_replacement()? {
            return Err("turn-busy");
        }
        let mut runtime = job.runtime.lock().map_err(|_| "storage")?;
        let Some(session) = runtime.as_mut() else {
            return Ok(None);
        };
        match operation(session) {
            Ok(value) => Ok(Some(value)),
            Err(error) => {
                runtime.take();
                Err(runtime_error(error))
            }
        }
    }
}

pub(super) fn with_idle_runtime<T>(
    app: &App,
    project: &str,
    profile: &str,
    identity_fingerprint: &str,
    scope: &RuntimeScope,
    operation: impl FnOnce(&mut TextSession) -> Result<T, ProbeError>,
) -> Result<Option<T>, &'static str> {
    app.studio_chat
        .lock()
        .map_err(|_| "storage")?
        .with_idle_runtime(project, profile, identity_fingerprint, scope, operation)
}

pub(super) fn retire_profile_runtime(app: &App, profile: &str) -> Result<(), &'static str> {
    app.studio_chat
        .lock()
        .map_err(|_| "storage")?
        .retire_profile_sessions(profile)
}

pub(super) fn read_history_on_runtime(
    app: &App,
    project: &str,
    profile: &str,
    identity_fingerprint: &str,
    scope: &RuntimeScope,
    thread: &str,
    cursor: Option<&str>,
) -> Result<Option<ThreadHistory>, &'static str> {
    app.studio_chat
        .lock()
        .map_err(|_| "storage")?
        .read_history_on_session(
            project,
            profile,
            identity_fingerprint,
            scope,
            thread,
            cursor,
        )
}

fn active_turn_intent(
    jobs: &ChatJobs,
    project: &str,
    profile: &str,
) -> Result<Option<i64>, &'static str> {
    let Some(job) = jobs.0.get(project, profile) else {
        return Ok(None);
    };
    if !job.is_running()? {
        return Ok(None);
    }
    job.snapshot()?
        .id
        .parse::<i64>()
        .map(Some)
        .map_err(|_| "storage")
}

fn display_text(target: &mut String, text: &str, replace: bool) -> bool {
    if replace {
        target.clear();
    }
    let max = MAX_MESSAGE_BYTES.saturating_sub(target.len());
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    target.push_str(&text[..end]);
    end < text.len()
}

fn add_text(snapshot: &mut ChatSnapshot, id: String, text: &str, replace: bool) {
    let position = snapshot
        .messages
        .iter()
        .position(|message| message.id == id);
    let position = match position {
        Some(index) => index,
        None if snapshot.messages.len() < MAX_MESSAGES => {
            snapshot.messages.push(Message {
                id,
                text: String::new(),
            });
            snapshot.messages.len() - 1
        }
        None => {
            snapshot.truncated = true;
            return;
        }
    };
    snapshot.truncated |= display_text(&mut snapshot.messages[position].text, text, replace);
}

#[tauri::command]
pub(super) async fn start_studio_chat(
    handle: tauri::AppHandle,
    project_id: String,
    profile_id: String,
    thread_id: Option<String>,
    prompt: String,
    options: StudioSubmissionOptions,
) -> Result<ChatSnapshot, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let StudioSubmissionOptions {
            attachment_ids,
            share_external,
            review_changes,
            workspace_write,
            full_access,
            skill_ids,
            share_external_skills,
            token_budget,
            retain_command_logs,
            deferred_id,
            model_choice,
        } = options;
        // Queued execution is explicit and text-only in this increment.
        // Never inherit a queued access or skill grant.
        if deferred_id.is_some()
            && (full_access
                || workspace_write
                || review_changes
                || share_external
                || share_external_skills
                || !attachment_ids.is_empty()
                || !skill_ids.is_empty())
        {
            return Err("queue-invalid");
        }
        if (full_access as u8 + workspace_write as u8 + review_changes as u8) > 1 {
            return Err("policy");
        }
        if (prompt.trim().is_empty() && attachment_ids.is_empty())
            || prompt.len() > MAX_PROMPT_BYTES
            || token_budget.is_some_and(|budget| !(1..=MAX_STUDIO_TOKENS).contains(&budget))
        {
            return Err("input");
        }
        let app = handle.state::<App>();
        let mut login = app.studio_login.try_lock().map_err(|_| "busy")?;
        if login.pending()? == Some(profile_id.as_str()) {
            return Err("login-busy");
        }
        let mut jobs = app.studio_chat.lock().map_err(|_| "storage")?;
        let profile = enabled_profile(&app, &profile_id)?;
        let scope = ready_scope(&app, &project_id, &profile)?;
        // Admission and publication share the registry lock. The current
        // limit stays one; disjoint-root policy alone cannot enable concurrency.
        jobs.admit(
            &project_id,
            &scope,
            Access::from_flags(review_changes, workspace_write, full_access),
        )?;
        let executable = executable(&app)?;
        let catalog = catalog(&app);
        if let Some(thread) = &thread_id {
            require_owned_thread(&catalog, &scope, thread)?;
            if catalog
                .has_unresolved_steering(&scope, thread)
                .map_err(project_error)?
            {
                return Err("steering-blocked");
            }
        }
        let submission = catalog
            .draft_submission(
                &scope,
                thread_id.as_deref().unwrap_or(""),
                &attachment_ids,
                share_external,
            )
            .map_err(project_error)?;
        let files = TurnFiles::new(&catalog, &submission)?;
        let intent = if let Some(id) = deferred_id {
            let id = id.parse::<i64>().map_err(|_| "queue-invalid")?;
            let slot = thread_id.as_deref().unwrap_or("");
            let draft = catalog.read_draft(&scope, slot).map_err(project_error)?;
            if draft.prompt != prompt
                || draft.revision != submission.revision()
                || !draft.attachments.is_empty()
            {
                return Err("queue-invalid");
            }
            ensure_unchanged(&app, &project_id, &profile, &scope)?;
            catalog
                .claim_deferred_draft(&scope, id, slot, submission.revision())
                .map_err(project_error)?
                .ok_or("queue-invalid")?
        } else if thread_id.is_none() {
            ensure_unchanged(&app, &project_id, &profile, &scope)?;
            catalog
                .record_new_chat_intent(
                    &scope,
                    submission.revision(),
                    &prompt,
                    !full_access
                        && !workspace_write
                        && !review_changes
                        && !share_external
                        && !share_external_skills
                        && attachment_ids.is_empty()
                        && skill_ids.is_empty(),
                )
                .map_err(|error| {
                    if error == workspace_core::WorkspaceError::DraftConflict {
                        "workflow-run-conflict"
                    } else {
                        project_error(error)
                    }
                })?
        } else {
            catalog.record_turn_intent(&scope).map_err(project_error)?
        };
        let snapshot = ChatSnapshot {
            id: intent.to_string(),
            thread_id: thread_id.clone(),
            turn_id: None,
            revision: 1,
            prompt: prompt.clone(),
            steered_messages: Vec::new(),
            attachment_names: submission
                .attachments
                .iter()
                .map(|file| file.info.name.clone())
                .collect(),
            model: None,
            requested_reasoning_effort: model_choice.as_ref().map(|choice| choice.effort.clone()),
            usage: None,
            usage_storage_problem: false,
            token_budget,
            skill_names: Vec::new(),
            mcp_startup: Vec::new(),
            messages: Vec::new(),
            commands: Vec::new(),
            commands_limited: false,
            command_log_problem: false,
            review_changes,
            workspace_write,
            full_access,
            approval: None,
            truncated: false,
            state: "starting",
            problem: None,
        };
        let (review, decisions) = if review_changes || workspace_write {
            let (sender, receiver) = mpsc::sync_channel(1);
            (Some(sender), Some(receiver))
        } else {
            (None, None)
        };
        let (steering, steering_requests) = mpsc::sync_channel(1);
        jobs.retire_idle_sessions_except(&scope.id)?;
        let mut runtime = None;
        if let Some(previous) = jobs.0.get(&project_id, &profile_id) {
            let same_binding = previous.scope.id == scope.id
                && previous.scope.home == scope.home
                && previous.scope.project_folder == scope.project_folder
                && previous.identity.identity.fingerprint == profile.identity.fingerprint;
            if same_binding && !previous.blocks_replacement()? {
                runtime = previous.runtime.lock().map_err(|_| "storage")?.take();
            }
        }
        let job = Arc::new(ChatJob {
            project: project_id,
            profile: profile_id,
            stop: AtomicBool::new(false),
            review,
            steering,
            steering_in_flight: Mutex::new(()),
            identity: profile,
            scope,
            runtime: Mutex::new(runtime),
            snapshot: Mutex::new(snapshot.clone()),
        });
        // No worker is launched until admission succeeds. Close a recorded
        // but undispatched intent if the cache cannot admit this run.
        if let Err(error) = jobs.0.try_insert(
            job.project.clone(),
            job.profile.clone(),
            job.clone(),
            |cached| Ok(!cached.blocks_replacement()?),
        ) {
            catalog
                .finish_turn_intent(intent, "failed")
                .map_err(project_error)?;
            return Err(error);
        }
        drop(jobs);
        drop(login);
        let worker_handle = handle.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let mut draft_problem = None;
            let mut active_model = String::new();
            let mut captured_logs = Vec::new();
            let scope = &job.scope;
            let result = files.inputs(&submission).and_then(|attachments| {
                // A disabled/replaced account or moved project between admission
                // and worker startup must not launch a native operation.
                let app = worker_handle.state::<App>();
                ensure_unchanged(&app, &job.project, &job.identity, scope)
                    .map_err(|_| ProbeError::Scope)?;
                let mut control = match decisions.as_ref() {
                    Some(receiver) if workspace_write => {
                        TurnControl::workspace_write(&job.stop, receiver)
                    }
                    Some(receiver) => TurnControl::reviewed(&job.stop, receiver),
                    None if full_access => TurnControl::full_access(&job.stop),
                    None => TurnControl::from(&job.stop),
                }
                .with_token_budget(token_budget)
                .with_model_choice(model_choice.as_ref())
                .with_steering(&steering_requests);
                if retain_command_logs {
                    control = control.with_command_logs(&mut captured_logs);
                }
                let mut runtime = job.runtime.lock().map_err(|_| ProbeError::Checkpoint)?;
                if runtime.is_none() {
                    *runtime = Some(TextSession::open(
                        &executable,
                        &scope.home,
                        &scope.project_folder,
                    )?);
                }
                runtime
                    .as_mut()
                    .ok_or(ProbeError::Disconnected)?
                    .run_text_turn(
                        thread_id.as_deref(),
                        TurnInput {
                            prompt: &prompt,
                            attachments: &attachments,
                            skills: SkillOptions {
                                ids: &skill_ids,
                                share_external: share_external_skills,
                            },
                        },
                        control,
                        |event| {
                            if let TextEvent::Thread { id, model } = &event {
                                let app = worker_handle.state::<App>();
                                ensure_unchanged(&app, &job.project, &job.identity, scope)
                                    .map_err(|_| ProbeError::Scope)?;
                                catalog
                                    .bind_turn_thread(intent, id)
                                    .map_err(|_| ProbeError::Checkpoint)?;
                                active_model.clone_from(model);
                            }
                            if let TextEvent::Turn { id } = &event {
                                catalog
                                    .bind_native_turn(intent, id)
                                    .map_err(|_| ProbeError::Checkpoint)?;
                                if catalog
                                    .acknowledge_submission(
                                        scope,
                                        thread_id.as_deref().unwrap_or(""),
                                        &submission,
                                    )
                                    .is_err()
                                {
                                    draft_problem = Some("draft-storage");
                                }
                            }
                            let usage_failed = if let TextEvent::Usage(usage) = &event {
                                catalog
                                    .record_codex_usage(
                                        scope,
                                        intent,
                                        usage_record(&active_model, usage),
                                    )
                                    .is_err()
                            } else {
                                false
                            };
                            let mut snapshot =
                                job.snapshot().map_err(|_| ProbeError::Checkpoint)?;
                            match event {
                                TextEvent::Thread { id, model } => {
                                    snapshot.thread_id = Some(id);
                                    snapshot.model = Some(model);
                                    if snapshot.state != "stopping" {
                                        snapshot.state = "running";
                                    }
                                }
                                TextEvent::Turn { id } => snapshot.turn_id = Some(id),
                                TextEvent::Delta { item, text } => {
                                    add_text(&mut snapshot, item, &text, false)
                                }
                                TextEvent::Message { item, text } => {
                                    add_text(&mut snapshot, item, &text, true)
                                }
                                TextEvent::Approval(prompt) => {
                                    if snapshot.state == "running" {
                                        snapshot.approval = prompt;
                                    }
                                }
                                TextEvent::Command(command) => {
                                    if let Some(previous) = snapshot
                                        .commands
                                        .iter_mut()
                                        .find(|item| item.id == command.id)
                                    {
                                        *previous = command;
                                    } else {
                                        snapshot.commands.push(command);
                                    }
                                }
                                TextEvent::CommandLimit => snapshot.commands_limited = true,
                                TextEvent::Skills(names) => snapshot.skill_names = names,
                                TextEvent::McpStartup(update) => {
                                    update.record(&mut snapshot.mcp_startup)
                                }
                                TextEvent::Usage(usage) => {
                                    snapshot.usage = Some(usage);
                                    snapshot.usage_storage_problem = usage_failed;
                                }
                            }
                            snapshot.revision = snapshot.revision.saturating_add(1);
                            Ok(())
                        },
                    )
            });
            if result.is_err() || job.stop.load(Ordering::Relaxed) {
                if let Ok(mut runtime) = job.runtime.lock() {
                    runtime.take();
                }
            }
            // Drop queued unsent requests before any potentially slow log work.
            drop(steering_requests);
            let command_log_problem = if captured_logs.is_empty() {
                false
            } else {
                let app = worker_handle.state::<App>();
                let logs: Vec<_> = captured_logs
                    .into_iter()
                    .map(|log| RetainedCommandLog {
                        id: log.id,
                        name: log.command,
                        text: log.text,
                        exit_code: log.exit_code,
                        partial: log.partial,
                        redacted: log.redacted,
                    })
                    .collect();
                ensure_unchanged(&app, &job.project, &job.identity, scope)
                    .and_then(|_| {
                        catalog
                            .save_command_logs(scope, intent, &logs)
                            .map_err(project_error)
                    })
                    .is_err()
            };
            let started = job
                .snapshot()
                .is_ok_and(|snapshot| snapshot.model.is_some());
            let (state, mut problem) = match result {
                Ok(TextTurnOutcome::Completed) => ("completed", None),
                Ok(TextTurnOutcome::Interrupted) => ("interrupted", None),
                Ok(TextTurnOutcome::Quota) => ("quota", None),
                Ok(TextTurnOutcome::SignInRequired) => ("sign-in-required", None),
                Ok(TextTurnOutcome::Failed) => ("failed", None),
                Err(error) if started => ("review-required", Some(runtime_error(error))),
                Err(error) => ("failed", Some(runtime_error(error))),
            };
            if catalog.finish_turn_intent(intent, state).is_err() {
                problem = Some("checkpoint");
            }
            if let Ok(mut snapshot) = job.snapshot() {
                snapshot.state = state;
                snapshot.command_log_problem = command_log_problem;
                for command in &mut snapshot.commands {
                    command.finish_turn(state == "interrupted");
                }
                snapshot.approval = None;
                snapshot.problem = problem.or(draft_problem);
                snapshot.revision = snapshot.revision.saturating_add(1);
            }
        });
        Ok(snapshot)
    })
    .await
    .map_err(|_| "connection")?
}

#[tauri::command]
pub(super) async fn list_studio_recoveries(
    handle: tauri::AppHandle,
    project_id: String,
    profile_id: String,
) -> Result<Vec<RecoveryIntent>, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let app = handle.state::<App>();
        let profile = enabled_profile(&app, &profile_id)?;
        let scope = ready_scope(&app, &project_id, &profile)?;
        let jobs = app.studio_chat.lock().map_err(|_| "storage")?;
        let active = active_turn_intent(&jobs, &project_id, &profile_id)?;
        let pending = catalog(&app)
            .pending_turn_recoveries(&scope, active)
            .map_err(project_error);
        drop(jobs);
        pending
    })
    .await
    .map_err(|_| "storage")?
}

#[tauri::command]
pub(super) async fn mark_studio_recovery_reviewed(
    handle: tauri::AppHandle,
    project_id: String,
    profile_id: String,
    intent_id: String,
) -> Result<(), &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let intent = intent_id.parse::<i64>().map_err(|_| "turn-intent")?;
        let app = handle.state::<App>();
        let profile = enabled_profile(&app, &profile_id)?;
        let scope = ready_scope(&app, &project_id, &profile)?;
        let jobs = app.studio_chat.lock().map_err(|_| "storage")?;
        if active_turn_intent(&jobs, &project_id, &profile_id)? == Some(intent) {
            return Err("turn-busy");
        }
        let result = catalog(&app)
            .mark_turn_recovery_reviewed(&scope, intent)
            .map_err(project_error);
        drop(jobs);
        result
    })
    .await
    .map_err(|_| "storage")?
}

fn usage_record<'a>(model: &'a str, usage: &TurnUsage) -> TurnTokenRecord<'a> {
    // Runtime measurements and submitted limits are bounded to MAX_STUDIO_TOKENS.
    TurnTokenRecord {
        model,
        thread_tokens: usage.thread.total_tokens as i64,
        budget_tokens: usage.budget.map(|budget| budget as i64),
        turn: usage.turn.map(|counts| TokenTally {
            input_tokens: counts.input_tokens as i64,
            cached_input_tokens: counts.cached_input_tokens as i64,
            cache_write_input_tokens: counts.cache_write_input_tokens.map(|count| count as i64),
            output_tokens: counts.output_tokens as i64,
            reasoning_output_tokens: counts.reasoning_output_tokens as i64,
            total_tokens: counts.total_tokens as i64,
        }),
    }
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct StudioSubmissionOptions {
    attachment_ids: Vec<String>,
    share_external: bool,
    review_changes: bool,
    workspace_write: bool,
    full_access: bool,
    skill_ids: Vec<String>,
    share_external_skills: bool,
    token_budget: Option<u64>,
    #[serde(default)]
    retain_command_logs: bool,
    deferred_id: Option<String>,
    model_choice: Option<codex_runtime::ModelChoice>,
}

#[tauri::command]
pub(super) async fn list_studio_command_logs(
    handle: tauri::AppHandle,
    project_id: String,
    profile_id: String,
    thread_id: String,
) -> Result<Vec<StoredCommandLog>, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let app = handle.state::<App>();
        let profile = enabled_profile(&app, &profile_id)?;
        let scope = ready_scope(&app, &project_id, &profile)?;
        catalog(&app)
            .list_command_logs(&scope, &thread_id)
            .map_err(project_error)
    })
    .await
    .map_err(|_| "storage")?
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CommandLogRequest {
    thread_id: String,
    intent: String,
    command_id: String,
    offset: usize,
}

#[tauri::command]
pub(super) async fn read_studio_command_log(
    handle: tauri::AppHandle,
    project_id: String,
    profile_id: String,
    request: CommandLogRequest,
) -> Result<CommandLogPage, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let app = handle.state::<App>();
        let profile = enabled_profile(&app, &profile_id)?;
        let scope = ready_scope(&app, &project_id, &profile)?;
        catalog(&app)
            .read_command_log(
                &scope,
                &request.thread_id,
                &request.intent,
                &request.command_id,
                request.offset,
            )
            .map_err(project_error)
    })
    .await
    .map_err(|_| "storage")?
}

/// Read-only local telemetry. No native model calls or account selection.
#[tauri::command]
pub(super) async fn read_studio_resources(
    handle: tauri::AppHandle,
) -> Result<codex_runtime::HostResources, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let app = handle.state::<App>();
        let occupied = {
            let jobs = app.studio_chat.lock().map_err(|_| "storage")?;
            let mut count = 0;
            for job in jobs.0.values() {
                if job.blocks_replacement()? {
                    count += 1;
                }
            }
            count
        };
        Ok(codex_runtime::sample_host_resources(occupied))
    })
    .await
    .map_err(|_| "storage")?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ActiveStudioRun {
    project_id: String,
    profile_id: String,
    id: String,
    state: &'static str,
    awaiting_approval: bool,
}

/// Metadata only; no prompt, output, credential or provider request. Copy
/// handles under the registry lock and perform local scope checks outside it.
#[tauri::command]
pub(super) async fn list_studio_active_runs(
    handle: tauri::AppHandle,
) -> Result<Vec<ActiveStudioRun>, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let app = handle.state::<App>();
        let candidates: Vec<_> = app
            .studio_chat
            .lock()
            .map_err(|_| "storage")?
            .0
            .values()
            .cloned()
            .collect();
        let mut protected = Vec::new();
        for job in candidates {
            if job.blocks_replacement()? {
                protected.push(job);
            }
        }
        // Avoid vault/catalog reads while the workspace is idle.
        if protected.is_empty() {
            return Ok(Vec::new());
        }
        let profiles = app.manager.state().map_err(|_| "storage")?.profiles;
        let catalog = catalog(&app);
        let mut active = Vec::new();
        for job in protected {
            if !profiles.iter().any(|profile| {
                profile.id == job.profile
                    && !profile.disabled
                    && profile.identity.fingerprint == job.identity.identity.fingerprint
            }) {
                continue;
            }
            let Some(scope) = catalog
                .authorized_scope(&job.project, &job.profile)
                .map_err(project_error)?
            else {
                continue;
            };
            if scope.id != job.scope.id
                || scope.home != job.scope.home
                || scope.project_folder != job.scope.project_folder
            {
                continue;
            }
            let snapshot = job.snapshot()?;
            let state = match snapshot.state {
                "starting" | "running" | "stopping" => snapshot.state,
                _ => match job.steering_in_flight.try_lock() {
                    Ok(_) => continue,
                    Err(std::sync::TryLockError::WouldBlock) => "settling",
                    Err(std::sync::TryLockError::Poisoned(_)) => return Err("storage"),
                },
            };
            active.push(ActiveStudioRun {
                project_id: job.project.clone(),
                profile_id: job.profile.clone(),
                id: snapshot.id.clone(),
                state,
                awaiting_approval: snapshot.approval.is_some(),
            });
        }
        Ok(active)
    })
    .await
    .map_err(|_| "storage")?
}

#[tauri::command]
pub(super) fn read_studio_chat(
    app: tauri::State<App>,
    project_id: String,
    profile_id: String,
    thread_id: Option<String>,
    known_id: Option<String>,
    known_revision: Option<u32>,
) -> Result<Option<ChatSnapshot>, &'static str> {
    let jobs = app.studio_chat.lock().map_err(|_| "storage")?;
    let Some(job) = jobs.0.get(&project_id, &profile_id) else {
        return Ok(None);
    };
    // A cached snapshot remains readable after an auth/quota interruption, but
    // must not be exposed if the local profile was removed, disabled or replaced.
    let profile = enabled_profile(&app, &profile_id)?;
    if profile.identity.fingerprint != job.identity.identity.fingerprint {
        return Err("scope");
    }
    let scope = catalog(&app)
        .authorized_scope(&project_id, &profile_id)
        .map_err(project_error)?
        .ok_or("scope")?;
    if scope.id != job.scope.id
        || scope.project_folder != job.scope.project_folder
        || scope.home != job.scope.home
    {
        return Err("scope");
    }
    let snapshot = job.snapshot()?;
    if !registry::matches_snapshot(
        thread_id.as_deref(),
        known_id.as_deref(),
        snapshot.thread_id.as_deref(),
        &snapshot.id,
    ) || (known_id.as_deref() == Some(snapshot.id.as_str())
        && known_revision == Some(snapshot.revision))
    {
        return Ok(None);
    }
    Ok(Some(snapshot.clone()))
}

struct TurnFiles {
    paths: Vec<Option<std::path::PathBuf>>,
    _directory: Option<tempfile::TempDir>,
}

impl TurnFiles {
    fn new(catalog: &Catalog, submission: &DraftSubmission) -> Result<Self, &'static str> {
        let has_image = submission
            .attachments
            .iter()
            .any(|file| file.info.kind == AttachmentKind::Image);
        let directory = if has_image {
            let root = catalog.attachment_temp_root().map_err(project_error)?;
            let directory = tempfile::Builder::new()
                .prefix("image-")
                .tempdir_in(root)
                .map_err(|_| "draft-storage")?;
            profile_vault::private_dir(directory.path()).map_err(|_| "draft-storage")?;
            Some(directory)
        } else {
            None
        };
        let mut paths = Vec::new();
        for (index, file) in submission.attachments.iter().enumerate() {
            if file.info.kind == AttachmentKind::Image {
                let path = directory
                    .as_ref()
                    .ok_or("draft-storage")?
                    .path()
                    .join(format!("{index}.png"));
                std::fs::write(&path, file.payload()).map_err(|_| "draft-storage")?;
                paths.push(Some(path));
            } else {
                paths.push(None);
            }
        }
        Ok(Self {
            paths,
            _directory: directory,
        })
    }

    fn inputs<'a>(
        &'a self,
        submission: &'a DraftSubmission,
    ) -> Result<Vec<TurnAttachment<'a>>, ProbeError> {
        self.paths
            .iter()
            .zip(&submission.attachments)
            .map(|(path, file)| match path {
                Some(path) => Ok(TurnAttachment::Image(path)),
                None => Ok(TurnAttachment::Text {
                    name: &file.info.name,
                    content: std::str::from_utf8(file.payload()).map_err(|_| ProbeError::Input)?,
                }),
            })
            .collect()
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct StudioSteerReply {
    status: &'static str,
    draft_cleared: bool,
}

/// Text-only steering. Read the encrypted persisted draft rather than accepting
/// a second copy of the message from IPC. Never hold the run registry while
/// waiting for native acknowledgement; stop and polling stay available.
#[tauri::command]
pub(super) async fn steer_studio_chat(
    handle: tauri::AppHandle,
    project_id: String,
    profile_id: String,
    id: String,
    thread_id: String,
    turn_id: String,
    revision: u32,
) -> Result<StudioSteerReply, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let app = handle.state::<App>();
        let catalog = catalog(&app);
        let job = {
            let jobs = app.studio_chat.lock().map_err(|_| "storage")?;
            jobs.0.get(&project_id, &profile_id).ok_or("scope")?.clone()
        };
        // One caller at a time for the lifetime of the result, not just enqueue.
        let _in_flight = job.steering_in_flight.try_lock().map_err(|_| "busy")?;
        let (intent, receiver, prompt) = {
            let snapshot = job.snapshot()?;
            if snapshot.id != id
                || snapshot.thread_id.as_deref() != Some(thread_id.as_str())
                || snapshot.turn_id.as_deref() != Some(turn_id.as_str())
                || snapshot.state != "running"
                || snapshot.review_changes
                || snapshot.approval.is_some()
                || job.stop.load(Ordering::Relaxed)
                || snapshot.steered_messages.len() >= MAX_STEER_MESSAGES
                || snapshot
                    .usage
                    .as_ref()
                    .is_some_and(|usage| usage.budget_reached)
            {
                return Err("steering-unavailable");
            }
            ensure_unchanged(&app, &job.project, &job.identity, &job.scope)?;
            if catalog
                .has_unresolved_steering(&job.scope, &thread_id)
                .map_err(project_error)?
            {
                return Err("steering-blocked");
            }
            let draft = catalog
                .read_draft(&job.scope, &thread_id)
                .map_err(project_error)?;
            if draft.revision != revision {
                return Err("draft-conflict");
            }
            if draft.prompt.trim().is_empty()
                || draft.prompt.len() > MAX_PROMPT_BYTES
                || !draft.attachments.is_empty()
            {
                return Err("steering-input");
            }
            let parent = id.parse::<i64>().map_err(|_| "scope")?;
            let intent = catalog
                .begin_steering(&job.scope, parent, &thread_id, &turn_id, revision)
                .map_err(project_error)?;
            let (request, receiver) = SteerRequest::new(turn_id, draft.prompt.clone());
            // On a full or disconnected channel the request is dropped without
            // dispatch, and its own result channel reports NotSent.
            if let Err(error) = job.steering.try_send(request) {
                drop(error);
            }
            (intent, receiver, draft.prompt)
        };
        let result = receiver
            .recv_timeout(STEER_WAIT)
            .unwrap_or(SteerResult::Unknown);
        let (outcome, status) = match result {
            SteerResult::Accepted => (SteeringOutcome::Accepted, "accepted"),
            SteerResult::Rejected => (SteeringOutcome::Rejected, "rejected"),
            SteerResult::Unsupported => (SteeringOutcome::Unsupported, "unsupported"),
            SteerResult::NotSent => (SteeringOutcome::NotSent, "not-sent"),
            SteerResult::Unknown => (SteeringOutcome::Unknown, "unknown"),
        };
        let cleared = catalog
            .finish_steering(&job.scope, intent, outcome)
            .map_err(|_| "steering-unknown")?;
        if outcome == SteeringOutcome::Accepted {
            let mut snapshot = job.snapshot()?;
            snapshot.steered_messages.push(Message {
                id: intent.to_string(),
                text: prompt,
            });
            snapshot.revision = snapshot.revision.saturating_add(1);
        }
        Ok(StudioSteerReply {
            status,
            draft_cleared: cleared,
        })
    })
    .await
    .map_err(|_| "steering-unknown")?
}

#[tauri::command]
pub(super) async fn list_studio_steering(
    handle: tauri::AppHandle,
    project_id: String,
    profile_id: String,
    thread_id: String,
) -> Result<Vec<SteeringIntent>, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let app = handle.state::<App>();
        let profile = enabled_profile(&app, &profile_id)?;
        let scope = ready_scope(&app, &project_id, &profile)?;
        let catalog = catalog(&app);
        require_owned_thread(&catalog, &scope, &thread_id)?;
        catalog
            .steering_recoveries(&scope, Some(&thread_id))
            .map_err(project_error)
    })
    .await
    .map_err(|_| "storage")?
}

#[tauri::command]
pub(super) async fn mark_studio_steering_reviewed(
    handle: tauri::AppHandle,
    project_id: String,
    profile_id: String,
    thread_id: String,
    intent_id: String,
) -> Result<(), &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let app = handle.state::<App>();
        let profile = enabled_profile(&app, &profile_id)?;
        let scope = ready_scope(&app, &project_id, &profile)?;
        let catalog = catalog(&app);
        require_owned_thread(&catalog, &scope, &thread_id)?;
        let intent = intent_id.parse::<i64>().map_err(|_| "turn-intent")?;
        // Use the thread-filtered recovery page to reject foreign IDs.
        if !catalog
            .steering_recoveries(&scope, Some(&thread_id))
            .map_err(project_error)?
            .iter()
            .any(|item| item.id == intent_id)
        {
            return Err("turn-intent");
        }
        let jobs = app.studio_chat.lock().map_err(|_| "storage")?;
        if jobs
            .0
            .get(&project_id, &profile_id)
            .is_some_and(|job| job.is_running().unwrap_or(true))
        {
            return Err("turn-busy");
        }
        catalog
            .mark_steering_reviewed(&scope, intent)
            .map_err(project_error)
    })
    .await
    .map_err(|_| "storage")?
}

#[tauri::command]
pub(super) fn stop_studio_chat(
    app: tauri::State<App>,
    project_id: String,
    profile_id: String,
    id: String,
) -> Result<ChatSnapshot, &'static str> {
    let jobs = app.studio_chat.lock().map_err(|_| "storage")?;
    let job = jobs.0.get(&project_id, &profile_id).ok_or("scope")?;
    let mut snapshot = job.snapshot()?;
    if snapshot.id != id {
        return Err("scope");
    }
    job.request_stop(&mut snapshot);
    Ok(snapshot.clone())
}

#[tauri::command]
pub(super) fn resolve_studio_approval(
    app: tauri::State<App>,
    project_id: String,
    profile_id: String,
    id: String,
    approval_id: u32,
    accept: bool,
) -> Result<ChatSnapshot, &'static str> {
    let jobs = app.studio_chat.lock().map_err(|_| "storage")?;
    let job = jobs.0.get(&project_id, &profile_id).ok_or("scope")?;
    let sender = job.review.as_ref().ok_or("approval-stale")?;
    let mut snapshot = job.snapshot()?;
    if snapshot.id != id
        || snapshot.state != "running"
        || snapshot
            .approval
            .as_ref()
            .is_none_or(|prompt| prompt.id != approval_id)
    {
        return Err("approval-stale");
    }
    if accept {
        ensure_unchanged(&app, &job.project, &job.identity, &job.scope)?;
    }
    sender
        .try_send(ReviewDecision {
            prompt: approval_id,
            accept,
        })
        .map_err(|_| "approval-stale")?;
    snapshot.approval = None;
    snapshot.revision = snapshot.revision.saturating_add(1);
    Ok(snapshot.clone())
}
