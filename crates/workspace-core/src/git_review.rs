use crate::{
    canonical_folder, display_path,
    draft::{credential_name, credential_text},
    git_info, is_link, local_absolute_path, project_folder, project_id, read_git_control, Catalog,
    WorkspaceError,
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use similar::TextDiff;
use std::{
    collections::BTreeMap,
    fs::{self, File, Metadata},
    io::Read,
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

#[path = "git_review_index.rs"]
mod index;

const GIT_TIMEOUT: Duration = Duration::from_secs(8);
const MAX_INDEX_OUTPUT: usize = 4 * 1024 * 1024;
const MAX_FILE_BYTES: usize = 192 * 1024;
const MAX_PATCH_BYTES: usize = 160 * 1024;
const MAX_PATCH_LINES: usize = 2_000;
const MAX_CHANGES: usize = 500;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum GitReviewError {
    #[error("The saved project is unavailable.")]
    Project(#[from] WorkspaceError),
    #[error("An installed Git executable could not be found.")]
    GitMissing,
    #[error("The project does not have a supported local Git worktree.")]
    Worktree,
    #[error("Git could not read this working tree.")]
    Read,
    #[error("Git did not respond before the inspection deadline.")]
    Timeout,
    #[error("Git returned more data than the review can display.")]
    Limit,
    #[error("The selected entry has changed. Refresh the list.")]
    Stale,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Area {
    Staged,
    Working,
    Untracked,
}

impl Area {
    fn id_prefix(self) -> &'static str {
        match self {
            Self::Staged => "index",
            Self::Working => "worktree",
            Self::Untracked => "untracked",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum ChangeStatus {
    Added,
    Modified,
    Removed,
    TypeChanged,
    Conflict,
}

#[derive(Serialize)]
pub struct ProjectChange {
    id: String,
    path: String,
    area: Area,
    status: ChangeStatus,
}

#[derive(Serialize)]
pub struct ProjectChanges {
    changes: Vec<ProjectChange>,
    truncated: bool,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum ReviewPatch {
    Text { patch: String, truncated: bool },
    NoTextChange,
    Protected,
    Unavailable,
    TooLarge,
}

struct NativeChange {
    area: Area,
    status: ChangeStatus,
    path: String,
    before: Option<String>,
    after: Option<String>,
    regular: bool,
}

struct ReviewInputs {
    before: Vec<u8>,
    after: Vec<u8>,
}

impl NativeChange {
    fn id(&self) -> String {
        let mut digest = Sha256::new();
        digest.update(self.area.id_prefix().as_bytes());
        digest.update([0]);
        digest.update(self.path.as_bytes());
        format!("{:x}", digest.finalize())
    }
}

pub struct GitReview {
    git: PathBuf,
    git_dir: PathBuf,
    root: PathBuf,
    prefix: PathBuf,
}

impl Catalog {
    pub fn git_review(&self, id: &str) -> Result<GitReview, GitReviewError> {
        let project = project_folder(&self.connect()?, &project_id(id)?)?;
        GitReview::new(&project)
    }
}

impl GitReview {
    pub(super) fn new(project: &Path) -> Result<Self, GitReviewError> {
        let info = git_info(project).ok_or(GitReviewError::Worktree)?;
        let root = canonical_folder(Path::new(&info.root)).map_err(|_| GitReviewError::Worktree)?;
        let prefix = project
            .strip_prefix(&root)
            .map_err(|_| GitReviewError::Worktree)?
            .to_owned();
        let git_dir = if info.linked {
            confirm_worktree_link(&root)?
        } else {
            let directory = root.join(".git");
            let real = canonical_folder(&directory).map_err(|_| GitReviewError::Worktree)?;
            if real != directory {
                return Err(GitReviewError::Worktree);
            }
            real
        };
        Ok(Self {
            git: find_git().ok_or(GitReviewError::GitMissing)?,
            git_dir,
            root,
            prefix,
        })
    }

    pub fn changes(&self) -> Result<ProjectChanges, GitReviewError> {
        let (changes, mut truncated) = self.collect()?;
        truncated |= changes.len() > MAX_CHANGES;
        let mut display = Vec::new();
        for change in changes.into_iter().take(MAX_CHANGES) {
            let path = Path::new(&change.path)
                .strip_prefix(&self.prefix)
                .ok()
                .and_then(Path::to_str)
                .ok_or(GitReviewError::Read)?;
            display.push(ProjectChange {
                id: change.id(),
                path: path.replace('\\', "/"),
                area: change.area,
                status: change.status,
            });
        }
        Ok(ProjectChanges {
            changes: display,
            truncated,
        })
    }

    pub(super) fn search_paths(&self) -> Result<(BTreeMap<String, bool>, bool), GitReviewError> {
        let mut paths = BTreeMap::new();
        let mut skipped = false;
        for (tracked, flags) in [
            (true, &["ls-files", "-z", "--cached"][..]),
            (
                false,
                &[
                    "ls-files",
                    "-z",
                    "--others",
                    "--exclude-per-directory=.gitignore",
                ][..],
            ),
        ] {
            let output = self.scoped_command(flags)?;
            for path in output
                .split(|byte| *byte == 0)
                .filter(|path| !path.is_empty())
            {
                let relative = entry_path(path, &self.prefix).and_then(|path| {
                    Path::new(&path)
                        .strip_prefix(&self.prefix)
                        .ok()?
                        .to_str()
                        .map(|path| path.replace('\\', "/"))
                });
                if let Some(relative) = relative {
                    paths.entry(relative).or_insert(tracked);
                } else {
                    skipped = true;
                }
            }
        }
        Ok((paths, skipped))
    }

    pub fn preview(&self, change_id: &str) -> Result<ReviewPatch, GitReviewError> {
        if !valid_hash(change_id) || change_id.len() != 64 {
            return Err(GitReviewError::Stale);
        }
        let (changes, _) = self.collect()?;
        let change = changes
            .into_iter()
            .take(MAX_CHANGES)
            .find(|entry| entry.id() == change_id)
            .ok_or(GitReviewError::Stale)?;
        if !change.regular || change.status == ChangeStatus::Conflict {
            return Ok(ReviewPatch::Unavailable);
        }
        if change.path.split('/').any(credential_name) {
            return Ok(ReviewPatch::Protected);
        }
        let inputs = self.preview_inputs(&change);
        let inputs = match inputs {
            Ok(Some(inputs)) => inputs,
            Ok(None) => return Ok(ReviewPatch::Unavailable),
            Err(GitReviewError::Limit) => return Ok(ReviewPatch::TooLarge),
            Err(error) => return Err(error),
        };
        Ok(text_patch(&inputs.before, &inputs.after))
    }

    fn collect(&self) -> Result<(Vec<NativeChange>, bool), GitReviewError> {
        // The cached comparison reads only Git objects. Inspect the worktree ourselves to
        // avoid conversion filters that Git can run when rechecking index timestamps.
        const DIFF_FLAGS: [&str; 8] = [
            "--raw",
            "-z",
            "--no-abbrev",
            "--no-ext-diff",
            "--no-textconv",
            "--ignore-submodules=all",
            "--no-renames",
            "--ita-invisible-in-index",
        ];
        let mut args = vec!["diff", "--cached"];
        args.extend(DIFF_FLAGS);
        let staged = self.scoped_command(&args)?;
        let cached = self.scoped_command(&["ls-files", "-v", "--stage", "--debug", "-z"])?;
        let untracked =
            self.scoped_command(&["ls-files", "-z", "--others", "--exclude-standard"])?;
        let mut entries = BTreeMap::new();
        let mut skipped = false;
        collect_raw(
            &staged,
            Area::Staged,
            &self.prefix,
            &mut entries,
            &mut skipped,
        )?;
        skipped |= index::collect_working(&cached, self, &mut entries)?;
        for raw in untracked
            .split(|byte| *byte == 0)
            .filter(|path| !path.is_empty())
        {
            if let Some(path) = entry_path(raw, &self.prefix) {
                let entry = NativeChange {
                    area: Area::Untracked,
                    status: ChangeStatus::Added,
                    path,
                    before: None,
                    after: None,
                    regular: true,
                };
                entries.insert((entry.area, entry.path.clone()), entry);
            } else {
                skipped = true;
            }
        }
        Ok((entries.into_values().collect(), skipped))
    }

    fn scoped_command(&self, args: &[&str]) -> Result<Vec<u8>, GitReviewError> {
        let mut command = self.command()?;
        command.args(args).arg("--");
        if !self.prefix.as_os_str().is_empty() {
            let prefix = self.prefix.to_str().ok_or(GitReviewError::Worktree)?;
            command.arg(prefix.replace('\\', "/"));
        }
        capture(command, MAX_INDEX_OUTPUT)
    }

    fn command(&self) -> Result<Command, GitReviewError> {
        let root = self.root.to_str().ok_or(GitReviewError::Worktree)?;
        let git_dir = self.git_dir.to_str().ok_or(GitReviewError::Worktree)?;
        let mut command = Command::new(&self.git);
        command
            .env_clear()
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env(
                "GIT_CONFIG_GLOBAL",
                if cfg!(windows) { "NUL" } else { "/dev/null" },
            )
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("GIT_NO_LAZY_FETCH", "1")
            .env("GIT_NO_REPLACE_OBJECTS", "1")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_ATTR_NOSYSTEM", "1")
            .env("GIT_ALLOW_PROTOCOL", "")
            .current_dir(&self.root)
            .args([
                "--no-pager",
                "--literal-pathspecs",
                "-c",
                "core.fsmonitor=false",
                "-c",
                "core.untrackedCache=false",
                "-c",
                "core.longpaths=true",
            ])
            .arg("--git-dir")
            .arg(display_path(git_dir))
            .arg("--work-tree")
            .arg(display_path(root));
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            if let Some(root) = std::env::var_os("SystemRoot") {
                command.env("SystemRoot", root);
            }
            command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
        }
        Ok(command)
    }

    fn blob(&self, oid: Option<&str>) -> Result<Vec<u8>, GitReviewError> {
        let Some(oid) = oid else {
            return Ok(Vec::new());
        };
        let mut command = self.command()?;
        command.args(["cat-file", "blob", oid]);
        capture(command, MAX_FILE_BYTES)
    }

    fn preview_inputs(&self, entry: &NativeChange) -> Result<Option<ReviewInputs>, GitReviewError> {
        let before = self.blob(entry.before.as_deref())?;
        let after = if entry.area == Area::Staged {
            self.blob(entry.after.as_deref())?
        } else if entry.status == ChangeStatus::Removed {
            Vec::new()
        } else {
            let Some(after) = working_file(&self.root, &entry.path)? else {
                return Ok(None);
            };
            after
        };
        Ok(Some(ReviewInputs { before, after }))
    }
}

fn confirm_worktree_link(root: &Path) -> Result<PathBuf, GitReviewError> {
    let control = root.join(".git");
    let reference = read_git_control(&control).ok_or(GitReviewError::Worktree)?;
    let target = reference
        .trim()
        .strip_prefix("gitdir: ")
        .ok_or(GitReviewError::Worktree)?;
    let target = canonical_folder(&root.join(target)).map_err(|_| GitReviewError::Worktree)?;
    if target
        .parent()
        .and_then(Path::file_name)
        .and_then(|name| name.to_str())
        != Some("worktrees")
    {
        return Err(GitReviewError::Worktree);
    }
    let backlink = read_git_control(&target.join("gitdir")).ok_or(GitReviewError::Worktree)?;
    if fs::canonicalize(target.join(backlink.trim()))
        .ok()
        .as_deref()
        != Some(&control)
    {
        return Err(GitReviewError::Worktree);
    }
    let common = read_git_control(&target.join("commondir")).ok_or(GitReviewError::Worktree)?;
    let common =
        canonical_folder(&target.join(common.trim())).map_err(|_| GitReviewError::Worktree)?;
    if target.parent().and_then(Path::parent) != Some(&common) {
        return Err(GitReviewError::Worktree);
    }
    Ok(target)
}

fn find_git() -> Option<PathBuf> {
    let mut directories = Vec::new();
    #[cfg(windows)]
    for key in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"] {
        if let Some(directory) = std::env::var_os(key) {
            directories.push(PathBuf::from(directory).join("Git").join("cmd"));
        }
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    directories.extend(std::env::split_paths(&path));
    let executable = if cfg!(windows) { "git.exe" } else { "git" };
    directories
        .into_iter()
        .filter(|directory| local_absolute_path(directory))
        .find_map(|dir| {
            fs::canonicalize(dir.join(executable))
                .ok()
                .filter(|path| local_absolute_path(path) && path.is_file())
        })
}

fn capture(mut command: Command, limit: usize) -> Result<Vec<u8>, GitReviewError> {
    let deadline = Instant::now() + GIT_TIMEOUT;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| GitReviewError::Read)?;
    let result = (|| {
        let output = child.stdout.take().ok_or(GitReviewError::Read)?;
        let (send, receive) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("studio-git-output".into())
            .spawn(move || {
                let mut bytes = Vec::new();
                let result = output
                    .take((limit + 1) as u64)
                    .read_to_end(&mut bytes)
                    .map(|_| bytes);
                let _ = send.send(result);
            })
            .map_err(|_| GitReviewError::Read)?;
        let output = receive
            .recv_timeout(GIT_TIMEOUT)
            .map_err(|error| match error {
                mpsc::RecvTimeoutError::Timeout => GitReviewError::Timeout,
                mpsc::RecvTimeoutError::Disconnected => GitReviewError::Read,
            })?
            .map_err(|_| GitReviewError::Read)?;
        if output.len() > limit {
            return Err(GitReviewError::Limit);
        }
        loop {
            if let Some(status) = child.try_wait().map_err(|_| GitReviewError::Read)? {
                return status
                    .success()
                    .then_some(output)
                    .ok_or(GitReviewError::Read);
            }
            if Instant::now() >= deadline {
                return Err(GitReviewError::Timeout);
            }
            thread::sleep(Duration::from_millis(10));
        }
    })();
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    result
}

type Changes = BTreeMap<(Area, String), NativeChange>;

fn collect_raw(
    raw: &[u8],
    area: Area,
    prefix: &Path,
    entries: &mut Changes,
    skipped: &mut bool,
) -> Result<(), GitReviewError> {
    let mut records = raw.split(|byte| *byte == 0);
    while let Some(header) = records.next().filter(|header| !header.is_empty()) {
        let raw_path = records
            .next()
            .filter(|path| !path.is_empty())
            .ok_or(GitReviewError::Read)?;
        let header = std::str::from_utf8(header).map_err(|_| GitReviewError::Read)?;
        let fields: Vec<&str> = header
            .strip_prefix(':')
            .ok_or(GitReviewError::Read)?
            .split_ascii_whitespace()
            .collect();
        let [old_mode, new_mode, before, after, status] = fields.as_slice() else {
            return Err(GitReviewError::Read);
        };
        if !valid_hash(before) || !valid_hash(after) {
            return Err(GitReviewError::Read);
        }
        let status = match *status {
            "A" => ChangeStatus::Added,
            "M" => ChangeStatus::Modified,
            "D" => ChangeStatus::Removed,
            "T" => ChangeStatus::TypeChanged,
            "U" => ChangeStatus::Conflict,
            _ => return Err(GitReviewError::Read),
        };
        let Some(path) = entry_path(raw_path, prefix) else {
            *skipped = true;
            continue;
        };
        let entry = NativeChange {
            area,
            status,
            path,
            before: object(before),
            after: object(after),
            regular: [*old_mode, *new_mode]
                .iter()
                .all(|mode| matches!(*mode, "000000" | "100644" | "100755")),
        };
        let key = (entry.area, entry.path.clone());
        if entries
            .get(&key)
            .is_none_or(|existing| existing.status != ChangeStatus::Conflict)
        {
            entries.insert(key, entry);
        }
    }
    Ok(())
}

fn valid_hash(value: &str) -> bool {
    matches!(value.len(), 40 | 64) && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn object(oid: &str) -> Option<String> {
    (!oid.bytes().all(|byte| byte == b'0')).then(|| oid.to_owned())
}

fn entry_path(bytes: &[u8], prefix: &Path) -> Option<String> {
    let name = std::str::from_utf8(bytes).ok()?;
    if name.ends_with('/')
        || name.split('/').any(|part| {
            part.is_empty() || matches!(part, "." | "..") || part.eq_ignore_ascii_case(".git")
        })
        || name.chars().any(|ch| {
            ch.is_control()
                || matches!(ch, '\\' | ':' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
    {
        return None;
    }
    let path = Path::new(name);
    (path
        .components()
        .all(|part| matches!(part, Component::Normal(_)))
        && path.starts_with(prefix))
    .then(|| name.to_owned())
}

fn working_file(root: &Path, relative: &str) -> Result<Option<Vec<u8>>, GitReviewError> {
    let path = root.join(relative);
    let metadata = working_metadata(root, relative)?.ok_or(GitReviewError::Stale)?;
    if is_link(&metadata) || !metadata.is_file() {
        return Ok(None);
    }
    let real_path = fs::canonicalize(&path).map_err(|_| GitReviewError::Stale)?;
    let relative_path = real_path.strip_prefix(root).ok().and_then(Path::to_str);
    if relative_path.is_none_or(|relative| {
        relative
            .split(['/', '\\'])
            .any(|part| part.eq_ignore_ascii_case(".git") || credential_name(part))
    }) {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    File::open(real_path)
        .map_err(|_| GitReviewError::Read)?
        .take((MAX_FILE_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| GitReviewError::Read)?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err(GitReviewError::Limit);
    }
    Ok(Some(bytes))
}

pub(super) fn working_metadata(
    root: &Path,
    relative: &str,
) -> Result<Option<Metadata>, GitReviewError> {
    let mut path = root.to_owned();
    let mut last = None;
    for component in Path::new(relative).components() {
        let Component::Normal(part) = component else {
            return Err(GitReviewError::Stale);
        };
        path.push(part);
        match fs::symlink_metadata(&path) {
            Ok(metadata) if is_link(&metadata) => return Ok(Some(metadata)),
            Ok(metadata) => last = Some(metadata),
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                ) =>
            {
                return Ok(None)
            }
            Err(_) => return Err(GitReviewError::Read),
        }
    }
    Ok(last)
}

pub(super) fn viewable_text(data: &[u8]) -> Option<&str> {
    let data = std::str::from_utf8(data).ok()?;
    if data
        .chars()
        .any(|ch| ch.is_control() && !matches!(ch, '\t' | '\r' | '\n'))
    {
        return None;
    }
    Some(data)
}

fn text_patch(before: &[u8], after: &[u8]) -> ReviewPatch {
    let (Some(before), Some(after)) = (viewable_text(before), viewable_text(after)) else {
        return ReviewPatch::Unavailable;
    };
    if credential_text(before) || credential_text(after) {
        return ReviewPatch::Protected;
    }
    if before == after {
        return ReviewPatch::NoTextChange;
    }
    let diff = TextDiff::configure()
        .timeout(Duration::from_millis(300))
        .diff_lines(before, after);
    let mut patch = diff.unified_diff().context_radius(3).to_string();
    let mut end = patch
        .match_indices('\n')
        .nth(MAX_PATCH_LINES - 1)
        .map(|(offset, _)| offset + 1)
        .unwrap_or(patch.len());
    if end > MAX_PATCH_BYTES {
        end = patch.as_bytes()[..MAX_PATCH_BYTES]
            .iter()
            .rposition(|byte| *byte == b'\n')
            .map(|offset| offset + 1)
            .unwrap_or(0);
    }
    let truncated = end < patch.len();
    patch.truncate(end);
    ReviewPatch::Text { patch, truncated }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git(exe: &Path, root: &Path, args: &[&str]) {
        let output = Command::new(exe)
            .current_dir(root)
            .env_clear()
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env(
                "GIT_CONFIG_GLOBAL",
                if cfg!(windows) { "NUL" } else { "/dev/null" },
            )
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "fixture Git command failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    fn setup(exe: &Path, root: &Path) {
        git(exe, root, &["init", "--quiet"]);
        git(exe, root, &["config", "user.name", "Workspace Fixture"]);
        git(
            exe,
            root,
            &["config", "user.email", "fixture@example.invalid"],
        );
        git(exe, root, &["config", "core.autocrlf", "false"]);
        git(exe, root, &["config", "commit.gpgsign", "false"]);
    }

    #[test]
    fn project_search_uses_the_registered_git_prefix_and_ignore_rules() {
        use crate::{SearchMode, SearchQuery};
        let Some(exe) = find_git() else {
            eprintln!("Git integration skipped because no local executable is installed");
            return;
        };
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("repo");
        let selected = root.join("بخش محلی");
        fs::create_dir_all(&selected).unwrap();
        setup(&exe, &root);
        fs::write(root.join(".gitignore"), "*.ignored\n").unwrap();
        fs::write(root.join("outside.txt"), "fixture needle elsewhere").unwrap();
        fs::write(selected.join("indexed.ignored"), "fixture needle tracked").unwrap();
        git(&exe, &selected, &["add", "-f", "--", "indexed.ignored"]);
        fs::write(selected.join("working.txt"), "fixture needle untracked").unwrap();
        fs::write(selected.join("secret.ignored"), "fixture needle omitted").unwrap();
        let catalog = Catalog::new(&temp.path().join("studio"));
        let registered = catalog.add_folder(&selected).unwrap().project;
        let report = catalog
            .search_project(
                &registered.id,
                &SearchQuery {
                    term: "fixture needle".to_owned(),
                    mode: SearchMode::Text,
                    match_case: true,
                    exclude: Vec::new(),
                },
            )
            .unwrap();
        let json = serde_json::to_value(report).unwrap();
        assert_eq!(json["gitInventory"], true);
        assert_eq!(json["files"].as_array().unwrap().len(), 2);
        assert_eq!(json["files"][0]["path"], "indexed.ignored");
        assert_eq!(json["files"][0]["source"], "tracked");
        assert_eq!(json["files"][1]["path"], "working.txt");
        assert_eq!(json["files"][1]["source"], "untracked");
    }

    #[test]
    fn review_compares_index_and_worktree_without_invoking_drivers_or_leaving_scope() {
        let Some(exe) = find_git() else {
            eprintln!("Git integration skipped because no local executable is installed");
            return;
        };
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("repo");
        let selected = root.join("پروژهٔ فارسی");
        fs::create_dir_all(&selected).unwrap();
        setup(&exe, &root);
        fs::write(root.join(".gitignore"), "cache.tmp\n").unwrap();
        fs::write(root.join("outside.txt"), "outside original\n").unwrap();
        fs::write(selected.join("یادداشت.md"), "base\n").unwrap();
        fs::write(selected.join("deleted.txt"), "removed text\n").unwrap();
        let unchanged = selected.join("racy.md");
        fs::write(&unchanged, "same length fixture\n").unwrap();
        File::options()
            .write(true)
            .open(&unchanged)
            .unwrap()
            .set_times(
                fs::FileTimes::new()
                    .set_modified(std::time::SystemTime::now() + Duration::from_secs(60)),
            )
            .unwrap();
        git(&exe, &root, &["add", "--all"]);
        git(&exe, &root, &["commit", "--quiet", "-m", "fixture"]);

        fs::write(selected.join("یادداشت.md"), "staged\n").unwrap();
        git(&exe, &root, &["add", "--all"]);
        fs::write(selected.join("یادداشت.md"), "working <script>\n").unwrap();
        fs::write(root.join("outside.txt"), "outside new\n").unwrap();
        fs::remove_file(selected.join("deleted.txt")).unwrap();
        fs::write(selected.join("new.txt"), "new text\n").unwrap();
        fs::write(selected.join("cache.tmp"), "ignored data\n").unwrap();
        fs::write(selected.join(".env"), "FIXTURE_SECRET=private\n").unwrap();
        fs::write(
            selected.join("alias.json"),
            r#"{"OPENAI_API_KEY":"fixture"}"#,
        )
        .unwrap();
        fs::write(selected.join("binary.dat"), [0, 159, 146, 150]).unwrap();
        // A Git racy-index check can invoke a clean filter on a same-size entry.
        // The fixture detects accidental use of that path during review.
        fs::write(
            selected.join(".gitattributes"),
            "*.md filter=must-not-run\n",
        )
        .unwrap();
        git(
            &exe,
            &root,
            &[
                "config",
                "filter.must-not-run.clean",
                "printf called > filter-was-run; cat",
            ],
        );
        git(
            &exe,
            &root,
            &["config", "filter.must-not-run.required", "true"],
        );
        git(
            &exe,
            &root,
            &["config", "diff.external", "no-such-fixture-driver"],
        );

        let catalog = Catalog::new(temp.path());
        let project = catalog.add_folder(&selected).unwrap().project;
        let review = catalog.git_review(&project.id).unwrap();
        let index_before = fs::read(root.join(".git").join("index")).unwrap();
        let listed = review.changes().unwrap().changes;
        assert!(!listed
            .iter()
            .any(|entry| matches!(entry.path.as_str(), "outside.txt" | "cache.tmp" | "racy.md")));
        let get = |path: &str, area| {
            listed
                .iter()
                .find(|entry| entry.path == path && entry.area == area)
                .unwrap()
        };
        let working = review
            .preview(&get("یادداشت.md", Area::Working).id)
            .unwrap();
        assert!(
            matches!(working, ReviewPatch::Text {patch, ..} if patch.contains("-staged") && patch.contains("+working <script>"))
        );
        let staged = review.preview(&get("یادداشت.md", Area::Staged).id).unwrap();
        assert!(
            matches!(staged, ReviewPatch::Text {patch, ..} if patch.contains("-base") && patch.contains("+staged"))
        );
        assert!(
            matches!(review.preview(&get("deleted.txt", Area::Working).id).unwrap(), ReviewPatch::Text {patch, ..} if patch.contains("-removed text"))
        );
        assert!(
            matches!(review.preview(&get("new.txt", Area::Untracked).id).unwrap(), ReviewPatch::Text {patch, ..} if patch.contains("+new text"))
        );
        assert!(matches!(
            review.preview(&get(".env", Area::Untracked).id).unwrap(),
            ReviewPatch::Protected
        ));
        assert!(matches!(
            review
                .preview(&get("alias.json", Area::Untracked).id)
                .unwrap(),
            ReviewPatch::Protected
        ));
        assert!(matches!(
            review
                .preview(&get("binary.dat", Area::Untracked).id)
                .unwrap(),
            ReviewPatch::Unavailable
        ));
        assert_eq!(
            review.preview("../../outside.txt").unwrap_err(),
            GitReviewError::Stale
        );
        assert!(!root.join("filter-was-run").exists());
        assert_eq!(
            fs::read(root.join(".git").join("index")).unwrap(),
            index_before
        );
    }

    #[test]
    fn worktree_preview_supports_a_git_registered_checkout_and_rejects_an_unrelated_pointer() {
        let Some(exe) = find_git() else { return };
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("repo");
        let linked = temp.path().join("working copy");
        let impostor = temp.path().join("impostor");
        fs::create_dir(&root).unwrap();
        fs::create_dir(&impostor).unwrap();
        setup(&exe, &root);
        fs::write(root.join("seed"), "original\n").unwrap();
        git(&exe, &root, &["add", "--all"]);
        git(&exe, &root, &["commit", "--quiet", "-m", "fixture"]);
        git(
            &exe,
            &root,
            &[
                "worktree",
                "add",
                "--quiet",
                "-b",
                "fixture-link",
                linked.to_str().unwrap(),
            ],
        );
        fs::write(linked.join("seed"), "linked worktree\n").unwrap();
        fs::copy(linked.join(".git"), impostor.join(".git")).unwrap();

        let catalog = Catalog::new(temp.path());
        let linked = catalog.add_folder(&linked).unwrap().project;
        let unrelated = catalog.add_folder(&impostor).unwrap().project;
        let review = catalog.git_review(&linked.id).unwrap();
        let changes = review.changes().unwrap().changes;
        assert_eq!(changes.len(), 1);
        assert!(
            matches!(review.preview(&changes[0].id).unwrap(), ReviewPatch::Text {patch, ..} if patch.contains("+linked worktree"))
        );
        assert!(matches!(
            catalog.git_review(&unrelated.id),
            Err(GitReviewError::Worktree)
        ));
    }

    #[test]
    fn unsafe_paths_are_not_returned_for_preview() {
        for path in [
            "../secret",
            "a/.git/config",
            "/outside",
            "C:/outside",
            "ok/../../secret",
            "ok/file.txt:stream",
            "ok\u{202e}/name",
        ] {
            assert!(entry_path(path.as_bytes(), Path::new("")).is_none());
        }
        assert!(entry_path(b"project-other/file", Path::new("project")).is_none());
        assert_eq!(
            entry_path("پروژه/نام.txt".as_bytes(), Path::new("پروژه")).as_deref(),
            Some("پروژه/نام.txt")
        );
    }
}
