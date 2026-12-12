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
    if !valid_id(thread) || !cursor.is_none_or(valid_cursor) {
        return Err(ProbeError::Scope);
    }
    let home = scoped_home(home, project)?;
    let command = app_server_command(executable, &home, "cli_auth_credentials_store=\"file\"")?;
    run_server(command, |transport| {
        initialize(transport, &home)?;
        verify_thread(transport, project, thread)?;
        history_page(transport, thread, cursor)
    })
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
