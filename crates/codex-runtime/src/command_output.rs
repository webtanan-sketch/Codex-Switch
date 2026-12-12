use crate::{
    history::valid_id,
    same_project,
    test_output::{TestOutput, TestOutputReader},
    ProbeError,
};
use regex::Regex;
use serde::Serialize;
use serde_json::Value;
use std::{
    fs,
    path::{Component, Path},
    sync::OnceLock,
};

const MAX_COMMANDS: usize = 12;
const MAX_LABEL_BYTES: usize = 1024;
const MAX_LINE_BYTES: usize = 4096;
const MAX_OUTPUT_BYTES: usize = 12 * 1024;
const MAX_LOG_BYTES: usize = 128 * 1024;

pub struct CapturedCommandLog {
    pub id: String,
    pub command: Option<String>,
    pub text: String,
    pub exit_code: Option<i32>,
    pub partial: bool,
    pub redacted: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CommandState {
    InProgress,
    Completed,
    Failed,
    Declined,
    Interrupted,
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandActivity {
    pub id: String,
    state: CommandState,
    command: Option<String>,
    exit_code: Option<i32>,
    duration_ms: Option<u64>,
    output: String,
    redacted: bool,
    truncated: bool,
    test_output: Option<TestOutput>,
}

impl CommandActivity {
    pub fn finish_turn(&mut self, interrupted: bool) {
        if self.state == CommandState::InProgress {
            self.state = if interrupted {
                CommandState::Interrupted
            } else {
                CommandState::Unavailable
            };
        }
    }
}

struct CommandStream {
    activity: CommandActivity,
    tests: TestOutputReader,
    pending: String,
    oversized: bool,
    private_key: bool,
    retained: Option<String>,
    log_limited: bool,
}

impl CommandStream {
    fn new(id: String, command: Option<String>) -> Self {
        Self {
            activity: CommandActivity {
                id,
                state: CommandState::InProgress,
                command,
                exit_code: None,
                duration_ms: None,
                output: String::new(),
                redacted: false,
                truncated: false,
                test_output: None,
            },
            tests: TestOutputReader::default(),
            pending: String::new(),
            oversized: false,
            private_key: false,
            retained: None,
            log_limited: false,
        }
    }

    fn append(&mut self, data: &str) {
        for part in data.split_inclusive('\n') {
            let end = part.ends_with('\n');
            if self.pending.len() + part.len() > MAX_LINE_BYTES {
                self.oversized = true;
                self.activity.truncated = true;
                self.pending.clear();
            } else if !self.oversized {
                self.pending.push_str(part);
            }
            if end {
                self.flush();
            }
        }
    }

    fn flush(&mut self) {
        if self.oversized {
            self.oversized = false;
            // Its uninspected bytes could contain the beginning of a private key.
            self.private_key = true;
            self.tests.gap();
            self.log_limited = true;
            return;
        }
        let line = normalize(&self.pending.replace("\r\n", "\n"));
        let begin_key = line.contains("-----BEGIN ") && line.contains("PRIVATE KEY-----");
        let end_key = line.contains("-----END ") && line.contains("PRIVATE KEY-----");
        let hidden = self.private_key
            || begin_key
            || end_key
            || sensitive(&line)
            || line
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\t' | '\n'));
        self.private_key = (self.private_key || begin_key) && !end_key;
        if hidden {
            self.activity.redacted = true;
            self.tests.gap();
        } else {
            self.tests.line(&line);
            if let Some(text) = &mut self.retained {
                if !self.log_limited && text.len() + line.len() <= MAX_LOG_BYTES {
                    text.push_str(&line);
                } else {
                    self.log_limited = true;
                }
            }
            if self.activity.output.len() + line.len() <= MAX_OUTPUT_BYTES {
                self.activity.output.push_str(&line);
            } else {
                self.activity.truncated = true;
            }
        }
        self.pending.clear();
    }
}

pub(super) struct Commands<'a> {
    project: &'a Path,
    streams: Vec<CommandStream>,
    limited: bool,
    retain_logs: bool,
}

impl<'a> Commands<'a> {
    pub(super) fn new(project: &'a Path) -> Self {
        Self {
            project,
            streams: Vec::new(),
            limited: false,
            retain_logs: false,
        }
    }

    pub(super) fn with_log_capture(mut self, enabled: bool) -> Self {
        self.retain_logs = enabled;
        self
    }

    pub(super) fn into_logs(self) -> Vec<CapturedCommandLog> {
        self.streams
            .into_iter()
            .filter_map(|stream| {
                let activity = stream.activity;
                Some(CapturedCommandLog {
                    id: activity.id,
                    command: activity.command,
                    text: stream.retained?,
                    exit_code: activity.exit_code,
                    partial: stream.log_limited || activity.state == CommandState::InProgress,
                    redacted: activity.redacted,
                })
            })
            .collect()
    }

    pub(super) fn delta(&mut self, params: &Value) -> Result<Option<CommandActivity>, ProbeError> {
        let id = item_id(&params["itemId"])?;
        let Some(stream) = self
            .streams
            .iter_mut()
            .find(|stream| stream.activity.id == id)
        else {
            return Ok(None);
        };
        if stream.activity.state != CommandState::InProgress {
            return Ok(None);
        }
        let data = params["delta"].as_str().ok_or(ProbeError::Protocol)?;
        let before = (
            stream.activity.output.len(),
            stream.activity.redacted,
            stream.activity.truncated,
        );
        stream.append(data);
        let after = (
            stream.activity.output.len(),
            stream.activity.redacted,
            stream.activity.truncated,
        );
        Ok((before != after).then(|| stream.activity.clone()))
    }

    pub(super) fn item(
        &mut self,
        item: &Value,
        completed: bool,
    ) -> Result<CommandUpdate, ProbeError> {
        let id = item_id(&item["id"])?;
        let cwd = item["cwd"].as_str().ok_or(ProbeError::Protocol)?;
        if !inside_project(self.project, Path::new(cwd)) {
            return Ok(CommandUpdate::None);
        }
        let existing = self
            .streams
            .iter()
            .position(|stream| stream.activity.id == id);
        let mut state = match (completed, item["status"].as_str()) {
            (false, Some("inProgress")) => CommandState::InProgress,
            (true, Some("completed")) => CommandState::Completed,
            (true, Some("failed")) => CommandState::Failed,
            (true, Some("declined")) => CommandState::Declined,
            _ => return Err(ProbeError::Protocol),
        };
        let exit_code = item["exitCode"]
            .as_i64()
            .and_then(|code| i32::try_from(code).ok());
        if state == CommandState::Completed && exit_code.is_some_and(|code| code != 0) {
            state = CommandState::Failed;
        }
        let stream = match existing {
            Some(index)
                if completed && self.streams[index].activity.state == CommandState::InProgress =>
            {
                &mut self.streams[index]
            }
            Some(_) => return Ok(CommandUpdate::None),
            None if self.streams.len() < MAX_COMMANDS => {
                let command = item["command"].as_str().and_then(label);
                let mut stream = CommandStream::new(id.to_owned(), command);
                stream.retained = self.retain_logs.then(String::new);
                self.streams.push(stream);
                self.streams.last_mut().expect("a stream was just inserted")
            }
            None if !self.limited => {
                self.limited = true;
                return Ok(CommandUpdate::Limited);
            }
            None => return Ok(CommandUpdate::None),
        };
        if completed {
            if let Some(output) = item["aggregatedOutput"]
                .as_str()
                .filter(|output| !output.is_empty())
                .filter(|_| {
                    !stream.activity.redacted
                        && !stream.log_limited
                        && (!stream.activity.truncated || stream.retained.is_some())
                        && !stream.private_key
                })
            {
                // The completion snapshot replaces the earlier stream to avoid duplicate output.
                stream.activity.output.clear();
                if let Some(text) = &mut stream.retained {
                    text.clear();
                }
                stream.tests = TestOutputReader::default();
                stream.oversized = false;
                stream.pending.clear();
                stream.private_key = false;
                stream.append(output);
            }
            if !stream.pending.is_empty() || stream.oversized {
                stream.flush();
            }
            stream.activity.state = state;
            stream.activity.exit_code = exit_code;
            stream.activity.duration_ms = item["durationMs"].as_u64();
            if matches!(state, CommandState::Completed | CommandState::Failed) {
                stream.activity.test_output = std::mem::take(&mut stream.tests).finish();
            }
        }
        Ok(CommandUpdate::Activity(stream.activity.clone()))
    }
}

pub(super) enum CommandUpdate {
    None,
    Limited,
    Activity(CommandActivity),
}

fn item_id(value: &Value) -> Result<&str, ProbeError> {
    value
        .as_str()
        .filter(|id| valid_id(id))
        .ok_or(ProbeError::Protocol)
}

fn inside_project(project: &Path, cwd: &Path) -> bool {
    fn drive_path(path: &Path) -> &Path {
        #[cfg(windows)]
        if let Some(path) = path.to_str().and_then(|path| path.strip_prefix(r"\\?\")) {
            return Path::new(path);
        }
        path
    }
    let Ok(relative) = drive_path(cwd).strip_prefix(drive_path(project)) else {
        return false;
    };
    if !cwd.is_absolute()
        || !relative
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
    {
        return false;
    }
    fs::canonicalize(cwd).is_ok_and(|path| {
        same_project(&path, project) || drive_path(&path).starts_with(drive_path(project))
    })
}

fn normalize(line: &str) -> String {
    static ANSI: OnceLock<Regex> = OnceLock::new();
    let clean =
        ANSI.get_or_init(|| Regex::new(r"\x1b\[[0-?]*[ -/]*[@-~]").expect("static ANSI pattern"));
    clean.replace_all(line, "").chars().filter(|c| !matches!(c,
        '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}' | '\u{2066}'..='\u{2069}' | '\u{feff}'
    )).collect()
}

pub(super) fn sensitive(line: &str) -> bool {
    static CREDENTIAL: OnceLock<Regex> = OnceLock::new();
    CREDENTIAL.get_or_init(|| Regex::new(
        r#"(?ix)
        \b(?:authorization|proxy[-_]authorization|cookie|set[-_]cookie|password|passwd|secret|(?:access|refresh|id)[-_]?token|(?:openai[-_])?api[-_]?key|sms[-_]?key)\b["']?\s*[:=]
        | --(?:token|secret|password|api[-_]?key)(?:\s|=)
        | \b(?:bearer|basic)\s+\S+
        | \b(?:sk-[a-z0-9_-]{8,}|gh[pousr]_[a-z0-9_-]{12,}|github_pat_[a-z0-9_-]{12,}|xox[baprs]-[a-z0-9_-]{12,}|eyJ[a-z0-9_-]{5,}\.[a-z0-9_-]{8,}\.[a-z0-9_-]{8,})
        | \bauth[.]json\b
        "#,
    ).expect("static credential pattern")).is_match(line)
}

fn label(command: &str) -> Option<String> {
    if command.len() > MAX_LABEL_BYTES {
        return None;
    }
    let command = normalize(command);
    (!command.is_empty() && !command.chars().any(char::is_control) && !sensitive(&command))
        .then_some(command)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn item(root: &Path, id: &str, status: &str) -> Value {
        json!({"id":id,"cwd":root,"type":"commandExecution","command":"fixture","status":status})
    }

    #[test]
    fn only_releases_complete_sanitized_lines_and_hides_split_credentials() {
        let mut stream = CommandStream::new("fixture".to_owned(), None);
        stream.append("hello\r\nAuthorization: Bea");
        assert_eq!(stream.activity.output, "hello\n");
        stream.append("rer fixture-credential\nresult\n");
        stream.append("sk-\x1b[34mnot-a-real-credential\x1b[0m\n");
        stream.append("-----BEGIN TEST PRIVATE KEY-----\nfixture-key-body\n");
        stream.append("-----END TEST PRIVATE KEY-----\nخروجی");
        assert_eq!(stream.activity.output, "hello\nresult\n");
        stream.flush();
        assert_eq!(stream.activity.output, "hello\nresult\nخروجی");
        assert!(stream.activity.redacted);
        assert!(label("curl --token fixture-credential").is_none());
    }

    #[test]
    fn final_aggregate_replaces_stream_and_reported_nonzero_exit_is_failure() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().canonicalize().unwrap();
        let mut commands = Commands::new(&folder);
        let _ = commands
            .item(&item(&folder, "item-a", "inProgress"), false)
            .unwrap();
        let first = commands
            .delta(&json!({"itemId":"item-a","delta":"test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out\n"}))
            .unwrap()
            .unwrap();
        assert!(first.test_output.is_none());
        let mut ended = item(&folder, "item-a", "completed");
        let final_output = "test result: FAILED. 2 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s";
        ended["aggregatedOutput"] = json!(final_output);
        ended["exitCode"] = json!(7);
        let CommandUpdate::Activity(activity) = commands.item(&ended, true).unwrap() else {
            panic!("missing completion");
        };
        assert_eq!(activity.output, final_output);
        assert_eq!(activity.state, CommandState::Failed);
        assert_eq!(activity.exit_code, Some(7));
        let value = serde_json::to_value(activity).unwrap();
        assert_eq!(value["testOutput"]["summaries"]["rust"]["reports"], 1);
        assert_eq!(
            value["testOutput"]["summaries"]["rust"]["counts"]["failed"],
            1
        );
        assert!(commands
            .delta(&json!({"itemId":"item-a","delta":"stale\n"}))
            .unwrap()
            .is_none());
    }

    #[test]
    fn tests_are_counted_past_the_preview_limit_and_only_use_safe_lines() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().canonicalize().unwrap();
        let mut commands = Commands::new(&folder);
        let _ = commands
            .item(&item(&folder, "item-a", "inProgress"), false)
            .unwrap();
        let output = format!(
            "{}FAILED tests/test_parser.py::secret - Authorization: Bea",
            "plain line\n".repeat(1350)
        );
        commands
            .delta(&json!({"itemId":"item-a","delta":output}))
            .unwrap();
        commands.delta(&json!({"itemId":"item-a","delta":"rer fixture-credential\nFAILED tests/test_parser.py::test_visible - ValueError\n1 failed, 4 passed in 0.08s"})).unwrap();
        let CommandUpdate::Activity(activity) = commands
            .item(&item(&folder, "item-a", "failed"), true)
            .unwrap()
        else {
            panic!("expected command completion");
        };
        assert!(activity.truncated && activity.redacted);
        assert!(!activity.output.contains("passed"));
        let value = serde_json::to_value(activity).unwrap();
        assert_eq!(
            value["testOutput"]["summaries"]["pytest"]["counts"]["passed"],
            4
        );
        assert_eq!(
            value["testOutput"]["details"],
            json!(["FAILED tests/test_parser.py::test_visible - ValueError"])
        );
        assert!(!value.to_string().contains("fixture-credential"));
    }

    #[test]
    fn opt_in_command_log_bypasses_the_preview_cap_and_excludes_secrets() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().canonicalize().unwrap();
        let mut commands = Commands::new(&folder).with_log_capture(true);
        let _ = commands
            .item(&item(&folder, "item-a", "inProgress"), false)
            .unwrap();
        let lines = "test output\n".repeat(2200);
        commands
            .delta(&json!({"itemId":"item-a","delta":lines}))
            .unwrap();
        commands
            .delta(&json!({"itemId":"item-a","delta":"Authorization: Bea"}))
            .unwrap();
        commands.delta(&json!({"itemId":"item-a","delta":"rer fixture-credential\nlast line\nunfinished fragment"})).unwrap();
        let logs = commands.into_logs();
        assert_eq!(logs.len(), 1);
        assert!(logs[0].text.len() > MAX_OUTPUT_BYTES);
        assert!(logs[0].text.ends_with("last line\n"));
        assert!(!logs[0].text.contains("fixture-credential"));
        assert!(logs[0].redacted && logs[0].partial);
        let mut disabled = Commands::new(&folder);
        let _ = disabled
            .item(&item(&folder, "item-a", "inProgress"), false)
            .unwrap();
        assert!(disabled.into_logs().is_empty());
    }

    #[test]
    fn rejects_foreign_paths_and_bounds_tool_entries_and_output() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().canonicalize().unwrap().join("project");
        fs::create_dir(&folder).unwrap();
        let mut commands = Commands::new(&folder);
        assert!(matches!(
            commands
                .item(&item(root.path(), "outside", "inProgress"), false)
                .unwrap(),
            CommandUpdate::None
        ));
        assert!(commands
            .delta(&json!({"itemId":"outside","delta":"foreign\n"}))
            .unwrap()
            .is_none());
        for index in 0..MAX_COMMANDS {
            assert!(matches!(
                commands
                    .item(
                        &item(&folder, &format!("item-{index}"), "inProgress"),
                        false
                    )
                    .unwrap(),
                CommandUpdate::Activity(_)
            ));
        }
        assert!(matches!(
            commands
                .item(&item(&folder, "extra", "inProgress"), false)
                .unwrap(),
            CommandUpdate::Limited
        ));
        let data = "x".repeat(MAX_LINE_BYTES + 1);
        let delta = commands
            .delta(&json!({"itemId":"item-0","delta":data}))
            .unwrap()
            .unwrap();
        assert!(delta.truncated);
        assert!(delta.output.is_empty());
        let data = format!("{}\n", "x".repeat(256)).repeat(100);
        let delta = commands
            .delta(&json!({"itemId":"item-1","delta":data}))
            .unwrap()
            .unwrap();
        assert!(delta.truncated);
        assert!(delta.output.len() <= MAX_OUTPUT_BYTES);
    }
}
