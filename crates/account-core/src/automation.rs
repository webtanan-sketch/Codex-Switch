use crate::usage::UsageSnapshot;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Default, Serialize, Deserialize)]
pub struct AlertLedger {
    events: HashMap<String, u64>,
}
impl AlertLedger {
    pub fn contains(&self, key: &str, now: u64) -> bool {
        self.events
            .get(key)
            .is_some_and(|at| now.saturating_sub(*at) < 30 * 86400)
    }
    pub fn claim(&mut self, key: &str, now: u64) -> bool {
        if self.contains(key, now) {
            return false;
        }
        self.events
            .retain(|_, at| now.saturating_sub(*at) < 30 * 86400);
        self.events.insert(key.into(), now);
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuotaStatus {
    Available,
    Exhausted,
    Unknown,
}

pub fn quota_status(usage: &UsageSnapshot, now: u64) -> QuotaStatus {
    if !usage.is_current(now, 120) {
        return QuotaStatus::Unknown;
    }
    if usage.provider_blocked || usage.ordinary_usage_allowed == Some(false) {
        return QuotaStatus::Exhausted;
    }
    if usage.ordinary_usage_allowed == Some(true) {
        return QuotaStatus::Available;
    }
    if usage.windows.is_empty()
        || usage
            .windows
            .iter()
            .any(|window| !window.used_percent.is_finite() || window.used_percent < 0.0)
    {
        return QuotaStatus::Unknown;
    }
    // Both provider windows apply. A full weekly OR short window blocks use.
    if usage
        .windows
        .iter()
        .any(|window| window.used_percent >= 100.0)
    {
        QuotaStatus::Exhausted
    } else {
        QuotaStatus::Available
    }
}

pub fn select_fallback<'a>(
    priority: &[&'a str],
    active: &str,
    readings: &[UsageSnapshot],
    now: u64,
) -> Option<&'a str> {
    if !readings.iter().any(|reading| {
        reading.profile_id == active && quota_status(reading, now) == QuotaStatus::Exhausted
    }) {
        return None;
    }
    priority.iter().copied().find(|id| {
        *id != active
            && readings.iter().any(|reading| {
                reading.profile_id == *id && quota_status(reading, now) == QuotaStatus::Available
            })
    })
}

/// Suppress repeated alerts for the same exhaustion episode, including restarts.
pub fn exhaustion_key(usage: &UsageSnapshot) -> String {
    let mut resets: Vec<_> = usage
        .windows
        .iter()
        .map(|window| (window.kind.as_str(), window.resets_at))
        .collect();
    if usage.spend_limit_reached {
        resets.push((
            "spend",
            usage.spend_limit.as_ref().and_then(|limit| limit.resets_at),
        ));
    }
    format!(
        "{}:{}",
        usage.profile_id,
        serde_json::to_string(&resets).unwrap_or_default()
    )
}
