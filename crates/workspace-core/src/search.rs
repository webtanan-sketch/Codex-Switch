use crate::{
    draft::{credential_name, credential_text},
    git_review::{viewable_text, working_metadata, GitReview},
    project_folder, project_id, Catalog, WorkspaceError,
};
use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, Metadata},
    path::{Path, PathBuf},
    sync::OnceLock,
    time::{Duration, Instant, UNIX_EPOCH},
};

#[path = "search_files.rs"]
mod files;

const MAX_FILES: usize = 12_000;
const MAX_RESULTS: usize = 80;
const MAX_FILE_BYTES: usize = 256 * 1024;
const MAX_TOTAL_BYTES: usize = 32 * 1024 * 1024;
const MAX_LINES: usize = 6;
const LINE_CONTEXT: usize = 72;
const MAX_QUERY_CHARS: usize = 128;
const SCAN_TIME: Duration = Duration::from_secs(5);

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SearchError {
    #[error("The saved project is unavailable.")]
    Project(#[from] WorkspaceError),
    #[error("Choose a single-line search term and project-relative exclusions.")]
    Query,
    #[error("This folder contains private Studio data.")]
    Protected,
    #[error("The local project could not be read.")]
    Read,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchMode {
    Path,
    Text,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchQuery {
    pub term: String,
    pub mode: SearchMode,
    #[serde(default)]
    pub match_case: bool,
    #[serde(default)]
    pub exclude: Vec<String>,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
enum SourceKind {
    Tracked,
    Untracked,
    Local,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSearchResults {
    files: Vec<SearchHit>,
    inspected: usize,
    skipped: usize,
    limited: bool,
    git_inventory: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SearchHit {
    path: String,
    source: SourceKind,
    size: u64,
    modified_at: Option<u64>,
    sha256: Option<String>,
    lines: Vec<SearchLine>,
    more_lines: bool,
}

#[derive(Serialize)]
struct SearchLine {
    number: usize,
    excerpt: String,
}

struct Limits {
    started: Instant,
    inspected: usize,
    bytes: usize,
}

impl Limits {
    fn exhausted(&self) -> bool {
        self.started.elapsed() >= SCAN_TIME
            || self.inspected >= MAX_FILES
            || self.bytes >= MAX_TOTAL_BYTES
    }
}

impl Catalog {
    pub fn search_project(
        &self,
        id: &str,
        query: &SearchQuery,
    ) -> Result<ProjectSearchResults, SearchError> {
        let project = project_folder(&self.connect()?, &project_id(id)?)?;
        let app_data = self.root.parent().ok_or(SearchError::Read)?;
        let private = fs::canonicalize(app_data).map_err(|_| SearchError::Read)?;
        if project.starts_with(&private) {
            return Err(SearchError::Protected);
        }
        let term = query.term.trim();
        if term.is_empty()
            || term.chars().count() > MAX_QUERY_CHARS
            || term.chars().any(unsafe_display)
        {
            return Err(SearchError::Query);
        }
        let term = if query.mode == SearchMode::Path {
            term.replace('\\', "/")
        } else {
            term.to_owned()
        };
        let pattern = RegexBuilder::new(&regex::escape(&term))
            .case_insensitive(!query.match_case)
            .build()
            .map_err(|_| SearchError::Query)?;
        let exclusions = Exclusions::new(&project, private, &query.exclude)?;
        let mut results = ProjectSearchResults {
            files: Vec::new(),
            inspected: 0,
            skipped: 0,
            limited: false,
            git_inventory: false,
        };
        let mut limits = Limits {
            started: Instant::now(),
            inspected: 0,
            bytes: 0,
        };
        match GitReview::new(&project).and_then(|git| git.search_paths()) {
            Ok((paths, skipped)) => {
                results.git_inventory = true;
                results.limited = skipped;
                // Git inventory itself has its own output limit and deadline.
                limits.started = Instant::now();
                for (relative, tracked) in paths {
                    if limits.exhausted() || results.files.len() == MAX_RESULTS {
                        results.limited = true;
                        break;
                    }
                    if !exclusions.allows(Path::new(&relative)) {
                        continue;
                    }
                    let source = if tracked {
                        SourceKind::Tracked
                    } else {
                        SourceKind::Untracked
                    };
                    inspect(
                        &project,
                        &relative,
                        source,
                        query.mode,
                        &pattern,
                        &mut limits,
                        &mut results,
                    );
                }
            }
            Err(_) => {
                limits.started = Instant::now();
                files::walk(
                    &project,
                    &exclusions,
                    &mut limits,
                    &mut results,
                    &mut |path, limits, results| {
                        if let Some(relative) =
                            path.strip_prefix(&project).ok().and_then(Path::to_str)
                        {
                            inspect(
                                &project,
                                &relative.replace('\\', "/"),
                                SourceKind::Local,
                                query.mode,
                                &pattern,
                                limits,
                                results,
                            );
                        }
                    },
                )?;
            }
        }
        results.inspected = limits.inspected;
        Ok(results)
    }
}

fn inspect(
    project: &Path,
    relative: &str,
    source: SourceKind,
    mode: SearchMode,
    pattern: &Regex,
    limits: &mut Limits,
    results: &mut ProjectSearchResults,
) {
    limits.inspected += 1;
    if mode == SearchMode::Path && !pattern.is_match(relative) {
        return;
    }
    let path = project.join(relative);
    let Some(metadata) = working_metadata(project, relative).ok().flatten() else {
        results.skipped += 1;
        return;
    };
    if !metadata.is_file() || crate::is_link(&metadata) {
        return;
    }
    if metadata.len() > MAX_FILE_BYTES as u64 {
        results.skipped += 1;
        if mode == SearchMode::Path {
            if let Some((_, info)) = files::open_verified(&path) {
                results
                    .files
                    .push(hit(relative, source, &info, None, Vec::new(), false));
            }
        }
        return;
    }
    let remaining = MAX_TOTAL_BYTES.saturating_sub(limits.bytes);
    if metadata.len() > remaining as u64 {
        results.limited = true;
        limits.bytes = MAX_TOTAL_BYTES;
        return;
    }
    let Some((bytes, metadata)) = files::read_verified(&path, remaining.min(MAX_FILE_BYTES)) else {
        results.skipped += 1;
        return;
    };
    limits.bytes += bytes.len();
    let text = viewable_text(&bytes);
    if text.is_some_and(|text| credential_text(text) || contains_credentials(text)) {
        results.skipped += 1;
        return;
    }
    let hash = || format!("{:x}", Sha256::digest(bytes.as_slice()));
    if mode == SearchMode::Path {
        results.files.push(hit(
            relative,
            source,
            &metadata,
            Some(hash()),
            Vec::new(),
            false,
        ));
        return;
    }
    let Some(text) = text else {
        results.skipped += 1;
        return;
    };
    let mut matched = text.lines().enumerate().filter_map(|(number, line)| {
        pattern.find(line).map(|location| SearchLine {
            number: number + 1,
            excerpt: excerpt(line, location.start(), location.end()),
        })
    });
    let lines: Vec<_> = matched.by_ref().take(MAX_LINES).collect();
    if !lines.is_empty() {
        results.files.push(hit(
            relative,
            source,
            &metadata,
            Some(hash()),
            lines,
            matched.next().is_some(),
        ));
    }
}

fn hit(
    path: &str,
    source: SourceKind,
    info: &Metadata,
    sha256: Option<String>,
    lines: Vec<SearchLine>,
    more_lines: bool,
) -> SearchHit {
    SearchHit {
        path: path.to_owned(),
        source,
        size: info.len(),
        modified_at: info
            .modified()
            .ok()
            .and_then(|stamp| stamp.duration_since(UNIX_EPOCH).ok())
            .map(|age| age.as_secs()),
        sha256,
        lines,
        more_lines,
    }
}

fn excerpt(line: &str, start: usize, end: usize) -> String {
    let left = line[..start]
        .char_indices()
        .rev()
        .nth(LINE_CONTEXT - 1)
        .map_or(0, |(at, _)| at);
    let right = line[end..]
        .char_indices()
        .nth(LINE_CONTEXT)
        .map_or(line.len(), |(at, _)| end + at);
    let mut visible = String::new();
    if left > 0 {
        visible.push('…');
    }
    visible.extend(line[left..right].chars().map(|ch| {
        if ch != '\t' && unsafe_display(ch) {
            '�'
        } else {
            ch
        }
    }));
    if right < line.len() {
        visible.push('…');
    }
    visible
}

fn unsafe_display(ch: char) -> bool {
    ch.is_control()
        || matches!(ch,
        '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

fn contains_credentials(text: &str) -> bool {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| Regex::new(
        r#"(?ix)
        \b(?:bearer|basic)\s+[a-z0-9._+/=-]{12,}
        | \b(?:sk-[a-z0-9_-]{12,}|gh[pousr]_[a-z0-9_-]{12,}|github_pat_[a-z0-9_-]{12,}|AKIA[A-Z0-9]{16})
        | \beyJ[a-z0-9_-]{5,}\.[a-z0-9_-]{8,}\.[a-z0-9_-]{8,}
        | \b(?:api[-_]?key|access[-_]?token|refresh[-_]?token|password|sms[-_]?key)["']?\s*[:=]\s*["'][^\r\n"']+["']
        "#,
    ).expect("static project secret pattern")).is_match(text)
}

struct Exclusions {
    prefixes: Vec<String>,
}

impl Exclusions {
    fn new(project: &Path, private: PathBuf, exclude: &[String]) -> Result<Self, SearchError> {
        if exclude.len() > 16 {
            return Err(SearchError::Query);
        }
        let mut prefixes = Vec::new();
        if let Some(relative) = private.strip_prefix(project).ok().and_then(Path::to_str) {
            prefixes.push(fold_path(&relative.replace('\\', "/")));
        }
        for prefix in exclude {
            let prefix = prefix.trim().replace('\\', "/");
            let prefix = prefix.trim_end_matches('/');
            if !relative_syntax(Path::new(prefix)) {
                return Err(SearchError::Query);
            }
            prefixes.push(fold_path(prefix));
        }
        Ok(Self { prefixes })
    }

    fn allows(&self, path: &Path) -> bool {
        if !relative_syntax(path)
            || path
                .to_str()
                .is_none_or(|text| text.split(['/', '\\']).any(protected_component))
        {
            return false;
        }
        let name = fold_path(&path.to_string_lossy().replace('\\', "/"));
        !self.prefixes.iter().any(|prefix| {
            name == *prefix
                || name
                    .strip_prefix(prefix)
                    .is_some_and(|rest| rest.starts_with('/'))
        })
    }
}

fn fold_path(path: &str) -> String {
    if cfg!(windows) {
        path.to_lowercase()
    } else {
        path.to_owned()
    }
}

fn relative_syntax(path: &Path) -> bool {
    path.to_str().is_some_and(|text| {
        !text.is_empty()
            && text.len() <= 1024
            && text.split(['/', '\\']).all(|name| {
                !name.is_empty()
                    && !name.ends_with(['.', ' '])
                    && !name.contains(['~', ':', '<', '>', '|', '?', '*', '"'])
                    && !name.chars().any(unsafe_display)
            })
            && !path.is_absolute()
    })
}

fn protected_component(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        ".git"
            | ".codex"
            | ".ssh"
            | ".gnupg"
            | ".aws"
            | ".azure"
            | ".kube"
            | ".netrc"
            | ".npmrc"
            | ".pypirc"
            | ".git-credentials"
            | ".envrc"
            | "secrets.json"
            | "node_modules"
            | "vendor"
            | "target"
            | "dist"
            | "build"
            | "out"
            | ".cache"
            | "__pycache__"
            | ".venv"
            | ".next"
            | ".nuxt"
            | "coverage"
            | ".pytest_cache"
    ) || credential_name(name)
        || contains_credentials(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(term: &str, mode: SearchMode) -> SearchQuery {
        SearchQuery {
            term: term.to_owned(),
            mode,
            match_case: false,
            exclude: vec!["omitted/".to_owned()],
        }
    }

    #[test]
    fn local_search_is_literal_fresh_and_confined_to_safe_utf8_files() {
        let temp = tempfile::tempdir().unwrap();
        let workspace = temp.path().join("پروژهٔ محلی");
        let private = workspace.join("studio-private");
        for folder in ["src", "ignored", "target", "omitted", "studio-private"] {
            fs::create_dir_all(workspace.join(folder)).unwrap();
        }
        fs::write(workspace.join(".gitignore"), "ignored/\n*.temp\n").unwrap();
        fs::write(workspace.join("src/.gitignore"), "*.bak\n!show.bak\n").unwrap();
        let text = format!("unmatched\n{} NEEDLE [file] for testing\n", "ف".repeat(220));
        fs::write(workspace.join("src/آزمون.md"), &text).unwrap();
        fs::write(
            workspace.join("src/show.bak"),
            "needle [file] in an included file",
        )
        .unwrap();
        for path in [
            "src/hide.bak",
            "ignored/hidden.txt",
            "target/generated.txt",
            "omitted/deny.md",
            "studio-private/cache.txt",
            "root.temp",
            ".env.local",
        ] {
            fs::write(
                workspace.join(path),
                "needle [file] but not authorized for search",
            )
            .unwrap();
        }
        fs::write(workspace.join("numeric.txt"), b"\0needle [file]\0").unwrap();
        fs::write(
            workspace.join("mask.txt"),
            concat!(
                "needle [file]\nAuthorization: ",
                "Bearer ",
                "fixtureOnlyToken123"
            ),
        )
        .unwrap();
        let outside = temp.path().join("outside.txt");
        fs::write(&outside, "needle [file] outside project").unwrap();
        fs::hard_link(&outside, workspace.join("hardlink.txt")).unwrap();
        let catalog = Catalog::new(&private);
        let project = catalog.add_folder(&workspace).unwrap().project;
        let result = catalog
            .search_project(&project.id, &query("needle [file]", SearchMode::Text))
            .unwrap();
        assert!(!result.git_inventory);
        assert!(!result.limited);
        let actual: Vec<_> = result.files.iter().map(|file| file.path.as_str()).collect();
        assert_eq!(actual, ["src/show.bak", "src/آزمون.md"]);
        let persian = &result.files[1];
        assert_eq!(
            persian.sha256.as_deref(),
            Some(&format!("{:x}", Sha256::digest(text.as_bytes()))[..])
        );
        assert_eq!(persian.lines[0].number, 2);
        assert!(persian.lines[0].excerpt.starts_with('…'));
        assert!(persian.lines[0].excerpt.contains("NEEDLE [file]"));
        assert!(!serde_json::to_string(&result)
            .unwrap()
            .contains(&private.display().to_string()));
        fs::write(workspace.join("src/آزمون.md"), "different content").unwrap();
        let after = catalog
            .search_project(&project.id, &query("آزمون", SearchMode::Path))
            .unwrap();
        assert_eq!(after.files.len(), 1);
        assert_ne!(after.files[0].sha256, persian.sha256);
        assert!(after.files[0].lines.is_empty());
        let mut denied = query("needle", SearchMode::Text);
        denied.exclude = vec!["../outside".to_owned()];
        assert!(matches!(
            catalog.search_project(&project.id, &denied),
            Err(SearchError::Query)
        ));
        let private_project = catalog.add_folder(&private).unwrap().project;
        assert!(matches!(
            catalog.search_project(&private_project.id, &query("needle", SearchMode::Text)),
            Err(SearchError::Protected)
        ));
    }
}
