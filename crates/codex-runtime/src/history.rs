use crate::{
    app_server_command, initialize, run_server, same_project, scoped_home, transport::Transport,
    ProbeError, TIMEOUT,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    io::Write,
    path::{Path, PathBuf},
};

const HISTORY_LIMIT: usize = 12;
const MAX_CURSOR_BYTES: usize = 4096;
const MAX_TEXT_BYTES: usize = 24 * 1024;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadHistory {
    messages: Vec<HistoryMessage>,
    next_cursor: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct HistoryMessage {
    id: String,
    turn_id: String,
    role: &'static str,
    text: String,
    truncated: bool,
}

#[derive(Deserialize)]
struct ThreadRead {
    thread: StoredThread,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredThread {
    id: String,
    cwd: PathBuf,
    model_provider: String,
    status: StoredStatus,
}

#[derive(Deserialize)]
struct StoredStatus {
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NativePage {
    data: Vec<NativeEntry>,
    next_cursor: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NativeEntry {
    turn_id: String,
    item: Value,
}

pub fn read_project_history(
    executable: &Path,
    home: &Path,
    project: &Path,
    thread: &str,
    cursor: Option<&str>,
) -> Result<ThreadHistory, ProbeError> {
    read_project_history_scoped(executable, home, project, thread, cursor, false)
}

/// Read history only after the App Server confirms the thread is visible to the
/// currently authenticated ChatGPT account.
pub fn read_current_account_project_history(
    executable: &Path,
    home: &Path,
    project: &Path,
    thread: &str,
    cursor: Option<&str>,
) -> Result<ThreadHistory, ProbeError> {
    read_project_history_scoped(executable, home, project, thread, cursor, true)
}

fn read_project_history_scoped(
    executable: &Path,
    home: &Path,
    project: &Path,
    thread: &str,
    cursor: Option<&str>,
    current_account_only: bool,
) -> Result<ThreadHistory, ProbeError> {
    if !valid_id(thread) || !cursor.is_none_or(valid_cursor) {
        #[cfg(test)]
        eprintln!(
            "history request rejected before App Server: thread_id_valid={}, cursor_valid={}",
            valid_id(thread),
            cursor.is_none_or(valid_cursor)
        );
        return Err(ProbeError::Scope);
    }
    let home = match scoped_home(home, project) {
        Ok(home) => home,
        Err(error) => {
            #[cfg(test)]
            eprintln!(
                "history request rejected by home scope: home_absolute={}, home_exists={}, project_absolute={}, project_exists={}",
                home.is_absolute(),
                home.is_dir(),
                project.is_absolute(),
                project.is_dir()
            );
            return Err(error);
        }
    };
    let command = app_server_command(executable, &home, "cli_auth_credentials_store=\"file\"")?;
    run_server(command, |transport| {
        let user_agent = initialize(transport, &home)?;
        if current_account_only {
            if !supports_account_scoped_history(&user_agent) {
                return Err(ProbeError::Unsupported);
            }
            verify_current_account_thread(transport, project, thread)?;
        }
        read_project_history_on_transport(transport, project, thread, cursor)
    })
}

pub(super) fn read_project_history_on_transport(
    transport: &mut Transport<impl Write>,
    project: &Path,
    thread: &str,
    cursor: Option<&str>,
) -> Result<ThreadHistory, ProbeError> {
    verify_thread(transport, project, thread)?;
    history_page(transport, thread, cursor)
}

pub(super) fn supports_account_scoped_history(user_agent: &str) -> bool {
    let version = user_agent
        .strip_prefix("codex_cli_rs/")
        .or_else(|| user_agent.strip_prefix("codex-cli "))
        .and_then(|value| value.split_whitespace().next());
    let Some(version) = version else {
        return false;
    };
    let mut components = version.split('.');
    let parse_component = |component: Option<&str>| {
        let component = component?;
        if component.is_empty() || !component.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        component.parse::<u32>().ok()
    };
    let Some(major) = parse_component(components.next()) else {
        return false;
    };
    let Some(minor) = parse_component(components.next()) else {
        return false;
    };
    let Some(patch) = parse_component(components.next()) else {
        return false;
    };
    components.next().is_none() && [major, minor, patch] >= [0, 174, 0]
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AccountVisibleThread {
    id: String,
    cwd: PathBuf,
}

pub(super) fn verify_current_account_thread(
    transport: &mut Transport<impl Write>,
    project: &Path,
    thread: &str,
) -> Result<(), ProbeError> {
    let page: super::ThreadListResponse<AccountVisibleThread> = transport.request(
        "thread/list",
        json!({
            "cwd": project,
            "limit": 1,
            "includedThreadIds": [thread],
            "currentAccountOnly": true,
            "useStateDbOnly": true
        }),
        TIMEOUT,
    )?;
    if page.data.len() != 1
        || page.data[0].id != thread
        || !same_project(&page.data[0].cwd, project)
    {
        return Err(ProbeError::Scope);
    }
    Ok(())
}

pub(super) fn verify_thread(
    transport: &mut Transport<impl Write>,
    project: &Path,
    thread: &str,
) -> Result<(), ProbeError> {
    if !valid_id(thread) {
        return Err(ProbeError::Scope);
    }
    let result: ThreadRead = transport.request(
        "thread/read",
        json!({"threadId": thread, "includeTurns": false}),
        TIMEOUT,
    )?;
    if result.thread.id != thread || !same_project(&result.thread.cwd, project) {
        #[cfg(test)]
        eprintln!(
            "history thread scope mismatch: id_match={}, cwd_exact_match={}, cwd_ascii_case_insensitive_match={}, reported_cwd={:?}, requested_project={:?}",
            result.thread.id == thread,
            same_project(&result.thread.cwd, project),
            result
                .thread
                .cwd
                .to_string_lossy()
                .eq_ignore_ascii_case(&project.to_string_lossy()),
            result.thread.cwd,
            project
        );
        return Err(ProbeError::Scope);
    }
    if result.thread.model_provider != "openai" {
        return Err(ProbeError::Policy);
    }
    if result.thread.status.kind == "active" {
        return Err(ProbeError::ThreadBusy);
    }
    Ok(())
}

fn history_page(
    transport: &mut Transport<impl Write>,
    thread: &str,
    cursor: Option<&str>,
) -> Result<ThreadHistory, ProbeError> {
    let page: NativePage = transport.request(
        "thread/items/list",
        json!({"threadId": thread, "cursor": cursor, "sortDirection": "desc", "limit": HISTORY_LIMIT}),
        TIMEOUT,
    )?;
    if page.data.len() > HISTORY_LIMIT
        || !page.next_cursor.as_deref().is_none_or(valid_cursor)
        || page
            .next_cursor
            .as_deref()
            .is_some_and(|next| Some(next) == cursor)
    {
        return Err(ProbeError::Protocol);
    }

    let mut messages = Vec::new();
    for entry in page.data.into_iter().rev() {
        if let Some(message) = history_message(entry)? {
            messages.push(message);
        }
    }
    Ok(ThreadHistory {
        messages,
        next_cursor: page.next_cursor,
    })
}

fn history_message(entry: NativeEntry) -> Result<Option<HistoryMessage>, ProbeError> {
    let item = &entry.item;
    let role = match item["type"].as_str() {
        Some("userMessage") => "user",
        Some("agentMessage") => "assistant",
        _ => return Ok(None),
    };
    let id = item["id"]
        .as_str()
        .filter(|id| valid_id(id))
        .ok_or(ProbeError::Protocol)?;
    if !valid_id(&entry.turn_id) {
        return Err(ProbeError::Protocol);
    }

    let mut text = String::new();
    let mut truncated = false;
    if role == "user" {
        let parts = item["content"].as_array().ok_or(ProbeError::Protocol)?;
        for part in parts
            .iter()
            .filter(|part| part["type"].as_str() == Some("text"))
        {
            if !text.is_empty() {
                truncated |= append_text(&mut text, "\n");
            }
            truncated |= append_text(
                &mut text,
                part["text"].as_str().ok_or(ProbeError::Protocol)?,
            );
        }
    } else {
        truncated = append_text(
            &mut text,
            item["text"].as_str().ok_or(ProbeError::Protocol)?,
        );
    }
    Ok(Some(HistoryMessage {
        id: id.into(),
        turn_id: entry.turn_id,
        role,
        text,
        truncated,
    }))
}

fn append_text(target: &mut String, text: &str) -> bool {
    let mut end = text.len().min(MAX_TEXT_BYTES - target.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    target.push_str(&text[..end]);
    end < text.len()
}

pub(super) fn valid_cursor(cursor: &str) -> bool {
    !cursor.is_empty() && cursor.len() <= MAX_CURSOR_BYTES && !cursor.chars().any(char::is_control)
}

pub(super) fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::read_frame;
    use std::{io::Cursor, sync::mpsc};

    #[test]
    fn account_scoped_history_requires_the_stable_supported_protocol_version() {
        for (agent, supported) in [
            ("codex_cli_rs/0.173.9", false),
            ("codex_cli_rs/0.174.0", true),
            ("codex-cli 0.177.0 (windows)", true),
            ("codex_cli_rs/0.177.0-alpha.1", false),
            ("unrelated-service/0.177.0", false),
            ("Codex experimental 0.177.0", false),
            ("Codex experimental", false),
        ] {
            assert_eq!(supports_account_scoped_history(agent), supported, "{agent}");
        }
    }

    #[test]
    fn native_history_requires_current_account_visibility_for_the_exact_thread() {
        let project = Path::new("C:/Project");
        let reply = json!({
            "id":1,
            "result":{"data":[{"id":"thread-current","cwd":project}],"nextCursor":null}
        })
        .to_string()
            + "\n";
        let (sender, receiver) = mpsc::channel();
        sender
            .send(read_frame(&mut Cursor::new(reply), &mut Vec::new()))
            .unwrap();
        let mut input = Vec::new();
        verify_current_account_thread(
            &mut Transport::new(&mut input, receiver),
            project,
            "thread-current",
        )
        .unwrap();
        let request: Value = serde_json::from_slice(
            input
                .split(|byte| *byte == b'\n')
                .find(|line| !line.is_empty())
                .unwrap(),
        )
        .unwrap();
        assert_eq!(request["id"], 1);
        assert_eq!(request["method"], "thread/list");
        assert_eq!(request["params"]["currentAccountOnly"], true);
        assert_eq!(
            request["params"]["includedThreadIds"],
            json!(["thread-current"])
        );

        let reply = b"{\"id\":1,\"result\":{\"data\":[],\"nextCursor\":null}}\n";
        let (sender, receiver) = mpsc::channel();
        sender
            .send(read_frame(&mut Cursor::new(reply), &mut Vec::new()))
            .unwrap();
        assert_eq!(
            verify_current_account_thread(
                &mut Transport::new(Vec::new(), receiver),
                project,
                "thread-other-account",
            )
            .unwrap_err(),
            ProbeError::Scope
        );
    }

    #[test]
    fn history_page_displays_text_in_order_and_keeps_provider_output_out_of_ipc() {
        let reply = json!({"id":1,"result":{"data":[
            {"turnId":"turn","item":{"id":"a","type":"agentMessage","text":"پاسخ"}},
            {"turnId":"turn","item":{"id":"tool","type":"commandExecution","aggregatedOutput":"PRIVATE_FIXTURE"}},
            {"turnId":"turn","item":{"id":"q","type":"userMessage","content":[
                {"type":"text","text":"پرسش"},
                {"type":"localImage","path":"PRIVATE_FIXTURE"},
                {"type":"text","text":"بخش دوم"}
            ]}}
        ],"nextCursor":"older"}}).to_string() + "\n";
        let (sender, receiver) = mpsc::channel();
        sender
            .send(read_frame(&mut Cursor::new(reply), &mut Vec::new()))
            .unwrap();
        let mut input = Vec::new();
        let page = history_page(
            &mut Transport::new(&mut input, receiver),
            "fixture-thread",
            None,
        )
        .unwrap();
        assert_eq!(
            serde_json::to_value(page).unwrap(),
            json!({
                "messages":[
                    {"id":"q","turnId":"turn","role":"user","text":"پرسش\nبخش دوم","truncated":false},
                    {"id":"a","turnId":"turn","role":"assistant","text":"پاسخ","truncated":false}
                ],"nextCursor":"older"
            })
        );
        let request: Value = serde_json::from_slice(&input).unwrap();
        assert_eq!(request["params"]["threadId"], "fixture-thread");
        assert_eq!(request["params"]["sortDirection"], "desc");
        assert_eq!(request["params"]["limit"], HISTORY_LIMIT);
    }

    #[test]
    fn history_rejects_repeated_cursor() {
        let reply = b"{\"id\":1,\"result\":{\"data\":[],\"nextCursor\":\"lost\"}}\n";
        let (sender, receiver) = mpsc::channel();
        sender
            .send(read_frame(&mut Cursor::new(reply), &mut Vec::new()))
            .unwrap();
        assert_eq!(
            history_page(
                &mut Transport::new(Vec::new(), receiver),
                "fixture-thread",
                Some("lost")
            )
            .unwrap_err(),
            ProbeError::Protocol
        );
    }
}
