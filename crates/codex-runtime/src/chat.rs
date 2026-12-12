use crate::{
    app_server_command,
    history::{valid_id, verify_thread},
    initialize, run_server, same_project, scoped_home,
    transport::{Frame, Transport},
    ProbeError, TIMEOUT,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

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
}

pub struct TurnInput<'a> {
    pub prompt: &'a str,
    pub attachments: &'a [TurnAttachment<'a>],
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
        }
    }
}

impl TurnInput<'_> {
    fn encode(&self) -> Result<Value, ProbeError> {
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
        let size = serde_json::to_vec(&items)
            .map_err(|_| ProbeError::Protocol)?
            .len();
        if size > MAX_INPUT_BYTES {
            return Err(ProbeError::Input);
        }
        Ok(Value::Array(items))
    }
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
    sandbox: Sandbox,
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

/// Run one explicit text message using the official read-only OpenAI policy.
/// The caller checks local account ownership and provides a private, scoped home.
pub fn run_text_turn<'a>(
    executable: &Path,
    home: &Path,
    project: &Path,
    thread_id: Option<&str>,
    input: impl Into<TurnInput<'a>>,
    stop: &AtomicBool,
    mut event: impl FnMut(TextEvent) -> Result<(), ProbeError>,
) -> Result<TextTurnOutcome, ProbeError> {
    let input = input.into().encode()?;
    if stop.load(Ordering::Relaxed) {
        return Ok(TextTurnOutcome::Interrupted);
    }
    let home = scoped_home(home, project)?;
    let mut command = app_server_command(executable, &home, "cli_auth_credentials_store=\"file\"")?;
    command.args(["-c", "features.hooks=false"]);
    run_server(command, |transport| {
        initialize(transport, &home)?;
        if stop.load(Ordering::Relaxed) {
            return Ok(TextTurnOutcome::Interrupted);
        }
        let thread = open_thread(transport, project, thread_id)?;
        event(TextEvent::Thread {
            id: thread.thread.id.clone(),
            model: thread.model,
        })?;
        if stop.load(Ordering::Relaxed) {
            return Ok(TextTurnOutcome::Interrupted);
        }
        run_turn(transport, &thread.thread.id, input, stop, &mut event)
    })
}

fn open_thread(
    transport: &mut Transport<impl Write>,
    project: &Path,
    thread_id: Option<&str>,
) -> Result<ThreadStart, ProbeError> {
    let mut params = json!({
        "cwd": project, "modelProvider": "openai", "approvalPolicy": "never", "sandbox": "read-only",
    });
    let method = if let Some(thread) = thread_id {
        verify_thread(transport, project, thread)?;
        params["threadId"] = json!(thread);
        params["excludeTurns"] = json!(true);
        "thread/resume"
    } else {
        params["ephemeral"] = json!(false);
        "thread/start"
    };
    let result: ThreadStart = transport.request(method, params, TIMEOUT)?;
    if !valid_id(&result.thread.id)
        || thread_id.is_some_and(|expected| result.thread.id != expected)
        || !same_project(&result.thread.cwd, project)
        || !same_project(&result.cwd, project)
    {
        return Err(ProbeError::Scope);
    }
    if result.model_provider != "openai"
        || result.approval_policy != "never"
        || result.sandbox.kind != "readOnly"
        || result.sandbox.network_access
    {
        return Err(ProbeError::Policy);
    }
    Ok(result)
}

fn run_turn(
    transport: &mut Transport<impl Write>,
    thread: &str,
    input: Value,
    stop: &AtomicBool,
    event: &mut impl FnMut(TextEvent) -> Result<(), ProbeError>,
) -> Result<TextTurnOutcome, ProbeError> {
    let request = transport.dispatch(
        "turn/start",
        json!({
            "threadId": thread, "input": input,
            "approvalPolicy": "never", "sandboxPolicy": {"type": "readOnly", "networkAccess": false}
        }),
    )?;
    let started_at = Instant::now();
    let mut acknowledged = false;
    let mut observed_turn = None;
    let mut interrupt = None;
    let mut terminal = None;
    loop {
        if acknowledged {
            if let Some(result) = terminal {
                return Ok(result);
            }
        }
        let elapsed = started_at.elapsed();
        if (!acknowledged && elapsed >= TIMEOUT)
            || interrupt.is_some_and(|(_, sent, _): (_, Instant, _)| sent.elapsed() >= TIMEOUT)
        {
            return Err(ProbeError::Timeout);
        }
        if interrupt.is_none()
            && terminal.is_none()
            && (stop.load(Ordering::Relaxed) || elapsed >= MAX_TURN_TIME)
        {
            if let Some(turn) = &observed_turn {
                let id = transport.dispatch(
                    "turn/interrupt",
                    json!({"threadId": thread, "turnId": turn}),
                )?;
                interrupt = Some((id, Instant::now(), false));
            }
        }
        let Some(frame) = transport.receive(STOP_CHECK)? else {
            continue;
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
                let outcome = response.turn.outcome()?;
                if terminal.is_none() {
                    terminal = outcome;
                } else if outcome.is_some() && terminal != outcome {
                    return Err(ProbeError::Protocol);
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
            Frame::Notification { method, params } if terminal.is_none() => {
                terminal = notification(thread, &mut observed_turn, &method, params, event)?;
            }
            Frame::Notification { .. } => (),
            Frame::ServerRequest => return Err(ProbeError::ServerRequest),
            _ => return Err(ProbeError::Protocol),
        }
    }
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
    event: &mut impl FnMut(TextEvent) -> Result<(), ProbeError>,
) -> Result<Option<TextTurnOutcome>, ProbeError> {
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
    observe_turn(
        observed_turn,
        params["turnId"].as_str().ok_or(ProbeError::Protocol)?,
    )?;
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

    fn frames<'a>(input: &'a mut Vec<u8>, values: &[Value]) -> Transport<&'a mut Vec<u8>> {
        let (sender, receiver) = mpsc::channel();
        for value in values {
            let line = format!("{value}\n");
            sender
                .send(read_frame(&mut Cursor::new(line), &mut Vec::new()))
                .unwrap();
        }
        Transport::new(input, receiver)
    }

    fn turn_reply(status: &str) -> Value {
        json!({"id":1,"result":{"turn":{"id":"fixture-turn","status":status}}})
    }

    fn completed(status: &str, error: Value) -> Value {
        json!({"method":"turn/completed","params":{"threadId":"fixture-thread","turn":{
            "id":"fixture-turn","status":status,"error":error
        }}})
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
                json!([text_item("سلام")]),
                &AtomicBool::new(false),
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
                json!([text_item("Stop test")]),
                &AtomicBool::new(true),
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
                    json!([text_item("Test")]),
                    &AtomicBool::new(false),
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
                json!([text_item("Test")]),
                &AtomicBool::new(false),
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
            let started = open_thread(transport, &project, None)?;
            assert!(!started.model.is_empty());
            Ok(())
        })
        .unwrap();
        assert!(!home.join("auth.json").exists());
    }
}
