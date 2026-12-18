use crate::{
    app_server_command,
    approval::{linked, single_link},
    command_output::sensitive,
    history::valid_id,
    initialize, run_server, same_project, scoped_home,
    transport::Transport,
    ProbeError, TIMEOUT,
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

const MAX_ROWS: usize = 32;
pub(super) const MCP_STARTUP_LIMIT: usize = 32;
const MAX_RULE_ENTRIES: usize = 256;
const MAX_FALLBACKS: usize = 16;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigurationReport {
    model: Option<String>,
    provider: Option<String>,
    configured_sandbox: Option<&'static str>,
    configured_approval: Option<&'static str>,
    hooks_enabled: Option<bool>,
    layers: Inventory<ConfigLayer>,
    mcp: Inventory<ConfiguredMcp>,
    requirements: Inspection<Requirements>,
    hooks: Inspection<HookCounts>,
    windows_sandbox: Inspection<WindowsSandbox>,
    sources: [LocalSources; 2],
}

#[derive(Debug, Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
enum Inspection<T> {
    Ready { value: T },
    Unsupported,
    Unavailable,
}

#[derive(Debug, Serialize)]
struct Inventory<T> {
    items: Vec<T>,
    limited: bool,
}

impl<T> Inventory<T> {
    fn bounded(rows: impl Iterator<Item = T>) -> Self {
        let mut items: Vec<T> = rows.take(MAX_ROWS + 1).collect();
        let limited = items.len() > MAX_ROWS;
        items.truncate(MAX_ROWS);
        Self { items, limited }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
enum ConfigSource {
    PackagedDefaults,
    Mdm,
    System,
    EnterpriseManaged,
    User,
    Project,
    SessionFlags,
    LegacyManagedConfigTomlFromFile,
    LegacyManagedConfigTomlFromMdm,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Serialize)]
struct ConfigLayer {
    source: ConfigSource,
    active: bool,
}

#[derive(Debug, Serialize)]
struct ConfiguredMcp {
    name: String,
    enabled: bool,
    required: bool,
    transport: &'static str,
    source: Option<ConfigSource>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Requirements {
    managed: bool,
    sandbox_modes: Option<Vec<&'static str>>,
    approval_policies: Option<Vec<&'static str>>,
    allow_local: Option<bool>,
}

#[derive(Debug, Serialize)]
struct HookCounts {
    enabled: usize,
    disabled: usize,
    errors: usize,
    warnings: usize,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
enum WindowsSandbox {
    Ready,
    NotConfigured,
    UpdateRequired,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Serialize)]
struct LocalSources {
    scope: &'static str,
    instructions: Option<String>,
    rules: Inventory<String>,
    readable: bool,
}

#[derive(Deserialize)]
struct NativeConfig {
    config: Value,
    origins: serde_json::Map<String, Value>,
    layers: Option<Vec<NativeLayer>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NativeLayer {
    name: NativeSource,
    disabled_reason: Option<serde::de::IgnoredAny>,
}

#[derive(Deserialize)]
struct NativeSource {
    #[serde(rename = "type")]
    kind: ConfigSource,
}

#[derive(Deserialize)]
struct NativeRequirements {
    requirements: Option<Value>,
}

#[derive(Deserialize)]
struct NativeSandbox {
    status: WindowsSandbox,
}

#[derive(Deserialize)]
struct NativeHooks {
    data: Vec<HookEntry>,
}

#[derive(Deserialize)]
struct HookEntry {
    cwd: std::path::PathBuf,
    hooks: Vec<Hook>,
    errors: Vec<serde::de::IgnoredAny>,
    warnings: Vec<serde::de::IgnoredAny>,
}

#[derive(Deserialize)]
struct Hook {
    enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpStartup {
    pub name: String,
    pub environment_id: Option<String>,
    pub state: McpStartupState,
    pub reauthentication_required: bool,
}

impl McpStartup {
    pub fn same_registration(&self, other: &Self) -> bool {
        self.name == other.name && self.environment_id == other.environment_id
    }

    pub fn record(self, updates: &mut Vec<Self>) {
        if let Some(previous) = updates
            .iter_mut()
            .find(|update| update.same_registration(&self))
        {
            *previous = self;
        } else if updates.len() < MCP_STARTUP_LIMIT {
            updates.push(self);
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum McpStartupState {
    Starting,
    Ready,
    Failed,
    Cancelled,
}

pub(super) fn mcp_startup(params: &Value) -> Option<(&str, McpStartup)> {
    let thread = params["threadId"].as_str().filter(|id| valid_id(id))?;
    let environment_id = match &params["environmentId"] {
        Value::Null => None,
        Value::String(id) => Some(safe_id(id)?.to_owned()),
        _ => return None,
    };
    let name = safe_id(params["name"].as_str()?)?.to_owned();
    let state: McpStartupState = serde_json::from_value(params["status"].clone()).ok()?;
    Some((
        thread,
        McpStartup {
            name,
            environment_id,
            state,
            reauthentication_required: state == McpStartupState::Failed
                && params["failureReason"] == "reauthenticationRequired",
        },
    ))
}

pub fn inspect_project_configuration(
    executable: &Path,
    home: &Path,
    project: &Path,
) -> Result<ConfigurationReport, ProbeError> {
    let home = scoped_home(home, project)?;
    let mut command = app_server_command(executable, &home, "cli_auth_credentials_store=\"file\"")?;
    command.args(["-c", "features.hooks=false"]);
    run_server(command, |transport| {
        initialize(transport, &home)?;
        inspect(transport, &home, project)
    })
}

pub(super) fn inspect(
    transport: &mut Transport<impl Write>,
    home: &Path,
    project: &Path,
) -> Result<ConfigurationReport, ProbeError> {
    let native: NativeConfig = transport.request(
        "config/read",
        json!({"cwd":project, "includeLayers":true}),
        TIMEOUT,
    )?;
    if !native.config.is_object() {
        return Err(ProbeError::Protocol);
    }
    let requirements =
        optional::<NativeRequirements>(transport, "configRequirements/read", Value::Null)?
            .map(requirements);
    let hooks = optional::<NativeHooks>(transport, "hooks/list", json!({"cwds":[project]}))?
        .try_map(|response| hook_counts(response, project))?;
    let windows_sandbox = if cfg!(windows) {
        optional::<NativeSandbox>(transport, "windowsSandbox/readiness", Value::Null)?
            .map(|response| response.status)
    } else {
        Inspection::Unsupported
    };
    let config = &native.config;
    let fallback = config["project_doc_fallback_filenames"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|name| safe_filename(name))
        .take(MAX_FALLBACKS);
    let sources = [
        local_sources("studio", home, &home.join("rules"), std::iter::empty()),
        local_sources(
            "project",
            project,
            &project.join(".codex").join("rules"),
            fallback,
        ),
    ];
    Ok(ConfigurationReport {
        model: config["model"]
            .as_str()
            .and_then(safe_id)
            .map(str::to_owned),
        provider: config["model_provider"]
            .as_str()
            .and_then(safe_id)
            .map(str::to_owned),
        configured_sandbox: sandbox(&config["sandbox_mode"]),
        configured_approval: approval(&config["approval_policy"]),
        hooks_enabled: config["features"]["hooks"].as_bool(),
        layers: Inventory::bounded(native.layers.unwrap_or_default().into_iter().map(|layer| {
            ConfigLayer {
                source: layer.name.kind,
                active: layer.disabled_reason.is_none(),
            }
        })),
        mcp: Inventory::bounded(
            config["mcp_servers"]
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(|(name, server)| configured_mcp(name, server, &native.origins)),
        ),
        requirements,
        hooks,
        windows_sandbox,
        sources,
    })
}

fn optional<T: DeserializeOwned>(
    transport: &mut Transport<impl Write>,
    method: &str,
    params: Value,
) -> Result<Inspection<T>, ProbeError> {
    match transport.request(method, params, TIMEOUT) {
        Ok(value) => Ok(Inspection::Ready { value }),
        Err(ProbeError::Unsupported) => Ok(Inspection::Unsupported),
        Err(ProbeError::Rejected) => Ok(Inspection::Unavailable),
        Err(error) => Err(error),
    }
}

impl<T> Inspection<T> {
    fn map<U>(self, read: impl FnOnce(T) -> U) -> Inspection<U> {
        match self {
            Self::Ready { value } => Inspection::Ready { value: read(value) },
            Self::Unsupported => Inspection::Unsupported,
            Self::Unavailable => Inspection::Unavailable,
        }
    }

    fn try_map<U>(
        self,
        read: impl FnOnce(T) -> Result<U, ProbeError>,
    ) -> Result<Inspection<U>, ProbeError> {
        match self {
            Self::Ready { value } => Ok(Inspection::Ready {
                value: read(value)?,
            }),
            Self::Unsupported => Ok(Inspection::Unsupported),
            Self::Unavailable => Ok(Inspection::Unavailable),
        }
    }
}

fn configured_mcp(
    name: &str,
    server: &Value,
    origins: &serde_json::Map<String, Value>,
) -> Option<ConfiguredMcp> {
    let name = safe_id(name)?;
    if !server.is_object() {
        return None;
    }
    let (transport, origin_key) = match (server["command"].is_string(), server["url"].is_string()) {
        (true, false) => ("stdio", "command"),
        (false, true) => ("http", "url"),
        _ => ("unknown", "enabled"),
    };
    let origin = origins
        .get(&format!("mcp_servers.{name}.{origin_key}"))
        .or_else(|| origins.get(&format!("mcp_servers.{name}")))
        .or_else(|| origins.get("mcp_servers"));
    let source = origin
        .and_then(|value| serde_json::from_value::<NativeSource>(value["name"].clone()).ok())
        .map(|source| source.kind);
    Some(ConfiguredMcp {
        name: name.to_owned(),
        enabled: server["enabled"].as_bool().unwrap_or(true),
        required: server["required"].as_bool().unwrap_or(false),
        transport,
        source,
    })
}

fn requirements(response: NativeRequirements) -> Requirements {
    let managed = response.requirements.is_some();
    let requirements = response.requirements.unwrap_or(Value::Null);
    Requirements {
        managed,
        sandbox_modes: policy_list(&requirements["allowedSandboxModes"], sandbox),
        approval_policies: policy_list(&requirements["allowedApprovalPolicies"], approval),
        allow_local: requirements["allowLocal"].as_bool(),
    }
}

fn policy_list(
    value: &Value,
    parse: fn(&Value) -> Option<&'static str>,
) -> Option<Vec<&'static str>> {
    // An empty array from the server means no value is allowed. Unknown newer
    // policy encodings must not be mistaken for that precise policy.
    value.as_array()?.iter().map(parse).collect()
}

fn sandbox(value: &Value) -> Option<&'static str> {
    match value.as_str()? {
        "read-only" => Some("read-only"),
        "workspace-write" => Some("workspace-write"),
        "danger-full-access" => Some("danger-full-access"),
        _ => None,
    }
}

fn approval(value: &Value) -> Option<&'static str> {
    match value.as_str() {
        Some("never") => Some("never"),
        Some("on-request") => Some("on-request"),
        Some("untrusted") => Some("untrusted"),
        Some("on-failure") => Some("on-failure"),
        _ if value["granular"].is_object() => Some("granular"),
        _ => None,
    }
}

fn hook_counts(response: NativeHooks, project: &Path) -> Result<HookCounts, ProbeError> {
    let [entry] = response.data.as_slice() else {
        return Err(ProbeError::Scope);
    };
    if !same_project(&entry.cwd, project) {
        return Err(ProbeError::Scope);
    }
    let enabled = entry.hooks.iter().filter(|hook| hook.enabled).count();
    Ok(HookCounts {
        enabled,
        disabled: entry.hooks.len() - enabled,
        errors: entry.errors.len(),
        warnings: entry.warnings.len(),
    })
}

fn local_sources<'a>(
    scope: &'static str,
    root: &Path,
    rules_folder: &Path,
    fallback: impl Iterator<Item = &'a str>,
) -> LocalSources {
    let instructions = ["AGENTS.override.md", "AGENTS.md"]
        .into_iter()
        .chain(fallback)
        .find(|name| metadata(&root.join(name)).is_ok_and(|info| info.is_file() && info.len() > 0))
        .map(str::to_owned);
    let (rules, readable) = match rule_files(rules_folder) {
        Ok(rules) => (rules, true),
        Err(_) => (
            Inventory {
                items: Vec::new(),
                limited: false,
            },
            false,
        ),
    };
    LocalSources {
        scope,
        instructions,
        rules,
        readable,
    }
}

fn rule_files(folder: &Path) -> io::Result<Inventory<String>> {
    match metadata(folder) {
        Ok(info) if info.is_dir() => (),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(Inventory {
                items: Vec::new(),
                limited: false,
            })
        }
        Err(error) => return Err(error),
        Ok(_) => return Err(io::Error::other("expected a local rules directory")),
    }
    let mut entries = fs::read_dir(folder)?;
    let mut items = Vec::new();
    for entry in entries.by_ref().take(MAX_RULE_ENTRIES) {
        let entry = entry?;
        let name = entry.file_name();
        if let Some(name) = name
            .to_str()
            .filter(|name| name.ends_with(".rules") && safe_filename(name))
        {
            if metadata(&entry.path()).is_ok_and(|info| info.is_file()) {
                items.push(name.to_owned());
            }
        }
    }
    let limited = items.len() > MAX_ROWS || entries.next().is_some();
    items.sort();
    items.truncate(MAX_ROWS);
    Ok(Inventory { items, limited })
}

fn metadata(path: &Path) -> io::Result<fs::Metadata> {
    let info = fs::symlink_metadata(path)?;
    if linked(&info)
        || !same_project(&fs::canonicalize(path)?, path)
        || (info.is_file() && !single_link(path, &info))
    {
        return Err(io::Error::other("expected an ordinary local path"));
    }
    Ok(info)
}

fn safe_filename(name: &str) -> bool {
    // Accept a single literal filename under the approved directory.
    !name.is_empty()
        && name.len() <= 128
        && !name.ends_with(['.', ' '])
        && !name.contains(['\\', '/', ':', '~', '*', '?', '<', '>', '|', '"'])
        && !name.chars().any(|c| {
            c.is_control()
                || matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}'
            | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        && !sensitive(name)
}

fn safe_id(name: &str) -> Option<&str> {
    (!name.is_empty()
        && name.len() <= 96
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.'))
        && !sensitive(name))
    .then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_unrecognized_policies_and_ignores_outside_file_aliases() {
        assert_eq!(policy_list(&json!([]), approval), Some(Vec::new()));
        assert_eq!(
            policy_list(&json!(["never", {"future": {}}]), approval),
            None
        );
        assert_eq!(
            policy_list(&json!(["read-only", "workspace-write"]), sandbox),
            Some(vec!["read-only", "workspace-write"])
        );

        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let project = root.join("project");
        let folder = project.join("rules");
        fs::create_dir_all(&folder).unwrap();
        let outside = root.join("unrelated");
        fs::write(&outside, "private fixture").unwrap();
        fs::hard_link(&outside, folder.join("linked.rules")).unwrap();
        fs::write(folder.join("local.rules"), "# fixture").unwrap();
        let local = local_sources(
            "project",
            &project,
            &folder,
            ["../unrelated"]
                .into_iter()
                .filter(|name| safe_filename(name)),
        );
        assert_eq!(local.instructions, None);
        assert_eq!(local.rules.items, ["local.rules"]);
    }

    #[test]
    fn scope_tampering_in_native_hook_inventory_is_rejected() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let entry = serde_json::from_value(json!({"data":[{"cwd":root.join("other"),"hooks":[],
            "errors":["omitted fixture"],"warnings":[]}]}))
        .unwrap();
        assert!(matches!(hook_counts(entry, &root), Err(ProbeError::Scope)));
    }

    #[test]
    #[ignore = "requires a native executable via CODEX_STUDIO_TEST_EXE"]
    fn official_inventory_reads_effective_configuration_without_connecting_mcp() {
        let exe = std::path::PathBuf::from(std::env::var_os("CODEX_STUDIO_TEST_EXE").unwrap());
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("studio-home");
        let project = temp.path().join("پروژهٔ تنظیمات");
        profile_vault::private_dir(&home).unwrap();
        fs::create_dir_all(project.join(".codex/rules")).unwrap();
        fs::create_dir(home.join("rules")).unwrap();
        fs::write(
            home.join("rules/user-fixture.rules"),
            "# concealed rule body\n",
        )
        .unwrap();
        fs::write(
            project.join(".codex/rules/project-fixture.rules"),
            "# concealed project rule body\n",
        )
        .unwrap();
        fs::write(home.join("AGENTS.override.md"), "concealed instructions").unwrap();
        fs::write(
            home.join("AGENTS.md"),
            "concealed lower priority instructions",
        )
        .unwrap();
        fs::write(
            project.join("TEAM_GUIDE.md"),
            "concealed project instructions",
        )
        .unwrap();
        let project = project.canonicalize().unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let scoped_key = json!(crate::approval::native_path(project.to_str().unwrap())
            .to_str()
            .unwrap());
        fs::write(home.join("config.toml"), format!(
            "model = \"gpt-5.4\"\nmodel_provider = \"openai\"\napproval_policy = \"never\"\nsandbox_mode = \"read-only\"\nproject_doc_fallback_filenames = [\"TEAM_GUIDE.md\"]\n[projects.{scoped_key}]\ntrust_level = \"untrusted\"\n[mcp_servers.fixture-http]\nurl = \"http://{}/concealed-endpoint?x=concealed-token\"\n[mcp_servers.fixture-disabled]\ncommand = \"concealed-command.exe\"\nenabled = false\n",
            listener.local_addr().unwrap()
        )).unwrap();
        fs::write(
            project.join(".codex/config.toml"),
            "model = \"untrusted-project-model\"\n",
        )
        .unwrap();
        let report = inspect_project_configuration(&exe, &home, &project).unwrap();
        assert_eq!(report.model.as_deref(), Some("gpt-5.4"));
        assert_eq!(report.configured_sandbox, Some("read-only"));
        assert!(report
            .layers
            .items
            .iter()
            .any(|layer| matches!(layer.source, ConfigSource::Project) && !layer.active));
        let mcp = &report.mcp.items;
        assert!(
            mcp.iter().any(|server| server.name == "fixture-http"
                && server.enabled
                && server.transport == "http"),
            "native config did not return HTTP server metadata: {mcp:?}"
        );
        assert!(mcp.iter().any(|server| server.name == "fixture-disabled"
            && !server.enabled
            && server.transport == "stdio"));
        assert_eq!(
            report.sources[0].instructions.as_deref(),
            Some("AGENTS.override.md")
        );
        assert_eq!(report.sources[0].rules.items, ["user-fixture.rules"]);
        assert_eq!(
            report.sources[1].instructions.as_deref(),
            Some("TEAM_GUIDE.md")
        );
        assert_eq!(report.sources[1].rules.items, ["project-fixture.rules"]);
        assert!(!serde_json::to_string(&report)
            .unwrap()
            .contains("concealed"));
        assert!(
            matches!(listener.accept(), Err(error) if error.kind() == io::ErrorKind::WouldBlock),
            "metadata inventory must not connect to MCP"
        );
    }
}
