//! Read-only quota metadata through the official Codex app-server protocol.
use crate::{system, Error, Manager, Result, State};
use codex_auth::{AuthPayload, CredentialStore};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageWindow {
    pub kind: String,
    pub used_percent: f64,
    pub duration_mins: Option<u64>,
    pub resets_at: Option<u64>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageSnapshot {
    pub profile_id: String,
    pub checked_at: u64,
    pub windows: Vec<UsageWindow>,
    pub ordinary_usage_allowed: Option<bool>,
    pub provider_blocked: bool,
    pub spend_limit_reached: bool,
    pub spend_limit: Option<SpendLimit>,
    pub reset_credits_available: Option<u64>,
    pub reset_credits: Option<Vec<UsageResetCredit>>,
    pub additional_limits: Vec<UsageBucket>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpendLimit {
    pub remaining_percent: u64,
    pub resets_at: Option<u64>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageBucket {
    pub id: String,
    pub name: String,
    pub windows: Vec<UsageWindow>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageResetCredit {
    pub title: Option<String>,
    pub status: &'static str,
    pub expires_at: Option<u64>,
}

impl UsageSnapshot {
    pub fn is_current(&self, now: u64, max_age: u64) -> bool {
        self.checked_at <= now
            && now - self.checked_at <= max_age
            && !self
                .windows
                .iter()
                .filter_map(|window| window.resets_at)
                .chain(self.spend_limit.as_ref().and_then(|limit| limit.resets_at))
                .any(|reset| self.checked_at < reset && reset <= now)
    }
}

// Bound timestamps to the range used by the desktop date formatter.
fn timestamp(value: &Value) -> Option<u64> {
    value.as_u64().filter(|seconds| *seconds <= 253_402_300_799)
}
fn parse_windows(bucket: &Value) -> Result<Vec<UsageWindow>> {
    let mut windows = Vec::new();
    for kind in ["primary", "secondary"] {
        let Some(window) = bucket.get(kind).filter(|v| !v.is_null()) else {
            continue;
        };
        let used_percent = window
            .get("usedPercent")
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite() && *v >= 0.0)
            .ok_or(Error::UsageUnavailable)?;
        windows.push(UsageWindow {
            kind: kind.into(),
            used_percent,
            duration_mins: optional_number(window, "windowDurationMins", |value| {
                value.as_u64().filter(|minutes| *minutes > 0)
            })?,
            resets_at: optional_number(window, "resetsAt", timestamp)?,
        });
    }
    Ok(windows)
}

fn optional_number(
    object: &Value,
    key: &str,
    parse: impl FnOnce(&Value) -> Option<u64>,
) -> Result<Option<u64>> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => parse(value).map(Some).ok_or(Error::UsageUnavailable),
    }
}

fn label(value: Option<&str>) -> Option<String> {
    value
        .filter(|text| !text.is_empty() && text.len() <= 256 && !text.chars().any(char::is_control))
        .map(str::to_owned)
}

fn parse_quota(
    result: &Value,
    profile_id: &str,
    workspace_id: Option<&str>,
) -> Result<UsageSnapshot> {
    if let (Some(reported), Some(expected)) = (result["accountId"].as_str(), workspace_id) {
        if reported != expected {
            return Err(Error::ConcurrentWrite);
        }
    }
    let buckets = result["rateLimitsByLimitId"].as_object();
    let bucket = buckets
        .and_then(|map| map.get("codex"))
        .filter(|value| value.is_object())
        .or_else(|| {
            result["rateLimits"]
                .as_object()
                .map(|_| &result["rateLimits"])
        })
        .filter(|bucket| bucket["limitId"].as_str().is_none_or(|id| id == "codex"))
        .ok_or(Error::UsageUnavailable)?;
    let windows = parse_windows(bucket)?;
    let spend_limit_reached = bucket["spendControlReached"].as_bool() == Some(true);
    let individual_limit = &bucket["individualLimit"];
    let spend_limit = individual_limit["remainingPercent"]
        .as_u64()
        .filter(|percent| *percent <= 100)
        .map(|remaining_percent| SpendLimit {
            remaining_percent,
            resets_at: timestamp(&individual_limit["resetsAt"]),
        });
    let provider_blocked = spend_limit_reached
        || matches!(
            bucket["rateLimitReachedType"].as_str(),
            Some(
                "rate_limit_reached"
                    | "workspace_owner_credits_depleted"
                    | "workspace_member_credits_depleted"
                    | "workspace_owner_usage_limit_reached"
                    | "workspace_member_usage_limit_reached"
            )
        );
    let ordinary_usage_allowed = result["ordinaryUsageAllowed"].as_bool();
    let reset_summary = &result["rateLimitResetCredits"];
    let reset_credits_available = reset_summary["availableCount"].as_u64();
    let reset_credits = reset_summary["credits"].as_array().map(|credits| {
        credits
            .iter()
            .filter(|credit| credit.is_object())
            .map(|credit| UsageResetCredit {
                title: label(credit["title"].as_str()),
                status: match credit["status"].as_str() {
                    Some("available") => "available",
                    Some("redeeming") => "redeeming",
                    Some("redeemed") => "redeemed",
                    _ => "unknown",
                },
                expires_at: timestamp(&credit["expiresAt"]),
            })
            .collect()
    });
    let mut additional_limits: Vec<_> = buckets
        .into_iter()
        .flatten()
        .filter(|(id, _)| id.as_str() != "codex")
        .filter_map(|(id, bucket)| {
            let windows = parse_windows(bucket).ok()?;
            if windows.is_empty() {
                return None;
            }
            let id = label(Some(id))?;
            let name = label(bucket["limitName"].as_str()).unwrap_or_else(|| id.clone());
            Some(UsageBucket { id, name, windows })
        })
        .collect();
    additional_limits.sort_unstable_by(|left, right| left.id.cmp(&right.id));
    if windows.is_empty()
        && ordinary_usage_allowed.is_none()
        && !provider_blocked
        && spend_limit.is_none()
        && reset_credits_available.is_none()
        && additional_limits.is_empty()
    {
        return Err(Error::UsageUnavailable);
    }
    Ok(UsageSnapshot {
        profile_id: profile_id.into(),
        checked_at: crate::now(),
        windows,
        ordinary_usage_allowed,
        provider_blocked,
        spend_limit_reached,
        spend_limit,
        reset_credits_available,
        reset_credits,
        additional_limits,
    })
}

// Own the process even on timeout/protocol errors. Its stderr and all raw
// account responses are discarded; only allowlisted quota metadata leaves Rust.
struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn read_message(reader: &mut impl BufRead) -> Result<Option<Value>> {
    const MAX_FRAME: usize = 512 * 1024;
    let mut bytes = Vec::new();
    Read::take(&mut *reader, (MAX_FRAME + 1) as u64).read_until(b'\n', &mut bytes)?;
    if bytes.is_empty() {
        return Ok(None);
    }
    if bytes.len() > MAX_FRAME {
        return Err(Error::UsageUnavailable);
    }
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|_| Error::UsageUnavailable)
}

fn response(rx: &Receiver<Result<Value>>, id: u64, deadline: Instant) -> Result<Value> {
    loop {
        let left = deadline
            .checked_duration_since(Instant::now())
            .ok_or(Error::UsageTimeout)?;
        let message = rx.recv_timeout(left).map_err(|e| match e {
            mpsc::RecvTimeoutError::Timeout => Error::UsageTimeout,
            mpsc::RecvTimeoutError::Disconnected => Error::UsageUnavailable,
        })??;
        if message["method"] == "account/chatgptAuthTokens/refresh" {
            return Err(Error::UsageSessionRejected);
        }
        if message.get("method").is_some() || message.get("id").and_then(Value::as_u64) != Some(id)
        {
            continue;
        }
        if let Some(error) = message.get("error") {
            if region_restricted(error) {
                return Err(Error::UsageRegionRestricted);
            }
            if error["message"].as_str().is_some_and(|text| {
                text.starts_with("failed to fetch codex rate limits:")
                    && text
                        .split("; body=")
                        .next()
                        .is_some_and(|head| head.contains("401 Unauthorized"))
            }) {
                return Err(Error::UsageSessionRejected);
            }
            return Err(Error::UsageUnavailable);
        }
        return message
            .get("result")
            .cloned()
            .ok_or(Error::UsageUnavailable);
    }
}

fn region_restricted(error: &Value) -> bool {
    let restricted = |value: &Value| {
        [
            value.pointer("/code").and_then(Value::as_str),
            value.pointer("/error/code").and_then(Value::as_str),
        ]
        .contains(&Some("unsupported_country_region_territory"))
    };
    restricted(&error["data"])
        || error["message"].as_str().is_some_and(|text| {
            text.split_once("; body=")
                .and_then(|(_, body)| serde_json::from_str::<Value>(body).ok())
                .is_some_and(|body| restricted(&body))
        })
}

fn send(input: &mut impl Write, value: &impl Serialize) -> Result<()> {
    serde_json::to_writer(&mut *input, value).map_err(|_| Error::UsageUnavailable)?;
    input.write_all(b"\n")?;
    input.flush()?;
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AccessLogin<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    access_token: &'a str,
    chatgpt_account_id: &'a str,
    chatgpt_plan_type: Option<&'a str>,
}

fn fetch(exe: &Path, home: &Path, auth: &AuthPayload, details: bool) -> Result<Value> {
    system::validate_exe(exe)?;
    let workspace_id = auth.workspace_id().ok_or(Error::UsageUnavailable)?;
    if auth.access_expired(crate::now()) {
        return Err(Error::UsageAccessExpired);
    }
    let mut command = Command::new(exe);
    system::clean_env(&mut command);
    command
        .env("CODEX_HOME", home)
        .env_remove("RUST_LOG")
        .current_dir(home)
        .args([
            "-c",
            "cli_auth_credentials_store=\"ephemeral\"",
            "-c",
            "features.plugins=false",
            "app-server",
            "--listen",
            "stdio://",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    }
    let mut server = Server(command.spawn().map_err(|_| Error::UsageUnavailable)?);
    let mut input = server.0.stdin.take().ok_or(Error::UsageUnavailable)?;
    let output = server.0.stdout.take().ok_or(Error::UsageUnavailable)?;
    let (tx, rx) = mpsc::sync_channel(8);
    std::thread::Builder::new()
        .name("codex-usage-reader".into())
        .spawn(move || {
            let mut reader = BufReader::new(output);
            loop {
                let message = match read_message(&mut reader) {
                    Ok(Some(value)) => Ok(value),
                    Ok(None) => break,
                    Err(error) => {
                        let _ = tx.send(Err(error));
                        break;
                    }
                };
                if tx.send(message).is_err() {
                    break;
                }
            }
        })
        .map_err(|_| Error::UsageUnavailable)?;
    let deadline = Instant::now() + Duration::from_secs(20);
    send(
        &mut input,
        &serde_json::json!({"id":1,"method":"initialize","params":{
            "capabilities":{"experimentalApi":true},
            "clientInfo":{"name":"codex_account_manager","title":"Codex Account Manager","version":env!("CARGO_PKG_VERSION")}
        }}),
    )?;
    response(&rx, 1, deadline)?;
    send(&mut input, &serde_json::json!({"method":"initialized"}))?;
    #[derive(Serialize)]
    struct LoginRequest<'a> {
        id: u64,
        method: &'static str,
        params: AccessLogin<'a>,
    }
    send(
        &mut input,
        &LoginRequest {
            id: 2,
            method: "account/login/start",
            params: AccessLogin {
                kind: "chatgptAuthTokens",
                access_token: auth.access_token(),
                chatgpt_account_id: workspace_id,
                chatgpt_plan_type: auth.identity.plan.as_deref(),
            },
        },
    )?;
    if response(&rx, 2, deadline)?["type"] != "chatgptAuthTokens" {
        return Err(Error::UsageUnavailable);
    }
    let params = if details {
        serde_json::json!({})
    } else {
        serde_json::json!({"excludeResetCreditDetails":true})
    };
    send(
        &mut input,
        &serde_json::json!({"id":3,"method":"account/rateLimits/read","params":params}),
    )?;
    response(&rx, 3, deadline)
}

fn read_auth(home: &Path) -> Result<AuthPayload> {
    Ok(AuthPayload::parse(std::fs::read(home.join("auth.json"))?)?)
}

impl Manager {
    fn usage_profile(&self) -> Result<crate::Profile> {
        let auth = read_auth(&self.home)?;
        self.state()?
            .profiles
            .into_iter()
            .find(|profile| profile.identity.fingerprint == auth.identity.fingerprint)
            .ok_or(Error::UnknownActive)
    }

    pub fn usage_profile_id(&self) -> Result<String> {
        self.usage_profile().map(|profile| profile.id)
    }

    pub fn read_usage(&self, exe: &Path) -> Result<UsageSnapshot> {
        let profile = self.usage_profile()?;
        self.read_profile_usage(exe, &profile.id, true)
    }

    pub fn read_profile_usage(
        &self,
        exe: &Path,
        profile_id: &str,
        details: bool,
    ) -> Result<UsageSnapshot> {
        let state = self.state()?;
        let (auth, config_home) = self.usage_auth(&state, profile_id)?;
        let temp = tempfile::Builder::new()
            .prefix("quota-")
            .tempdir_in(&self.root)?;
        profile_vault::private_dir(temp.path())?;
        // Keep the intended provider and workspace settings, with no managed auth file in this home.
        match std::fs::read(config_home.join("config.toml")) {
            Ok(config) => profile_vault::atomic_write(&temp.path().join("config.toml"), &config)?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
            Err(error) => return Err(error.into()),
        }
        let result = fetch(exe, temp.path(), &auth, details)?;
        let (current, current_home) = self.usage_auth(&self.state()?, profile_id)?;
        if current_home != config_home || current.access_token() != auth.access_token() {
            return Err(Error::ConcurrentWrite);
        }
        parse_quota(&result, profile_id, auth.workspace_id())
    }

    fn usage_auth(
        &self,
        state: &State,
        profile_id: &str,
    ) -> Result<(AuthPayload, std::path::PathBuf)> {
        let profile = state.enabled_profile(profile_id)?;
        let isolated = self.profile_home(profile_id)?;
        let global = read_auth(&self.home)
            .ok()
            .filter(|auth| auth.identity.fingerprint == profile.identity.fingerprint);
        let global = match global {
            Some(auth)
                if matches!(
                    self.storage()?,
                    CredentialStore::File | CredentialStore::Unspecified
                ) =>
            {
                Some(auth)
            }
            _ => None,
        };
        let local = read_auth(&isolated).ok();
        if global.is_none()
            && local
                .as_ref()
                .is_some_and(|auth| auth.identity.fingerprint != profile.identity.fingerprint)
        {
            return Err(Error::ConcurrentWrite);
        }
        let config_home = if global.is_some() {
            self.home.clone()
        } else {
            isolated
        };
        let local = local.filter(|auth| auth.identity.fingerprint == profile.identity.fingerprint);
        let live = match (global, local) {
            (Some(global), Some(local)) if local.has_newer_refresh_than(&global) => Some(local),
            (Some(global), _) => Some(global),
            (_, local) => local,
        };
        let saved = self.payload(profile_id, state);
        let auth = match (live, saved) {
            (Some(live), Ok(saved)) if saved.has_newer_refresh_than(&live) => saved,
            (Some(live), _) => live,
            (_, saved) => saved?,
        };
        Ok((auth, config_home))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn parse_rate_limits(result: &Value) -> Result<Vec<UsageWindow>> {
        Ok(parse_quota(result, "TEST_PROFILE", None)?.windows)
    }

    #[test]
    fn rpc_frames_are_bounded_and_invalid_frames_fail_closed() {
        let mut reader = std::io::Cursor::new(b"{\"id\":1,\"result\":{}}\n{\"id\":2}\n");
        assert_eq!(read_message(&mut reader).unwrap().unwrap()["id"], 1);
        assert_eq!(read_message(&mut reader).unwrap().unwrap()["id"], 2);
        assert!(read_message(&mut reader).unwrap().is_none());
        assert!(read_message(&mut std::io::Cursor::new(b"not json\n")).is_err());
        assert!(read_message(&mut std::io::Cursor::new(vec![b'x'; 512 * 1024 + 1])).is_err());
    }

    #[test]
    fn rpc_response_ignores_notifications_and_does_not_expose_server_errors() {
        let (tx, rx) = mpsc::channel();
        tx.send(Ok(json!({"method":"account/updated","params":{}})))
            .unwrap();
        tx.send(Ok(json!({"id":1,"result":{}}))).unwrap();
        tx.send(Ok(json!({"id":2,"result":{"test":true}}))).unwrap();
        assert_eq!(
            response(&rx, 2, Instant::now() + Duration::from_secs(1)).unwrap()["test"],
            true
        );
        tx.send(Ok(json!({"id":3,"error":{"message":"PRIVATE_TEST_ERROR"}})))
            .unwrap();
        assert!(!response(&rx, 3, Instant::now() + Duration::from_secs(1))
            .unwrap_err()
            .to_string()
            .contains("PRIVATE_TEST"));
        assert!(matches!(
            response(&rx, 4, Instant::now()),
            Err(Error::UsageTimeout)
        ));
    }

    #[test]
    fn region_error_requires_the_exact_provider_code() {
        assert!(region_restricted(
            &json!({"message":"failed to fetch codex rate limits: 403 Forbidden; body={\"error\":{\"code\":\"unsupported_country_region_territory\"}}"})
        ));
        assert!(region_restricted(
            &json!({"data":{"code":"unsupported_country_region_territory"}})
        ));
        assert!(!region_restricted(
            &json!({"message":"failed to fetch codex rate limits: 403 Forbidden; body={\"error\":{\"code\":\"permission_denied\"}}"})
        ));
    }

    #[test]
    fn quota_login_uses_bearer_only_and_declines_refresh_requests() {
        let payload = AccessLogin {
            kind: "chatgptAuthTokens",
            access_token: "TEST_ACCESS",
            chatgpt_account_id: "TEST_WORKSPACE",
            chatgpt_plan_type: None,
        };
        let fields = serde_json::to_value(payload).unwrap();
        assert_eq!(fields["accessToken"], "TEST_ACCESS");
        assert!(fields.get("refreshToken").is_none());
        let (tx, rx) = mpsc::channel();
        tx.send(Ok(json!({"id":3,"method":"account/chatgptAuthTokens/refresh","params":{"reason":"unauthorized"}}))).unwrap();
        assert!(matches!(
            response(&rx, 3, Instant::now() + Duration::from_secs(1)),
            Err(Error::UsageSessionRejected)
        ));
    }

    #[test]
    fn codex_bucket_wins_over_unrelated_legacy_limits() {
        let windows = parse_rate_limits(&json!({
            "rateLimits": {"limitId":"other","primary":{"usedPercent":90}},
            "rateLimitsByLimitId": {"codex": {
                "primary":{"usedPercent":23,"windowDurationMins":300,"resetsAt":1793100000},
                "secondary":{"usedPercent":61,"windowDurationMins":10080,"resetsAt":1793600000}
            }}
        }))
        .unwrap();
        assert_eq!(windows.len(), 2);
        assert_eq!(windows[0].used_percent, 23.0);
        assert_eq!(windows[0].duration_mins, Some(300));
        assert_eq!(windows[1].kind, "secondary");
        assert_eq!(windows[1].resets_at, Some(1793600000));
    }

    #[test]
    fn older_single_bucket_and_unknown_reset_are_supported() {
        let windows = parse_rate_limits(&json!({"rateLimits": {
            "primary":null,
            "secondary":{"usedPercent":100,"windowDurationMins":null,"resetsAt":null}
        }}))
        .unwrap();
        assert_eq!(windows.len(), 1);
        assert_eq!(windows[0].kind, "secondary");
        assert_eq!(windows[0].duration_mins, None);
        assert_eq!(windows[0].resets_at, None);
    }

    #[test]
    fn missing_or_invalid_limits_never_become_zero_usage() {
        for value in [
            json!({}),
            json!({"rateLimits":{"primary":null,"secondary":null}}),
            json!({"rateLimits":{"primary":{"usedPercent":-1}}}),
            json!({"rateLimits":{"primary":{"usedPercent":"20"}}}),
            json!({"rateLimits":{"primary":{"usedPercent":20,"windowDurationMins":-5}}}),
            json!({"rateLimits":{"primary":{"usedPercent":20,"resetsAt":-1}}}),
            json!({"rateLimits":{"limitId":"unrelated","primary":{"usedPercent":20}}}),
        ] {
            assert!(matches!(
                parse_rate_limits(&value),
                Err(Error::UsageUnavailable)
            ));
        }
    }

    #[test]
    fn quota_output_contains_only_allowlisted_metadata() {
        let windows = parse_rate_limits(&json!({"rateLimits": {
            "primary":{"usedPercent":105,"windowDurationMins":300,"resetsAt":1793100000,
                       "access_token":"TEST_ONLY"},
            "email":"PRIVATE_TEST", "refresh_token":"TEST_ONLY"
        }}))
        .unwrap();
        let output = serde_json::to_string(&windows).unwrap();
        assert!(!output.contains("TEST_ONLY"));
        assert!(!output.contains("PRIVATE_TEST"));
        assert_eq!(windows[0].used_percent, 105.0);
    }

    #[test]
    fn spend_limit_reports_percentage_without_guessing_currency_or_usage_eligibility() {
        let value = json!({"rateLimits": {"limitId": "codex", "spendControlReached": true,
            "individualLimit": {"remainingPercent": 0, "resetsAt": 1793600000,
                "limit": "PRIVATE_TEST_LIMIT", "used": "PRIVATE_TEST_USED"}
        }});
        let mut snapshot = parse_quota(&value, "TEST_PROFILE", None).unwrap();
        snapshot.checked_at = 1793599999;
        assert!(snapshot.spend_limit_reached && snapshot.provider_blocked);
        assert_eq!(snapshot.spend_limit.as_ref().unwrap().remaining_percent, 0);
        assert!(!snapshot.is_current(1793600000, 120));
        assert!(!serde_json::to_string(&snapshot)
            .unwrap()
            .contains("PRIVATE_TEST"));
    }

    #[test]
    fn current_schema_keeps_reset_credits_and_model_limits_separate_from_main_usage() {
        let result = json!({
            "accountId":"TEST_WORKSPACE",
            "ordinaryUsageAllowed":false,
            "rateLimits":{"limitId":"codex","primary":null,"secondary":null},
            "rateLimitsByLimitId":{
                "codex":{"primary":null,"secondary":null,"spendControlReached":true},
                "codex_test":{"limitName":"Test model","primary":{"usedPercent":42,"windowDurationMins":60}}
            },
            "rateLimitResetCredits":{"availableCount":2,"credits":[{
                "id":"TEST_PRIVATE_OPAQUE_ID","status":"available","title":"Test reset",
                "grantedAt":1793100000,"expiresAt":1793600000
            }]},
            "rateLimitUpsell":{"instructions":"TEST_PRIVATE_BANNER"}
        });
        let snapshot = parse_quota(&result, "TEST_PROFILE", Some("TEST_WORKSPACE")).unwrap();
        assert!(snapshot.windows.is_empty());
        assert!(snapshot.provider_blocked);
        assert_eq!(snapshot.ordinary_usage_allowed, Some(false));
        assert_eq!(snapshot.reset_credits_available, Some(2));
        assert_eq!(
            snapshot.reset_credits.as_ref().unwrap()[0].expires_at,
            Some(1793600000)
        );
        assert_eq!(snapshot.additional_limits[0].windows[0].used_percent, 42.0);
        let serialized = serde_json::to_string(&snapshot).unwrap();
        assert!(!serialized.contains("TEST_PRIVATE") && !serialized.contains("TEST_WORKSPACE"));
        assert!(matches!(
            parse_quota(&result, "TEST_PROFILE", Some("OTHER_WORKSPACE")),
            Err(Error::ConcurrentWrite)
        ));
        let mut count_only = result;
        count_only["rateLimitResetCredits"]["credits"] = Value::Null;
        let snapshot = parse_quota(&count_only, "TEST_PROFILE", Some("TEST_WORKSPACE")).unwrap();
        assert_eq!(snapshot.reset_credits_available, Some(2));
        assert!(snapshot.reset_credits.is_none());
    }
}
