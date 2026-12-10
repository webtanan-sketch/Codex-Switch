use account_core::{
    automation::{quota_status, select_fallback, QuotaStatus},
    usage::{UsageSnapshot, UsageWindow},
};

fn usage(id: &str, primary: f64, secondary: f64) -> UsageSnapshot {
    UsageSnapshot {
        profile_id: id.into(),
        checked_at: 1000,
        ordinary_usage_allowed: None,
        windows: vec![
            UsageWindow {
                kind: "primary".into(),
                used_percent: primary,
                duration_mins: Some(300),
                resets_at: Some(2000),
            },
            UsageWindow {
                kind: "secondary".into(),
                used_percent: secondary,
                duration_mins: Some(10080),
                resets_at: Some(9000),
            },
        ],
        ..Default::default()
    }
}

#[test]
fn either_exhausted_window_blocks_usage_and_stale_or_missing_data_is_unknown() {
    assert_eq!(
        quota_status(&usage("a", 100., 10.), 1001),
        QuotaStatus::Exhausted
    );
    assert_eq!(
        quota_status(&usage("a", 10., 100.), 1001),
        QuotaStatus::Exhausted
    );
    assert_eq!(
        quota_status(&usage("a", 10., 20.), 1001),
        QuotaStatus::Available
    );
    assert_eq!(
        quota_status(&usage("a", 10., 20.), 1200),
        QuotaStatus::Unknown
    );
    let mut missing = usage("a", 10., 20.);
    missing.windows.clear();
    assert_eq!(quota_status(&missing, 1001), QuotaStatus::Unknown);
    let mut restricted = usage("a", 1., 1.);
    restricted.ordinary_usage_allowed = Some(false);
    assert_eq!(quota_status(&restricted, 1001), QuotaStatus::Exhausted);
}

#[test]
fn chooses_first_available_account_in_current_priority_order() {
    let readings = vec![
        usage("a", 100., 0.),
        usage("b", 10., 10.),
        usage("c", 0., 30.),
    ];
    assert_eq!(
        select_fallback(&["a", "c", "b"], "a", &readings, 1001),
        Some("c")
    );
    assert_eq!(
        select_fallback(&["b", "a", "c"], "a", &readings, 1001),
        Some("b")
    );
    assert_eq!(
        select_fallback(&["a", "missing"], "a", &readings, 1001),
        None
    );
    assert_eq!(select_fallback(&["a", "b"], "a", &readings, 1200), None);
    assert_eq!(select_fallback(&["a", "b"], "b", &readings, 1001), None);
}

#[test]
fn uses_provider_state_and_rechecks_a_window_after_its_reset() {
    let mut snapshot = usage("a", 100., 20.);
    snapshot.windows[0].resets_at = Some(1002);
    assert_eq!(quota_status(&snapshot, 1001), QuotaStatus::Exhausted);
    assert_eq!(quota_status(&snapshot, 1002), QuotaStatus::Unknown);

    snapshot.ordinary_usage_allowed = Some(true);
    assert_eq!(quota_status(&snapshot, 1001), QuotaStatus::Available);
    snapshot.provider_blocked = true;
    assert_eq!(quota_status(&snapshot, 1001), QuotaStatus::Exhausted);
}

#[test]
fn sms_deduplication_survives_restart_and_new_reset_periods_are_distinct() {
    use account_core::automation::{exhaustion_key, AlertLedger};
    let first = usage("a", 100., 0.);
    let mut ledger = AlertLedger::default();
    let key = exhaustion_key(&first);
    assert!(ledger.claim(&key, 1001));
    let encoded = serde_json::to_string(&ledger).unwrap();
    let mut restarted: AlertLedger = serde_json::from_str(&encoded).unwrap();
    assert!(!restarted.claim(&key, 1061));
    let mut next_period = first;
    next_period.windows[0].resets_at = Some(3000);
    assert!(restarted.claim(&exhaustion_key(&next_period), 2001));
}
