use crate::{Error, Result};
use std::{fs, io::Write, path::Path, sync::Mutex, time::Duration};

static WRITE_LOCK: Mutex<()> = Mutex::new(());

pub fn audit(root: &Path, operation: &str, ok: bool) {
    write_event(
        root,
        operation,
        if ok { "ok" } else { "failed" },
        None,
        None,
    );
}

pub fn audit_result<T>(
    root: &Path,
    operation: &str,
    profile_id: Option<&str>,
    elapsed: Duration,
    result: &Result<T>,
) {
    let outcome = match result {
        Ok(_) => "ok",
        Err(Error::UsageAccessExpired) => "access_expired",
        Err(Error::UsageSessionRejected) => "session_rejected",
        Err(Error::UsageRegionRestricted) => "region_restricted",
        Err(Error::UsageTimeout) => "timeout",
        Err(Error::UsageUnavailable) => "usage_unavailable",
        Err(Error::ConcurrentWrite) => "account_changed",
        Err(Error::Busy) => "busy",
        Err(Error::Executable) => "executable_missing",
        Err(Error::Auth(_)) => "auth_file_invalid",
        Err(Error::ProfileDisabled) => "profile_disabled",
        Err(Error::LoginPending) => "login_pending",
        Err(Error::LoginMismatch) => "login_mismatch",
        Err(Error::SmsFailed) => "sms_rejected",
        Err(_) => "failed",
    };
    write_event(root, operation, outcome, profile_id, Some(elapsed));
}

fn write_event(
    root: &Path,
    operation: &str,
    outcome: &str,
    profile_id: Option<&str>,
    elapsed: Option<Duration>,
) {
    let operation = match operation {
        "startup" | "switch" | "auto_switch" | "sync" | "import" | "recovery" | "watcher"
        | "launch" | "login" | "relogin" | "quota_poll" | "quota_manual" | "sms"
        | "notification" | "profile_toggle" | "session_sync" => operation,
        _ => "operation",
    };
    let profile_id = profile_id.and_then(|id| uuid::Uuid::parse_str(id).ok());
    let Ok(_lock) = WRITE_LOCK.lock() else { return };
    let dir = root.join("logs");
    if !dir.is_dir() && profile_vault::private_dir(&dir).is_err() {
        return;
    }
    let now = chrono::Local::now();
    let day = now.format("%Y-%m-%d");
    let mut path = dir.join(format!("{day}.jsonl"));
    // Keep the first part of a busy day, followed by numbered segments.
    for part in 1..=16 {
        if !fs::metadata(&path).is_ok_and(|metadata| metadata.len() >= 4 * 1024 * 1024) {
            if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) {
                let event = serde_json::json!({
                    "time": now.to_rfc3339_opts(chrono::SecondsFormat::Millis, false),
                    "event": operation,
                    "outcome": outcome,
                    "profileId": profile_id,
                    "durationMs": elapsed.map(|duration| duration.as_millis().min(u64::MAX as u128) as u64),
                    "eventId": uuid::Uuid::new_v4(),
                    "version": env!("CARGO_PKG_VERSION"),
                });
                let mut line = event.to_string().into_bytes();
                line.push(b'\n');
                let _ = file.write_all(&line);
            }
            return;
        }
        path = dir.join(format!("{day}.{part}.jsonl"));
    }
}
