use crate::{err, App};
use account_core::{
    automation::{exhaustion_key, quota_status, AlertLedger, QuotaStatus},
    system,
    usage::UsageSnapshot,
};
use serde::{Deserialize, Serialize};
use std::{sync::Mutex, time::Instant};
use tauri::{Emitter, Manager as _};
use tauri_plugin_notification::NotificationExt;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileUsageRecord {
    profile_id: String,
    usage: Option<UsageSnapshot>,
    error: Option<String>,
    #[serde(skip)]
    details_checked: bool,
    #[serde(skip)]
    region_blocked: bool,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageAlert {
    #[serde(default)]
    profile_name: String,
    created_at: u64,
    kind: String,
    sms_status: String,
    notification_status: String,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageDashboard {
    records: Vec<ProfileUsageRecord>,
    refreshing: bool,
    last_alert: Option<UsageAlert>,
    last_checked_at: Option<u64>,
    network_paused_until: Option<u64>,
}
impl UsageDashboard {
    pub fn refresh_due(&self) -> bool {
        !self.refreshing
            && !self.network_paused()
            && self
                .last_checked_at
                .is_none_or(|at| account_core::now().saturating_sub(at) >= 55)
    }

    fn network_paused(&self) -> bool {
        self.network_paused_until
            .is_some_and(|until| account_core::now() < until)
    }
}

#[derive(Default, Serialize, Deserialize)]
struct AlertHistory {
    sent: AlertLedger,
    last_alert: Option<UsageAlert>,
}

pub struct Monitor {
    dashboard: Mutex<UsageDashboard>,
    refresh_lock: Mutex<()>,
    history: Mutex<AlertHistory>,
}

impl Monitor {
    pub fn new(root: &std::path::Path) -> Self {
        let mut history: AlertHistory = std::fs::read(root.join("usage-alerts.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        history.last_alert = history
            .last_alert
            .filter(|alert| alert.kind == "quota-exhausted");
        let dashboard = UsageDashboard {
            last_alert: history.last_alert.clone(),
            ..Default::default()
        };
        Self {
            dashboard: Mutex::new(dashboard),
            refresh_lock: Mutex::new(()),
            history: Mutex::new(history),
        }
    }

    pub fn dashboard(&self) -> UsageDashboard {
        self.dashboard
            .lock()
            .map(|state| state.clone())
            .unwrap_or_default()
    }

    fn emit_dashboard(&self, handle: &tauri::AppHandle) {
        let _ = handle.emit("usage-updated", self.dashboard());
    }

    pub fn invalidate(&self, profile_id: &str) {
        if let Ok(mut dashboard) = self.dashboard.lock() {
            dashboard
                .records
                .retain(|record| record.profile_id != profile_id);
            dashboard.last_checked_at = None;
        }
    }

    fn read_record(&self, app: &App, profile_id: &str, details: bool) -> ProfileUsageRecord {
        let previous = self
            .dashboard()
            .records
            .into_iter()
            .find(|record| record.profile_id == profile_id);
        if let Some(record) = &previous {
            if record
                .usage
                .as_ref()
                .is_some_and(|usage| usage.is_current(account_core::now(), 55))
                && record.error.is_none()
                && (!details || record.details_checked)
            {
                return record.clone();
            }
        }
        let started = Instant::now();
        let result = app.manager.settings().and_then(|settings| {
            let exe = system::resolve_codex(settings.codex_path.as_deref())
                .ok_or(account_core::Error::Executable)?;
            app.manager.read_profile_usage(&exe, profile_id, details)
        });
        account_core::audit_result(
            &app.manager.root,
            if details {
                "quota_manual"
            } else {
                "quota_poll"
            },
            Some(profile_id),
            started.elapsed(),
            &result,
        );
        match result {
            Ok(usage) => ProfileUsageRecord {
                profile_id: profile_id.into(),
                usage: Some(usage),
                error: None,
                details_checked: details,
                region_blocked: false,
            },
            Err(error) => {
                let region_blocked = matches!(error, account_core::Error::UsageRegionRestricted);
                ProfileUsageRecord {
                    profile_id: profile_id.into(),
                    usage: previous.and_then(|record| record.usage),
                    error: Some(err(error)),
                    details_checked: false,
                    region_blocked,
                }
            }
        }
    }

    pub fn read_profile(&self, app: &App, profile_id: &str) -> Result<UsageSnapshot, String> {
        let _guard = self
            .refresh_lock
            .lock()
            .map_err(|_| "Usage operation unavailable".to_string())?;
        if self.dashboard().network_paused() {
            return Err(err(account_core::Error::UsageRegionRestricted));
        }
        if !app
            .manager
            .state()
            .map_err(err)?
            .profiles
            .iter()
            .any(|profile| profile.id == profile_id && !profile.disabled)
        {
            return Err(err(account_core::Error::ProfileDisabled));
        }
        let record = self.read_record(app, profile_id, true);
        if let Ok(mut dashboard) = self.dashboard.lock() {
            if record.region_blocked {
                dashboard.network_paused_until = Some(account_core::now() + 15 * 60);
            }
            dashboard.records.retain(|old| old.profile_id != profile_id);
            dashboard.records.push(record.clone());
        }
        if let Some(error) = record.error {
            return Err(error);
        }
        record
            .usage
            .ok_or_else(|| "Usage limits are unavailable".into())
    }

    pub fn refresh(&self, handle: &tauri::AppHandle) {
        let Ok(_guard) = self.refresh_lock.try_lock() else {
            return;
        };
        let app = handle.state::<App>();
        if self.dashboard().network_paused() {
            return;
        }
        let Ok(state) = app.manager.state() else {
            return;
        };
        if let Ok(mut dashboard) = self.dashboard.lock() {
            dashboard.refreshing = true;
            dashboard.network_paused_until = None;
            dashboard.records.retain(|record| {
                state
                    .profiles
                    .iter()
                    .any(|profile| profile.id == record.profile_id && !profile.disabled)
            });
        }
        self.emit_dashboard(handle);
        for profile in state.profiles.iter().filter(|profile| !profile.disabled) {
            let record = self.read_record(&app, &profile.id, false);
            let region_blocked = record.region_blocked;
            if let Ok(mut dashboard) = self.dashboard.lock() {
                if region_blocked {
                    dashboard.network_paused_until = Some(account_core::now() + 15 * 60);
                }
                dashboard.records.retain(|old| old.profile_id != profile.id);
                dashboard.records.push(record);
            }
            self.emit_dashboard(handle);
            if region_blocked {
                break;
            }
        }
        if let Ok(mut dashboard) = self.dashboard.lock() {
            dashboard.refreshing = false;
            dashboard.last_checked_at = Some(account_core::now());
        }
        self.emit_dashboard(handle);
        if !self.dashboard().network_paused() {
            self.alert_quota_exhausted(handle, &app);
        }
    }

    fn alert_quota_exhausted(&self, handle: &tauri::AppHandle, app: &App) {
        let Ok(settings) = app.manager.settings() else {
            return;
        };
        let Ok(state) = app.manager.state() else {
            return;
        };
        // The file's actual identity matters, even if another tool changed it.
        let Ok(active_id) = app.manager.usage_profile_id() else {
            return;
        };
        if state.active_profile_id.as_deref() != Some(&active_id) {
            return;
        }
        let Some(active) = state
            .profiles
            .iter()
            .find(|profile| profile.id == active_id && !profile.disabled)
        else {
            return;
        };
        let now = account_core::now();
        let active_usage = self
            .dashboard()
            .records
            .into_iter()
            .filter(|record| record.error.is_none())
            .filter_map(|record| record.usage)
            .find(|usage| {
                usage.profile_id == active_id && quota_status(usage, now) == QuotaStatus::Exhausted
            });
        let Some(active_usage) = active_usage else {
            return;
        };
        let event_key = format!("{}:quota-exhausted", exhaustion_key(&active_usage));
        let Some(durable) = self.reserve_alert(&event_key, app) else {
            return;
        };
        let message = format!(
            "سهمیهٔ حساب «{}» تمام شد. زمان بازنشانی را در جدول مصرف ببینید.",
            active.name
        );
        let notification_status = if settings.quota_alerts_enabled && settings.notifications_enabled
        {
            let ok = show_notification(handle, &message).is_ok();
            account_core::audit(&app.manager.root, "notification", ok);
            if ok {
                "sent"
            } else {
                "failed"
            }
        } else {
            "disabled"
        };
        // The desktop notice is delivered before the optional bounded SMS request.
        let mut alert = UsageAlert {
            profile_name: active.name.clone(),
            created_at: now,
            kind: "quota-exhausted".into(),
            sms_status: "disabled".into(),
            notification_status: notification_status.into(),
        };
        self.store_alert(handle, app, &alert);
        if settings.quota_alerts_enabled && settings.sms_enabled {
            let started = Instant::now();
            let result = if durable {
                app.manager.send_sms(&message)
            } else {
                Err(account_core::Error::Io)
            };
            account_core::audit_result(
                &app.manager.root,
                "sms",
                Some(&active_id),
                started.elapsed(),
                &result,
            );
            alert.sms_status = if result.is_ok() { "sent" } else { "failed" }.into();
            self.store_alert(handle, app, &alert);
        }
    }

    fn reserve_alert(&self, key: &str, app: &App) -> Option<bool> {
        let Ok(mut history) = self.history.lock() else {
            return None;
        };
        if !history.sent.claim(key, account_core::now()) {
            return None;
        }
        // Record before network I/O. A timeout must not cause duplicate paid SMS.
        Some(serde_json::to_vec(&*history).ok().is_some_and(|bytes| {
            profile_vault::atomic_write(&app.manager.root.join("usage-alerts.json"), &bytes).is_ok()
        }))
    }

    fn store_alert(&self, handle: &tauri::AppHandle, app: &App, alert: &UsageAlert) {
        if let Ok(mut history) = self.history.lock() {
            history.last_alert = Some(alert.clone());
            if let Ok(bytes) = serde_json::to_vec(&*history) {
                let _ = profile_vault::atomic_write(
                    &app.manager.root.join("usage-alerts.json"),
                    &bytes,
                );
            }
        }
        if let Ok(mut dashboard) = self.dashboard.lock() {
            dashboard.last_alert = Some(alert.clone());
        }
        let _ = handle.emit("usage-alert", alert.clone());
        self.emit_dashboard(handle);
    }
}

// Native Rust plugin keeps Windows notifications working while the webview is hidden.
// https://v2.tauri.app/plugin/notification/
pub fn show_notification(handle: &tauri::AppHandle, message: &str) -> Result<(), String> {
    handle
        .notification()
        .builder()
        .title("Codex Account Manager")
        .body(message)
        .show()
        .map_err(|_| "Windows notification could not be displayed".into())
}
