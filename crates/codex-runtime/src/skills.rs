use crate::{
    app_server_command,
    approval::{linked, native_path, single_link},
    command_output::sensitive,
    initialize, run_server, same_project, scoped_home,
    transport::Transport,
    ProbeError, TIMEOUT,
};
use serde::{de::IgnoredAny, Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
    time::UNIX_EPOCH,
};

const MAX_LISTED_SKILLS: usize = 96;
const MAX_SELECTED_SKILLS: usize = 4;
const MAX_SKILL_BYTES: u64 = 256 * 1024;
const MAX_DESCRIPTION_CHARS: usize = 360;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSkills {
    pub skills: Vec<SkillSummary>,
    pub skipped: usize,
    pub discovery_errors: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillSummary {
    id: String,
    name: String,
    description: String,
    source: SkillSource,
    external: bool,
    enabled: bool,
    available: bool,
    dependencies: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Debug)]
#[serde(rename_all = "lowercase")]
enum SkillSource {
    Repo,
    User,
    System,
    Admin,
    #[serde(other)]
    Unknown,
}

impl SkillSource {
    fn key(self) -> &'static str {
        match self {
            Self::Repo => "repo",
            Self::User => "user",
            Self::System => "system",
            Self::Admin => "admin",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct SkillOptions<'a> {
    pub ids: &'a [String],
    pub share_external: bool,
}

impl SkillOptions<'_> {
    pub(crate) fn validate(&self) -> Result<(), ProbeError> {
        if self.ids.len() > MAX_SELECTED_SKILLS
            || self.ids.iter().enumerate().any(|(index, id)| {
                id.len() != 64
                    || !id.bytes().all(|c| c.is_ascii_hexdigit())
                    || self.ids[..index].contains(id)
            })
        {
            return Err(ProbeError::SkillUnavailable);
        }
        Ok(())
    }
}

#[derive(Deserialize)]
struct SkillsResponse {
    data: Vec<SkillsEntry>,
}

#[derive(Deserialize)]
struct SkillsEntry {
    cwd: PathBuf,
    skills: Vec<NativeSkill>,
    errors: Vec<IgnoredAny>,
}

#[derive(Deserialize)]
struct NativeSkill {
    name: String,
    description: String,
    #[serde(rename = "shortDescription")]
    short_description: Option<String>,
    interface: Option<NativeInterface>,
    path: PathBuf,
    enabled: bool,
    scope: SkillSource,
    dependencies: Option<NativeDependencies>,
}

#[derive(Deserialize)]
struct NativeDependencies {
    tools: Vec<IgnoredAny>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NativeInterface {
    short_description: Option<String>,
}

struct DiscoveredSkill {
    summary: SkillSummary,
    path: PathBuf,
}

pub fn list_project_skills(
    executable: &Path,
    home: &Path,
    project: &Path,
) -> Result<ProjectSkills, ProbeError> {
    let home = scoped_home(home, project)?;
    let mut command = app_server_command(executable, &home, "cli_auth_credentials_store=\"file\"")?;
    command.args(["-c", "features.hooks=false"]);
    run_server(command, |transport| {
        initialize(transport, &home)?;
        read_project_skills_on_transport(transport, &home, project)
    })
}

pub(super) fn read_project_skills_on_transport(
    transport: &mut Transport<impl Write>,
    home: &Path,
    project: &Path,
) -> Result<ProjectSkills, ProbeError> {
    let (skills, skipped, discovery_errors) = discover(transport, home, project)?;
    Ok(ProjectSkills {
        skills: skills.into_iter().map(|skill| skill.summary).collect(),
        skipped,
        discovery_errors,
    })
}

pub(super) struct SelectedSkills {
    pub(super) names: Vec<String>,
    pub(super) inputs: Vec<Value>,
}

pub(super) fn select(
    transport: &mut Transport<impl Write>,
    home: &Path,
    project: &Path,
    options: SkillOptions<'_>,
) -> Result<SelectedSkills, ProbeError> {
    let mut result = SelectedSkills {
        names: Vec::new(),
        inputs: Vec::new(),
    };
    if options.ids.is_empty() {
        return Ok(result);
    }
    let (available, _, _) = discover(transport, home, project)?;
    for id in options.ids {
        let skill = available
            .iter()
            .find(|skill| skill.summary.id == *id)
            .filter(|skill| skill.summary.available && skill.summary.enabled)
            .ok_or(ProbeError::SkillUnavailable)?;
        if skill.summary.external && !options.share_external {
            return Err(ProbeError::SkillConsent);
        }
        let name = &skill.summary.name;
        if result.names.contains(name) {
            return Err(ProbeError::SkillUnavailable);
        }
        result.names.push(name.clone());
        result
            .inputs
            .push(json!({"type":"skill", "name":name, "path":skill.path}));
    }
    Ok(result)
}

fn discover(
    transport: &mut Transport<impl Write>,
    home: &Path,
    project: &Path,
) -> Result<(Vec<DiscoveredSkill>, usize, usize), ProbeError> {
    let response: SkillsResponse = transport.request(
        "skills/list",
        json!({"cwds":[project], "forceReload":true}),
        TIMEOUT,
    )?;
    let [entry] = response.data.as_slice() else {
        return Err(ProbeError::Scope);
    };
    if !same_project(&entry.cwd, project) {
        return Err(ProbeError::Scope);
    }
    let project = fs::canonicalize(project).map_err(|_| ProbeError::Scope)?;
    let mut skills = Vec::new();
    for native in &entry.skills {
        if skills.len() == MAX_LISTED_SKILLS {
            break;
        }
        let Some(skill) = summarize(native, home, &project) else {
            continue;
        };
        if skills
            .iter()
            .all(|listed: &DiscoveredSkill| listed.summary.id != skill.summary.id)
        {
            skills.push(skill);
        }
    }
    let skipped = entry.skills.len() - skills.len();
    Ok((skills, skipped, entry.errors.len()))
}

fn summarize(native: &NativeSkill, home: &Path, project: &Path) -> Option<DiscoveredSkill> {
    if native.name.is_empty()
        || native.name.len() > 64
        || !native.name.as_bytes()[0].is_ascii_alphanumeric()
        || !native
            .name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        || !native.path.is_absolute()
        || native.path.to_str()?.len() > 2048
        || sensitive(&native.name)
    {
        return None;
    }
    let reported = native_path(native.path.to_str()?);
    if reported
        .components()
        .any(|part| part == Component::ParentDir)
        || (!reported.starts_with(native_path(project.to_str()?))
            && !reported.starts_with(native_path(home.to_str()?)))
    {
        return None;
    }
    let (path, size, stamp) = verified_file(&native.path)?;
    let mut id = Sha256::new();
    for part in [
        home.to_str()?,
        project.to_str()?,
        native.scope.key(),
        &native.name,
        path.to_str()?,
    ] {
        id.update(part.as_bytes());
        id.update([0]);
    }
    id.update(size.to_le_bytes());
    id.update(stamp.to_le_bytes());
    let description = native
        .interface
        .as_ref()
        .and_then(|interface| interface.short_description.as_deref())
        .or(native.short_description.as_deref())
        .filter(|text| !text.trim().is_empty())
        .unwrap_or(&native.description)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let description: String = description.chars().filter(|c| !c.is_control()
        && !matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        .collect();
    let description = if sensitive(&description) {
        String::new()
    } else {
        description.chars().take(MAX_DESCRIPTION_CHARS).collect()
    };
    Some(DiscoveredSkill {
        summary: SkillSummary {
            id: format!("{:x}", id.finalize()),
            name: native.name.clone(),
            description,
            source: native.scope,
            external: !path.starts_with(project),
            enabled: native.enabled,
            available: native.scope != SkillSource::Unknown,
            dependencies: native
                .dependencies
                .as_ref()
                .map_or(0, |info| info.tools.len()),
        },
        // Keep the App Server's path encoding for matching native skill references.
        path: native.path.clone(),
    })
}

fn verified_file(path: &Path) -> Option<(PathBuf, u64, u128)> {
    if !path.file_name()?.to_str()?.eq_ignore_ascii_case("SKILL.md") {
        return None;
    }
    let canonical = fs::canonicalize(path).ok()?;
    let info = fs::symlink_metadata(path).ok()?;
    if !same_project(&canonical, path)
        || !info.is_file()
        || linked(&info)
        || !single_link(path, &info)
        || info.len() == 0
        || info.len() > MAX_SKILL_BYTES
    {
        return None;
    }
    let modified = info
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_nanos();
    Some((canonical, info.len(), modified))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::Frame;
    use std::sync::mpsc;

    fn skill(path: &Path, scope: &str, enabled: bool) -> Value {
        json!({"name":"fixture","description":"Optional metadata","path":path,"scope":scope,"enabled":enabled,
            "dependencies":{"tools":[{"url":"private fixture"}]}})
    }

    fn selection_fixture(cwd: &Path, skills: &[Value]) -> Transport<Vec<u8>> {
        let (sender, receiver) = mpsc::channel();
        sender
            .send(Ok(Frame::Result(
                1,
                json!({"data":[{"cwd":cwd,"skills":skills,"errors":[]}]}),
            )))
            .unwrap();
        Transport::new(Vec::new(), receiver)
    }

    fn directory(root: &Path, name: &str) -> PathBuf {
        let root = root.join(name);
        fs::create_dir(&root).unwrap();
        root.canonicalize().unwrap()
    }

    #[test]
    fn hides_foreign_paths_and_rejects_mismatched_response_scope() {
        let temp = tempfile::tempdir().unwrap();
        let project = directory(temp.path(), "project");
        let home = directory(temp.path(), "home");
        let other = directory(temp.path(), "other");
        let local = project.join("SKILL.md");
        let outside = other.join("SKILL.md");
        fs::write(&local, "scoped content").unwrap();
        fs::write(&outside, "unrelated content").unwrap();
        let entries = [skill(&local, "repo", true), skill(&outside, "user", true)];
        let mut transport = selection_fixture(&project, &entries);
        let (found, skipped, errors) = discover(&mut transport, &home, &project).unwrap();
        assert_eq!((found.len(), skipped, errors), (1, 1, 0));
        let metadata = serde_json::to_value(&found[0].summary).unwrap();
        assert!(metadata.get("path").is_none());
        assert_eq!(metadata["dependencies"], 1);
        assert_eq!(metadata["external"], false);
        let mut wrong_scope = selection_fixture(&other, &entries);
        assert!(matches!(
            discover(&mut wrong_scope, &home, &project),
            Err(ProbeError::Scope)
        ));
    }

    #[test]
    fn revalidates_native_selection_and_requires_explicit_external_consent() {
        let temp = tempfile::tempdir().unwrap();
        let project = directory(temp.path(), "project");
        let home = directory(temp.path(), "home");
        let path = home.join("SKILL.md");
        fs::write(&path, "isolated home file").unwrap();
        let entries = [skill(&path, "user", true)];
        let mut list = selection_fixture(&project, &entries);
        let (found, _, _) = discover(&mut list, &home, &project).unwrap();
        assert!(found[0].summary.external);
        let ids = [found[0].summary.id.clone()];
        let mut transport = selection_fixture(&project, &entries);
        let denied = SkillOptions {
            ids: &ids,
            share_external: false,
        };
        assert!(matches!(
            select(&mut transport, &home, &project, denied),
            Err(ProbeError::SkillConsent)
        ));
        let consented = SkillOptions {
            ids: &ids,
            share_external: true,
        };
        let mut transport = selection_fixture(&project, &entries);
        let selected = select(&mut transport, &home, &project, consented).unwrap();
        assert_eq!(selected.names, ["fixture"]);
        assert_eq!(
            selected.inputs,
            [json!({"type":"skill","name":"fixture","path":path})]
        );

        let mut disabled = selection_fixture(&project, &[skill(&path, "user", false)]);
        assert!(matches!(
            select(&mut disabled, &home, &project, consented),
            Err(ProbeError::SkillUnavailable)
        ));
        fs::write(&path, "replacement with a different length").unwrap();
        let mut changed = selection_fixture(&project, &entries);
        assert!(matches!(
            select(&mut changed, &home, &project, consented),
            Err(ProbeError::SkillUnavailable)
        ));
    }

    #[test]
    fn identifiers_cannot_encode_renderer_paths_or_duplicate_selections() {
        for ids in [
            vec!["C:/foreign/SKILL.md".to_owned()],
            vec!["a".repeat(64); 2],
            vec!["f".repeat(64); 5],
        ] {
            assert_eq!(
                SkillOptions {
                    ids: &ids,
                    share_external: true
                }
                .validate(),
                Err(ProbeError::SkillUnavailable)
            );
        }
    }
}
