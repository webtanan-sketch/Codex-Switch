use account_core::{redact, Error, Fault, Manager};
use profile_vault::{Dpapi, Protector, VaultError};
use std::{
    collections::{HashMap, HashSet},
    fs,
    sync::Arc,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;
// Non-Windows logic tests use a test-only reversible protector. Shipping code
// never uses it; the same tests use real Windows DPAPI on Windows CI.
struct TestProtector;
impl Protector for TestProtector {
    fn protect(&self, p: &[u8]) -> Result<Vec<u8>, VaultError> {
        let mut out = b"TEST_ONLY".to_vec();
        out.extend(p.iter().rev().map(|x| x ^ 0x5a));
        Ok(out)
    }
    fn unprotect(&self, p: &[u8]) -> Result<Zeroizing<Vec<u8>>, VaultError> {
        let p = p.strip_prefix(b"TEST_ONLY").ok_or(VaultError::Storage)?;
        Ok(Zeroizing::new(p.iter().rev().map(|x| x ^ 0x5a).collect()))
    }
}
struct Fixture {
    _dir: tempfile::TempDir,
    manager: Manager,
}
fn auth(user: &str, version: u32) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({"userId": user,"tokens":{"account_id":"TEST_WORKSPACE","access_token":format!("TEST_ONLY_{version}"),"refresh_token":"TEST_ONLY"}, "unknown":{"preserve":[1,2,3]}})).unwrap()
}
impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let p: Arc<dyn Protector> = if cfg!(windows) {
            Arc::new(Dpapi)
        } else {
            Arc::new(TestProtector)
        };
        let manager = Manager::new(
            dir.path().join("app"),
            dir.path().join("codex"),
            dir.path().join("hub"),
            p,
        )
        .unwrap();
        manager.configure_file_storage().unwrap();
        Self { _dir: dir, manager }
    }
    fn write(&self, user: &str, version: u32) {
        fs::write(self.manager.home.join("auth.json"), auth(user, version)).unwrap();
    }
    fn read(&self) -> Vec<u8> {
        fs::read(self.manager.home.join("auth.json")).unwrap()
    }
    fn pair(&self) -> (String, String) {
        self.write("TEST_A", 1);
        let a = self.manager.import_current("Webtanan").unwrap().id;
        self.write("TEST_B", 1);
        let b = self.manager.import_current("PlayFood").unwrap().id;
        self.manager.switch(&a).unwrap();
        (a, b)
    }
}
#[test]
fn real_switch_preserves_unknown_bytes() {
    let f = Fixture::new();
    let (_, b) = f.pair();
    f.manager.switch(&b).unwrap();
    assert_eq!(f.read(), auth("TEST_B", 1));
    assert_eq!(f.manager.state().unwrap().active_profile_id, Some(b));
}

#[test]
fn disabled_profiles_keep_their_position_and_cannot_be_selected() {
    let f = Fixture::new();
    let (a, b) = f.pair();
    let before = f.read();
    f.manager.set_profile_disabled(&b, true).unwrap();
    let state = f.manager.state().unwrap();
    assert_eq!(state.profiles[1].id, b);
    assert!(state.profiles[1].disabled);
    assert!(matches!(f.manager.switch(&b), Err(Error::ProfileDisabled)));
    assert!(matches!(
        f.manager.prepare_isolated(&b),
        Err(Error::ProfileDisabled)
    ));
    assert!(matches!(
        f.manager.prepare_profile_login(&b),
        Err(Error::ProfileDisabled)
    ));
    assert!(matches!(
        f.manager
            .read_profile_usage(std::path::Path::new("unused"), &b, false),
        Err(Error::ProfileDisabled)
    ));
    assert_eq!(f.read(), before);

    f.manager.set_profile_disabled(&b, false).unwrap();
    f.manager.set_profile_disabled(&a, true).unwrap();
    assert_eq!(
        f.manager.state().unwrap().active_profile_id.as_deref(),
        Some(a.as_str())
    );
    assert_eq!(f.read(), before);
    f.manager.switch(&b).unwrap();
    assert_eq!(f.read(), auth("TEST_B", 1));
}
#[test]
fn priority_changes_are_persisted_without_switching_accounts() {
    let f = Fixture::new();
    let (a, b) = f.pair();
    let before = f.read();
    f.manager.move_profile(&b, true).unwrap();
    assert_eq!(f.manager.state().unwrap().profiles[0].id, b);
    assert_eq!(
        f.manager.state().unwrap().active_profile_id,
        Some(a.clone())
    );
    assert_eq!(f.read(), before);
    f.manager.move_profile(&b, false).unwrap();
    assert_eq!(f.manager.state().unwrap().profiles[0].id, a);
    assert!(f.manager.move_profile("not-found", true).is_err());
}

#[test]
fn legacy_automation_settings_migrate_to_quota_alerts_without_switching() {
    let f = Fixture::new();
    let (a, b) = f.pair();
    let before = f.read();
    let path = f.manager.root.join("settings.json");
    fs::write(
        &path,
        br#"{"autoSwitchEnabled":true,"notificationsEnabled":false,"smsEnabled":true,"smsFrom":"+983000505","smsRecipient":"+989120000000"}"#,
    )
    .unwrap();
    let migrated = f.manager.settings().unwrap();
    assert!(migrated.quota_alerts_enabled);
    assert!(!migrated.notifications_enabled);
    assert!(migrated.sms_enabled);
    assert_eq!(migrated.sms_recipient.as_deref(), Some("+989120000000"));
    // Test the production settings save with existing SMS configuration.
    f.manager
        .save_settings_with_sms(migrated, Some("TEST_ONLY_SMS_KEY"), false)
        .unwrap();
    let settings: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(settings["quotaAlertsEnabled"], true);
    assert!(settings.get("autoSwitchEnabled").is_none());
    let state = f.manager.state().unwrap();
    assert_eq!(state.active_profile_id.as_deref(), Some(a.as_str()));
    assert_eq!(state.profiles[1].id, b);
    assert_eq!(f.read(), before);
}

#[test]
fn legacy_disabled_automation_keeps_external_quota_alerts_off() {
    let f = Fixture::new();
    fs::write(
        f.manager.root.join("settings.json"),
        br#"{"autoSwitchEnabled":false,"smsEnabled":true}"#,
    )
    .unwrap();
    let settings = f.manager.settings().unwrap();
    assert!(!settings.quota_alerts_enabled);
    assert!(settings.sms_enabled);
}

#[test]
fn sms_key_is_encrypted_and_never_returned_or_saved_in_public_settings() {
    let f = Fixture::new();
    let mut settings = f.manager.settings().unwrap();
    settings.sms_enabled = true;
    settings.sms_from = Some("+983000505".into());
    settings.sms_recipient = Some("+989120000000".into());
    f.manager
        .save_settings_with_sms(settings.clone(), Some("TEST_ONLY_SMS_KEY"), false)
        .unwrap();
    let saved = f.manager.settings().unwrap();
    assert!(saved.sms_configured);
    assert!(
        !String::from_utf8_lossy(&fs::read(f.manager.root.join("sms-key.bin")).unwrap())
            .contains("TEST_ONLY_SMS_KEY")
    );
    assert!(!serde_json::to_string(&saved)
        .unwrap()
        .contains("TEST_ONLY_SMS_KEY"));
    assert!(!fs::read_to_string(f.manager.root.join("settings.json"))
        .unwrap()
        .contains("TEST_ONLY_SMS_KEY"));
    f.manager.save_settings(settings.clone()).unwrap();
    assert!(f.manager.settings().unwrap().sms_configured);
    settings.sms_enabled = false;
    f.manager
        .save_settings_with_sms(settings, None, true)
        .unwrap();
    assert!(!f.manager.settings().unwrap().sms_configured);
}

#[test]
fn stale_executable_override_does_not_block_saving_other_settings() {
    let f = Fixture::new();
    let mut settings = f.manager.settings().unwrap();
    settings.codex_path = Some(f.manager.root.join("old-codex.exe").display().to_string());
    assert!(matches!(
        f.manager.save_settings(settings.clone()),
        Err(Error::Executable)
    ));
    fs::write(
        f.manager.root.join("settings.json"),
        serde_json::to_vec(&settings).unwrap(),
    )
    .unwrap();
    settings.quota_alerts_enabled = true;
    f.manager.save_settings(settings).unwrap();
    assert!(f.manager.settings().unwrap().quota_alerts_enabled);
}
#[test]
fn usage_is_associated_with_the_actual_login_without_switching_it() {
    let f = Fixture::new();
    let (a, b) = f.pair();
    assert_eq!(f.manager.usage_profile_id().unwrap(), a);
    let config = fs::read(f.manager.home.join("config.toml")).unwrap();
    f.write("TEST_B", 2);
    assert_eq!(f.manager.usage_profile_id().unwrap(), b);
    assert_eq!(f.manager.state().unwrap().active_profile_id, Some(a));
    assert_eq!(f.read(), auth("TEST_B", 2));
    assert_eq!(
        fs::read(f.manager.home.join("config.toml")).unwrap(),
        config
    );
    f.write("TEST_UNKNOWN", 1);
    assert!(matches!(
        f.manager.usage_profile_id(),
        Err(Error::UnknownActive)
    ));
}
#[test]
fn refreshed_credentials_are_restored_on_later_switch() {
    let f = Fixture::new();
    let (a, b) = f.pair();
    f.manager.switch(&b).unwrap();
    f.write("TEST_B", 2);
    assert!(f.manager.sync_files(&mut HashMap::new()).unwrap());
    f.manager.switch(&a).unwrap();
    f.manager.switch(&b).unwrap();
    assert_eq!(f.read(), auth("TEST_B", 2));
}
#[test]
fn watcher_does_not_rewrite_unchanged_profile() {
    let f = Fixture::new();
    f.pair();
    f.write("TEST_A", 2);
    let mut observed = HashMap::new();
    assert!(f.manager.sync_files(&mut observed).unwrap());
    assert!(!f.manager.sync_files(&mut observed).unwrap());
}
#[test]
fn watcher_and_isolated_launch_keep_the_newest_codex_refresh() {
    let f = Fixture::new();
    let (a, b) = f.pair();
    let isolated_auth = f.manager.prepare_isolated(&a).unwrap().join("auth.json");
    let with_refresh = |version, time| {
        let mut payload: serde_json::Value =
            serde_json::from_slice(&auth("TEST_A", version)).unwrap();
        payload["last_refresh"] = serde_json::Value::String(time);
        serde_json::to_vec(&payload).unwrap()
    };
    let old = with_refresh(2, "2026-11-20T00:00:00.05Z".into());
    let fresh = with_refresh(3, "2026-11-19T21:00:00.1-03:00".into());
    fs::write(&isolated_auth, &old).unwrap();
    fs::write(f.manager.home.join("auth.json"), &fresh).unwrap();
    f.manager.sync_files(&mut HashMap::new()).unwrap();
    f.manager.switch(&b).unwrap();
    f.manager.prepare_isolated(&a).unwrap();
    assert_eq!(fs::read(isolated_auth).unwrap(), fresh);
    f.manager.switch(&a).unwrap();
    assert_eq!(f.read(), fresh);
}
#[test]
fn watcher_does_not_capture_a_different_user() {
    let f = Fixture::new();
    let (a, b) = f.pair();
    f.write("TEST_UNKNOWN", 2);
    assert!(!f.manager.sync_files(&mut HashMap::new()).unwrap());
    assert!(matches!(f.manager.switch(&b), Err(Error::UnknownActive)));
    f.write("TEST_A", 1);
    f.manager.switch(&a).unwrap();
}

#[test]
fn synthetic_profile_catalog_scale_reports_p50_p95() {
    fn add_profiles(f: &Fixture, start: usize, end: usize) {
        for index in start..end {
            f.write(&format!("SYNTHETIC_{index:03}"), index as u32);
            f.manager
                .import_current(&format!("Synthetic profile {index:03}"))
                .unwrap();
        }
    }

    fn measure_state_reads(manager: &Manager, expected: usize) -> (Duration, Duration) {
        let mut samples = Vec::with_capacity(100);
        for _ in 0..100 {
            let started = Instant::now();
            let state = manager.state().unwrap();
            samples.push(started.elapsed());

            assert_eq!(state.profiles.len(), expected);
            let unique = state
                .profiles
                .iter()
                .map(|profile| profile.id.as_str())
                .collect::<HashSet<_>>();
            assert_eq!(unique.len(), expected);
        }
        samples.sort_unstable();
        let percentile = |value: usize| {
            let index = (samples.len() * value).div_ceil(100).saturating_sub(1);
            samples[index]
        };
        (percentile(50), percentile(95))
    }

    let f = Fixture::new();
    add_profiles(&f, 0, 50);
    let (p50_50, p95_50) = measure_state_reads(&f.manager, 50);
    add_profiles(&f, 50, 100);
    let (p50_100, p95_100) = measure_state_reads(&f.manager, 100);

    let state = f.manager.state().unwrap();
    let active = state.active_profile_id.clone().unwrap();
    let auth_before = f.read();
    let reordered = state.profiles[49].id.clone();
    f.manager.move_profile(&reordered, true).unwrap();
    f.manager.set_profile_disabled(&reordered, true).unwrap();
    let updated = f.manager.state().unwrap();
    assert_eq!(updated.profiles.len(), 100);
    assert_eq!(updated.active_profile_id.as_deref(), Some(active.as_str()));
    assert!(updated
        .profiles
        .iter()
        .any(|profile| profile.id == reordered && profile.disabled));
    assert_eq!(f.read(), auth_before);

    eprintln!(
        "synthetic profile catalog state() latency: 50 profiles p50={:.3}ms p95={:.3}ms; 100 profiles p50={:.3}ms p95={:.3}ms",
        p50_50.as_secs_f64() * 1_000.0,
        p95_50.as_secs_f64() * 1_000.0,
        p50_100.as_secs_f64() * 1_000.0,
        p95_100.as_secs_f64() * 1_000.0,
    );
}
#[test]
fn watcher_preserves_a_known_login_changed_outside_the_app() {
    let f = Fixture::new();
    let (_, b) = f.pair();
    f.write("TEST_B", 2);
    assert!(f.manager.sync_files(&mut HashMap::new()).unwrap());
    let isolated = f.manager.prepare_isolated(&b).unwrap();
    assert_eq!(
        fs::read(isolated.join("auth.json")).unwrap(),
        auth("TEST_B", 2)
    );
}

#[test]
fn selecting_the_current_account_repairs_its_stale_global_copy() {
    let f = Fixture::new();
    let (a, b) = f.pair();
    f.manager.switch(&b).unwrap();
    f.manager.switch(&a).unwrap();
    let isolated = f.manager.prepare_isolated(&a).unwrap();
    let mut fresh: serde_json::Value = serde_json::from_slice(&auth("TEST_A", 2)).unwrap();
    fresh["last_refresh"] = "2026-12-01T10:00:00Z".into();
    let fresh = serde_json::to_vec(&fresh).unwrap();
    fs::write(isolated.join("auth.json"), &fresh).unwrap();

    f.manager.switch(&a).unwrap();

    assert_eq!(f.read(), fresh);
    assert_eq!(f.manager.state().unwrap().previous_profile_id, Some(b));
}
#[test]
fn before_replace_leaves_original_intact_and_recovers() {
    let f = Fixture::new();
    let (a, b) = f.pair();
    let before = f.read();
    assert!(f
        .manager
        .switch_with_fault(&b, Fault::BeforeReplace)
        .is_err());
    assert_eq!(f.read(), before);
    f.manager.recover_startup().unwrap();
    assert_eq!(f.manager.state().unwrap().active_profile_id, Some(a));
}
#[test]
fn after_replace_is_complete_and_recovers_forward() {
    let f = Fixture::new();
    let (_, b) = f.pair();
    assert!(f
        .manager
        .switch_with_fault(&b, Fault::AfterReplace)
        .is_err());
    assert_eq!(f.read(), auth("TEST_B", 1));
    f.manager.recover_startup().unwrap();
    assert_eq!(f.manager.state().unwrap().active_profile_id, Some(b));
}
#[test]
fn verification_failure_rolls_back() {
    let f = Fixture::new();
    let (a, b) = f.pair();
    assert!(matches!(
        f.manager.switch_with_fault(&b, Fault::Verification),
        Err(Error::Verification)
    ));
    assert_eq!(f.read(), auth("TEST_A", 1));
    assert_eq!(f.manager.state().unwrap().active_profile_id, Some(a));
}
#[test]
fn corrupt_target_cannot_replace_active_auth() {
    let f = Fixture::new();
    let (_, b) = f.pair();
    let before = f.read();
    fs::write(
        f.manager.root.join("vault").join(format!("{b}.bin")),
        b"CORRUPT_TEST_ONLY",
    )
    .unwrap();
    assert!(f.manager.switch(&b).is_err());
    assert_eq!(f.read(), before);
}
#[test]
fn missing_auth_is_handled() {
    let f = Fixture::new();
    assert!(f.manager.import_current("Account").is_err());
    let (_, b) = f.pair();
    fs::remove_file(f.manager.home.join("auth.json")).unwrap();
    f.manager.switch(&b).unwrap();
    assert_eq!(f.read(), auth("TEST_B", 1));
}
#[test]
fn invalid_auth_is_never_overwritten_by_switch() {
    let f = Fixture::new();
    let (_, b) = f.pair();
    fs::write(f.manager.home.join("auth.json"), b"INVALID_TEST_ONLY").unwrap();
    assert!(f.manager.switch(&b).is_err());
    assert_eq!(f.read(), b"INVALID_TEST_ONLY");
}
#[test]
fn isolated_homes_do_not_change_global_auth() {
    let f = Fixture::new();
    let (a, b) = f.pair();
    let before = f.read();
    let one = f.manager.prepare_isolated(&a).unwrap();
    let two = f.manager.prepare_isolated(&b).unwrap();
    assert_ne!(one, two);
    assert_eq!(f.read(), before);
    assert_eq!(fs::read(two.join("auth.json")).unwrap(), auth("TEST_B", 1));
}
#[test]
fn login_isolated_and_cleanup_follows_save() {
    let f = Fixture::new();
    f.pair();
    let before = f.read();
    let (id, home) = f.manager.prepare_login().unwrap();
    assert_eq!(f.read(), before);
    assert!(matches!(
        f.manager.finish_login(&id, "New"),
        Err(Error::LoginPending)
    ));
    fs::write(home.join("auth.json"), auth("TEST_NEW", 1)).unwrap();
    f.manager.finish_login(&id, "New").unwrap();
    assert!(!home.exists());
    assert_eq!(f.read(), before);
}
#[test]
fn profile_relogin_updates_only_the_matching_saved_account() {
    let f = Fixture::new();
    let (a, b) = f.pair();
    let isolated = f.manager.prepare_isolated(&a).unwrap();
    let (login_id, login_home) = f.manager.prepare_profile_login(&a).unwrap();
    fs::write(login_home.join("auth.json"), auth("TEST_A", 2)).unwrap();

    let refreshed = f.manager.finish_profile_login(&login_id, &a).unwrap();

    assert_eq!(refreshed.id, a);
    assert_eq!(
        fs::read(f.manager.home.join("auth.json")).unwrap(),
        auth("TEST_A", 2)
    );
    assert_eq!(
        fs::read(isolated.join("auth.json")).unwrap(),
        auth("TEST_A", 2)
    );
    assert!(!login_home.exists());
    f.manager.switch(&b).unwrap();
    f.manager.switch(&a).unwrap();
    assert_eq!(f.read(), auth("TEST_A", 2));
}
#[test]
fn profile_relogin_rejects_a_different_identity_without_replacing_credentials() {
    let f = Fixture::new();
    let (a, b) = f.pair();
    let (login_id, login_home) = f.manager.prepare_profile_login(&a).unwrap();
    fs::write(login_home.join("auth.json"), auth("TEST_B", 2)).unwrap();

    assert!(matches!(
        f.manager.finish_profile_login(&login_id, &a),
        Err(Error::LoginMismatch)
    ));
    f.manager.switch(&b).unwrap();
    f.manager.switch(&a).unwrap();
    assert_eq!(f.read(), auth("TEST_A", 1));
}
#[test]
fn lock_prevents_parallel_switches() {
    use fs2::FileExt;
    let f = Fixture::new();
    let (_, b) = f.pair();
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(f.manager.root.join("switch.lock"))
        .unwrap();
    lock.lock_exclusive().unwrap();
    assert!(matches!(f.manager.switch(&b), Err(Error::Busy)));
    FileExt::unlock(&lock).unwrap();
}
#[test]
fn pending_journal_blocks_a_second_transaction() {
    let f = Fixture::new();
    let (a, b) = f.pair();
    let _ = f.manager.switch_with_fault(&b, Fault::BeforeReplace);
    assert!(matches!(f.manager.switch(&a), Err(Error::Recovery)));
}
#[test]
fn storage_mode_requires_explicit_opt_in_and_keeps_config() {
    let f = Fixture::new();
    let (_, b) = f.pair();
    let config = "# TEST_COMMENT\ncli_auth_credentials_store = 'keyring'\nmodel = 'example'\n";
    fs::write(f.manager.home.join("config.toml"), config).unwrap();
    assert!(matches!(f.manager.switch(&b), Err(Error::StorageMode)));
    f.manager.configure_file_storage().unwrap();
    let new = fs::read_to_string(f.manager.home.join("config.toml")).unwrap();
    assert!(new.contains("# TEST_COMMENT"));
    assert!(new.contains("model = 'example'"));
    assert!(fs::read_dir(&f.manager.home).unwrap().flatten().any(|x| x
        .file_name()
        .to_string_lossy()
        .starts_with("config.cam-backup-")));
}
#[test]
fn names_and_profile_paths_are_validated() {
    let f = Fixture::new();
    f.write("TEST_A", 1);
    assert!(matches!(f.manager.import_current("\n"), Err(Error::Name)));
    assert!(f.manager.profile_home("../../outside").is_err());
}
#[test]
fn reset_keeps_profiles_vault_and_codex_login() {
    let f = Fixture::new();
    f.pair();
    let before = f.read();
    f.manager.reset_state().unwrap();
    assert_eq!(f.read(), before);
    assert_eq!(f.manager.state().unwrap().profiles.len(), 2);
    assert!(f.manager.state().unwrap().active_profile_id.is_none());
}
#[test]
fn redaction_and_audit_never_emit_credentials() {
    let f = Fixture::new();
    f.pair();
    account_core::audit(&f.manager.root, "access_token TEST_ONLY_SECRET", false);
    let dir = f.manager.root.join("logs");
    let entry = fs::read_dir(dir).unwrap().next().unwrap().unwrap();
    let log = fs::read_to_string(entry.path()).unwrap();
    let event: serde_json::Value = serde_json::from_str(log.lines().last().unwrap()).unwrap();
    assert_eq!(event["event"], "operation");
    let timestamp = event["time"].as_str().unwrap();
    assert_eq!(
        entry.file_name().to_str().unwrap(),
        format!("{}.jsonl", &timestamp[..10])
    );
    assert!(!log.contains("TEST_ONLY"));
    assert!(redact("Authorization: Bearer TEST_ONLY_SECRET").contains("REDACTED"));
    assert!(!redact("access_token=TEST_ONLY_SECRET").contains("TEST_ONLY_SECRET"));
    assert!(!redact("oauth_TEST_ONLY_SECRET").contains("TEST_ONLY_SECRET"));
}
#[test]
fn repair_never_overwrites_unknown_login() {
    let f = Fixture::new();
    f.pair();
    f.write("TEST_UNKNOWN", 1);
    assert!(matches!(
        f.manager.repair_active(),
        Err(Error::UnknownActive)
    ));
    assert_eq!(f.read(), auth("TEST_UNKNOWN", 1));
}
#[test]
fn repair_restores_a_corrupt_active_file() {
    let f = Fixture::new();
    f.pair();
    fs::write(f.manager.home.join("auth.json"), b"INVALID_TEST_ONLY").unwrap();
    f.manager.repair_active().unwrap();
    assert_eq!(f.read(), auth("TEST_A", 1));
}
#[test]
fn ordinary_json_is_not_a_legacy_profile_migration() {
    let f = Fixture::new();
    let user = f._dir.path().join("user");
    fs::create_dir_all(user.join(".codex-switch/maintenance/v1/cache/profiles")).unwrap();
    let report = account_core::system::diagnostics(&f.manager, &user).unwrap();
    assert!(report.legacy_maintenance_present);
    assert!(!report.legacy_profiles_present);
}
#[test]
fn unsupported_platform_vault_fails_closed() {
    if !cfg!(windows) {
        assert!(Dpapi.protect(b"TEST_ONLY").is_err());
    }
}

#[test]
fn selecting_active_profile_never_restores_an_older_vault_copy() {
    let f = Fixture::new();
    let (a, _) = f.pair();
    f.write("TEST_A", 99);
    f.manager.switch(&a).unwrap();
    assert_eq!(f.read(), auth("TEST_A", 99));
}
