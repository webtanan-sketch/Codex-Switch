use crate::{history::valid_id, same_project, transport::Transport, ProbeError, TextEvent};
use serde::Serialize;
use serde_json::Value;
use std::{
    fs,
    io::{self, Write},
    path::{Component, Path},
    time::{Duration, Instant},
};

const MAX_ITEMS: usize = 32;
const MAX_FILES: usize = 8;
const MAX_PREVIEW_BYTES: usize = 32 * 1024;
const MAX_COMMAND_BYTES: usize = 8 * 1024;
const REVIEW_TIME: Duration = Duration::from_secs(90);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ApprovalKind {
    FileChange,
    Command,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalPrompt {
    pub id: u32,
    pub kind: ApprovalKind,
    pub files: Vec<ApprovalFile>,
    pub command: Option<String>,
    pub cwd: Option<String>,
    pub reason: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalFile {
    path: String,
    operation: &'static str,
    move_to: Option<String>,
    diff: String,
}

#[derive(Clone, Copy)]
pub struct ReviewDecision {
    pub prompt: u32,
    pub accept: bool,
}

struct Pending {
    wire: Value,
    item: String,
    opened: Instant,
    prompt: ApprovalPrompt,
    command_cwd: Option<String>,
}

pub(super) struct Reviews<'a> {
    root: &'a Path,
    proposed: Vec<(String, Vec<ApprovalFile>)>,
    seen_items: Vec<String>,
    seen_requests: Vec<Value>,
    pending: Option<Pending>,
}

impl<'a> Reviews<'a> {
    pub(super) fn new(root: &'a Path) -> Self {
        Self {
            root,
            proposed: Vec::new(),
            seen_items: Vec::new(),
            seen_requests: Vec::new(),
            pending: None,
        }
    }

    pub(super) fn started(&mut self, item: &Value) -> Result<(), ProbeError> {
        let id = item["id"]
            .as_str()
            .filter(|id| valid_id(id))
            .ok_or(ProbeError::Protocol)?;
        if self.seen_items.len() == MAX_ITEMS || self.seen_items.iter().any(|seen| seen == id) {
            return Err(ProbeError::Protocol);
        }
        self.seen_items.push(id.to_owned());
        if item["status"] == "inProgress" {
            if let Some(files) = reviewed_files(self.root, &item["changes"]) {
                self.proposed.push((id.to_owned(), files));
            }
        }
        Ok(())
    }

    pub(super) fn take_request(
        &mut self,
        id: Value,
        method: &str,
        params: &Value,
    ) -> Result<Option<ApprovalPrompt>, ProbeError> {
        if self.seen_requests.len() == MAX_ITEMS || self.seen_requests.contains(&id) {
            return Err(ProbeError::Protocol);
        }
        self.seen_requests.push(id.clone());
        if method == "item/commandExecution/requestApproval" {
            return self.command_request(id, params);
        }
        match method {
            "item/fileChange/requestApproval" => (),
            _ => return Err(ProbeError::ServerRequest),
        }
        let item = params["itemId"]
            .as_str()
            .filter(|id| valid_id(id))
            .ok_or(ProbeError::Protocol)?;
        let Some(index) = self.proposed.iter().position(|(id, _)| id == item) else {
            return Ok(None);
        };
        let (item, files) = self.proposed.swap_remove(index);
        if !params["grantRoot"].is_null() || self.pending.is_some() {
            return Ok(None);
        }
        let prompt = ApprovalPrompt {
            id: self.seen_requests.len() as u32,
            kind: ApprovalKind::FileChange,
            files,
            command: None,
            cwd: None,
            reason: None,
        };
        self.pending = Some(Pending {
            wire: id,
            item,
            opened: Instant::now(),
            prompt: prompt.clone(),
            command_cwd: None,
        });
        Ok(Some(prompt))
    }

    fn command_request(
        &mut self,
        wire: Value,
        params: &Value,
    ) -> Result<Option<ApprovalPrompt>, ProbeError> {
        // This UI grants one command once. Human-entered terminal input,
        // stdin callbacks, unknown kinds, and incomplete requests stay denied.
        if !params["kind"].is_null() && params["kind"] != "command" {
            return Ok(None);
        }
        let Some(item) = params["itemId"].as_str().filter(|id| valid_id(id)) else {
            return Ok(None);
        };
        let Some(command) = params["command"]
            .as_str()
            .filter(|command| !command.trim().is_empty() && command.len() <= MAX_COMMAND_BYTES)
            .filter(|command| safe_display(command))
        else {
            return Ok(None);
        };
        let Some(cwd) = params["cwd"]
            .as_str()
            .and_then(|cwd| relative_directory(self.root, cwd))
        else {
            return Ok(None);
        };
        let reason = match params["reason"].as_str() {
            Some(reason) if reason.len() <= 1024 && safe_display(reason) => Some(reason.to_owned()),
            Some(_) => return Ok(None),
            None => None,
        };
        if self.pending.is_some() {
            return Ok(None);
        }
        let prompt = ApprovalPrompt {
            id: self.seen_requests.len() as u32,
            kind: ApprovalKind::Command,
            files: Vec::new(),
            command: Some(command.to_owned()),
            cwd: Some(cwd.clone()),
            reason,
        };
        self.pending = Some(Pending {
            wire,
            item: item.to_owned(),
            opened: Instant::now(),
            prompt: prompt.clone(),
            command_cwd: Some(cwd),
        });
        Ok(Some(prompt))
    }

    pub(super) fn resolved(&mut self, id: &Value) -> bool {
        if self
            .pending
            .as_ref()
            .is_some_and(|pending| pending.wire == *id)
        {
            self.pending = None;
            return true;
        }
        false
    }

    pub(super) fn completed(&mut self, item: &Value) -> bool {
        self.proposed.retain(|(id, _)| item != id.as_str());
        if self
            .pending
            .as_ref()
            .is_some_and(|pending| item == pending.item.as_str())
        {
            self.pending = None;
            return true;
        }
        false
    }

    pub(super) fn update(
        &mut self,
        transport: &mut Transport<impl Write>,
        stopping: bool,
        decision: Option<ReviewDecision>,
        event: &mut impl FnMut(TextEvent) -> Result<(), ProbeError>,
    ) -> Result<(), ProbeError> {
        let Some(pending) = &self.pending else {
            return Ok(());
        };
        let response = if stopping {
            "cancel"
        } else if pending.opened.elapsed() >= REVIEW_TIME {
            "decline"
        } else if let Some(decision) =
            decision.filter(|decision| decision.prompt == pending.prompt.id)
        {
            let files_valid = pending.prompt.files.iter().all(|file| {
                validate_path(self.root, &file.path)
                    && file
                        .move_to
                        .as_ref()
                        .is_none_or(|path| validate_path(self.root, path))
            });
            let cwd_valid = pending
                .command_cwd
                .as_deref()
                .is_none_or(|cwd| validate_review_directory(self.root, cwd));
            if decision.accept && files_valid && cwd_valid {
                "accept"
            } else {
                "decline"
            }
        } else {
            return Ok(());
        };
        transport.decide(&pending.wire, response)?;
        self.pending = None;
        event(TextEvent::Approval(None))
    }
}

fn reviewed_files(root: &Path, changes: &Value) -> Option<Vec<ApprovalFile>> {
    let changes = changes.as_array()?;
    if changes.is_empty() || changes.len() > MAX_FILES {
        return None;
    }
    let mut bytes = 0;
    changes
        .iter()
        .map(|change| {
            let diff = change["diff"].as_str()?;
            bytes += diff.len();
            if diff.is_empty() || bytes > MAX_PREVIEW_BYTES || !safe_display(diff) {
                return None;
            }
            let kind = &change["kind"];
            let operation = match kind["type"].as_str()? {
                "add" => "add",
                "update" => "update",
                "delete" => "delete",
                _ => return None,
            };
            let move_to = match &kind["move_path"] {
                Value::Null => None,
                Value::String(path) if operation == "update" => Some(relative_file(root, path)?),
                _ => return None,
            };
            // A different wire encoding of a move needs its own schema check.
            if !kind["movePath"].is_null() {
                return None;
            }
            Some(ApprovalFile {
                path: relative_file(root, change["path"].as_str()?)?,
                operation,
                move_to,
                diff: diff.to_owned(),
            })
        })
        .collect()
}

pub(super) fn native_path(path: &str) -> &Path {
    #[cfg(windows)]
    let path = path.strip_prefix(r"\\?\").unwrap_or(path);
    Path::new(path)
}

fn relative_file(root: &Path, path: &str) -> Option<String> {
    let path = native_path(path);
    // App Server emits the resolved absolute path for each patch target.
    let relative = path
        .strip_prefix(native_path(root.to_str()?))
        .ok()?
        .to_str()?;
    validate_path(root, relative).then(|| relative.to_owned())
}

fn relative_directory(root: &Path, path: &str) -> Option<String> {
    let root = native_path(root.to_str()?);
    let path = native_path(path);
    if same_project(path, root) {
        return Some(".".to_owned());
    }
    let relative = path.strip_prefix(root).ok()?.to_str()?;
    validate_directory(root, relative).then(|| relative.to_owned())
}

fn validate_review_directory(root: &Path, relative: &str) -> bool {
    if relative == "." {
        fs::canonicalize(root).is_ok_and(|path| same_project(&path, root))
    } else {
        validate_directory(root, relative)
    }
}

fn validate_directory(root: &Path, relative: &str) -> bool {
    if relative.is_empty() || !fs::canonicalize(root).is_ok_and(|path| same_project(&path, root)) {
        return false;
    }
    let mut current = root.to_path_buf();
    for component in Path::new(relative).components() {
        let Component::Normal(part) = component else {
            return false;
        };
        let Some(name) = part.to_str().filter(|name| safe_component(name)) else {
            return false;
        };
        current.push(name);
        let Ok(info) = fs::symlink_metadata(&current) else {
            return false;
        };
        if linked(&info) || !info.is_dir() {
            return false;
        }
    }
    true
}

fn validate_path(root: &Path, relative: &str) -> bool {
    if relative.is_empty()
        || relative.len() > 1024
        || !fs::canonicalize(root).is_ok_and(|path| same_project(&path, root))
    {
        return false;
    }
    let mut current = root.to_path_buf();
    let mut parts = Path::new(relative).components().peekable();
    while let Some(Component::Normal(part)) = parts.next() {
        let Some(name) = part.to_str().filter(|name| safe_component(name)) else {
            return false;
        };
        current.push(name);
        match fs::symlink_metadata(&current) {
            Ok(info) if linked(&info) => return false,
            Ok(info) if parts.peek().is_none() => {
                return info.is_file() && single_link(&current, &info)
            }
            Ok(info) if info.is_dir() => (),
            Ok(_) => return false,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return parts.all(|part| matches!(part, Component::Normal(name) if name.to_str().is_some_and(safe_component)));
            }
            Err(_) => return false,
        }
    }
    false
}

fn safe_component(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let stem = lower.split('.').next().unwrap_or_default();
    !name.contains([':', '\\', '/', '~', '<', '>', '|', '?', '*', '"'])
        && !name.ends_with(['.', ' '])
        && !name.chars().any(char::is_control)
        && !matches!(
            lower.as_str(),
            ".git" | ".codex" | ".ssh" | "auth.json" | "credentials.json"
        )
        && !matches!(stem, "aux" | "con" | "prn" | "nul" | "conin$" | "conout$")
        && !(["com", "lpt"].iter().any(|prefix| stem.starts_with(prefix))
            && stem.len() > 3
            && stem[3..]
                .chars()
                .all(|c| c.is_ascii_digit() || matches!(c, '¹' | '²' | '³')))
        && !lower.starts_with(".env")
        && safe_display(name)
}

fn safe_display(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    ![
        "access_token",
        "refresh_token",
        "id_token",
        "bearer ",
        "-----begin ",
    ]
    .iter()
    .any(|part| lower.contains(part))
        && !text
            .split(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '-' | '_' | '.'))
            .any(|part| {
                (part.starts_with("sk-") && part.len() >= 20)
                    || (part.starts_with("eyJ") && part.len() >= 24 && part.split('.').count() >= 3)
            })
        && text.chars().all(|c| match c {
            '\t' | '\r' | '\n' => true,
            '\u{061c}'
            | '\u{200e}'
            | '\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}' => false,
            _ => !c.is_control(),
        })
}

pub(super) fn linked(info: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        info.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    info.file_type().is_symlink()
}

#[cfg(unix)]
pub(super) fn single_link(_: &Path, info: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    info.nlink() == 1
}

#[cfg(windows)]
pub(super) fn single_link(path: &Path, _: &fs::Metadata) -> bool {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_REPARSE_POINT,
        FILE_FLAG_OPEN_REPARSE_POINT,
    };
    let Ok(file) = fs::OpenOptions::new()
        .access_mode(0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
    else {
        return false;
    };
    let mut info = std::mem::MaybeUninit::<BY_HANDLE_FILE_INFORMATION>::uninit();
    // The file handle stays open, and Win32 initializes the structure on success.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), info.as_mut_ptr()) } == 0 {
        return false;
    }
    let info = unsafe { info.assume_init() };
    info.nNumberOfLinks == 1 && info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT == 0
}
