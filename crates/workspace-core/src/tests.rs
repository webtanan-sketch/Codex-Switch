use super::*;
use std::sync::{Arc, Barrier};

fn folder(temp: &tempfile::TempDir, name: &str) -> PathBuf {
    let path = temp.path().join(name);
    fs::create_dir_all(&path).unwrap();
    path
}

#[test]
fn recent_projects_survive_reopening_in_most_recent_order() {
    let temp = tempfile::tempdir().unwrap();
    let first = folder(&temp, "پروژهٔ فارسی");
    let second = folder(&temp, "Another project");
    let catalog = Catalog::new(temp.path());
    let a = catalog.add_folder(&first).unwrap().project;
    let b = catalog.add_folder(&second).unwrap().project;
    assert_eq!(catalog.recent().unwrap()[0], b);
    let reopened = Catalog::new(temp.path());
    assert_eq!(reopened.open_recent(&a.id).unwrap().project, a);
    assert_eq!(reopened.recent().unwrap(), vec![a, b]);
}

#[test]
fn opening_a_folder_twice_keeps_the_same_project_identity() {
    let temp = tempfile::tempdir().unwrap();
    let repo = folder(&temp, "demo");
    let catalog = Catalog::new(temp.path());
    let a = catalog.add_folder(&repo).unwrap().project;
    let b = catalog.add_folder(&repo.join(".")).unwrap().project;
    assert_eq!(a, b);
    assert_eq!(catalog.recent().unwrap().len(), 1);
}

#[test]
fn token_ledger_migrates_v5_and_only_updates_the_scoped_acknowledged_turn() {
    let temp = tempfile::tempdir().unwrap();
    let catalog = Catalog::new(temp.path());
    let project = catalog
        .add_folder(&folder(&temp, "project"))
        .unwrap()
        .project;
    let owner = catalog
        .authorize_scope(&project.id, &Uuid::new_v4().to_string())
        .unwrap();
    let other = catalog
        .authorize_scope(&project.id, &Uuid::new_v4().to_string())
        .unwrap();
    let intent = catalog.record_turn_intent(&owner).unwrap();
    catalog.bind_turn_thread(intent, "thread-fixture").unwrap();
    catalog
        .connect()
        .unwrap()
        .execute_batch("DROP TRIGGER studio_workflow_stage_revision; DROP TRIGGER studio_workflow_stage_deleted; DROP TABLE studio_workflow_stage_links; DROP TABLE studio_workflow_runs; DROP TABLE studio_project_memory; DROP TABLE studio_workflow_handoffs; DROP TABLE studio_workflow_plans; DROP TABLE studio_deferred_drafts; DROP TABLE studio_steer_intents; DROP TABLE project_default_profiles; DROP TABLE studio_turn_usage; PRAGMA user_version = 5;")
        .unwrap();
    let catalog = Catalog::new(temp.path());
    assert!(catalog
        .token_ledger(&owner, Some("thread-fixture"))
        .unwrap()
        .recent
        .is_empty());
    let record = |measured: Option<i64>| TurnTokenRecord {
        model: "fixture-model",
        turn: measured.map(|total_tokens| TokenTally {
            input_tokens: total_tokens,
            total_tokens,
            ..TokenTally::default()
        }),
        thread_tokens: 300,
        budget_tokens: Some(100),
    };
    assert!(catalog
        .record_codex_usage(&owner, intent, record(Some(20)))
        .is_err());
    catalog.bind_native_turn(intent, "turn-fixture").unwrap();
    assert!(catalog
        .record_codex_usage(&other, intent, record(Some(20)))
        .is_err());
    catalog
        .record_codex_usage(&owner, intent, record(Some(20)))
        .unwrap();
    catalog
        .record_codex_usage(&owner, intent, record(Some(30)))
        .unwrap();
    catalog.finish_turn_intent(intent, "completed").unwrap();
    assert!(catalog
        .record_codex_usage(&owner, intent, record(Some(50)))
        .is_err());

    let second = catalog.record_turn_intent(&owner).unwrap();
    catalog.bind_turn_thread(second, "other-thread").unwrap();
    catalog.bind_native_turn(second, "another-turn").unwrap();
    catalog
        .record_codex_usage(&owner, second, record(None))
        .unwrap();
    let report = Catalog::new(temp.path())
        .token_ledger(&owner, None)
        .unwrap();
    assert_eq!(report.project.recorded_turns, 2);
    assert_eq!(report.project.measured_turns, 1);
    assert_eq!(report.project.total_tokens, Some(30));
    assert_eq!(report.recent.len(), 2);
    assert!(report.recent[0].turn.is_none());
    assert_eq!(report.recent[1].turn.unwrap().total_tokens, 30);
    assert_eq!(report.recent[1].thread_tokens, 300);
    let selected = catalog
        .token_ledger(&owner, Some("thread-fixture"))
        .unwrap();
    assert_eq!(selected.thread.unwrap().total_tokens, Some(30));
    assert_eq!(selected.recent.len(), 1);
    assert!(catalog
        .token_ledger(&other, None)
        .unwrap()
        .recent
        .is_empty());
}

#[test]
fn turn_intent_survives_reopen_and_never_automatically_replays() {
    let temp = tempfile::tempdir().unwrap();
    let catalog = Catalog::new(temp.path());
    let project = catalog
        .add_folder(&folder(&temp, "project"))
        .unwrap()
        .project;
    let profile = Uuid::new_v4().to_string();
    let scope = catalog.authorize_scope(&project.id, &profile).unwrap();
    let intent = catalog.record_turn_intent(&scope).unwrap();
    catalog.bind_turn_thread(intent, "thread-fixture").unwrap();
    catalog
        .connect()
        .unwrap()
        .execute_batch(
            "DROP TRIGGER studio_workflow_stage_revision; DROP TRIGGER studio_workflow_stage_deleted; DROP TABLE studio_workflow_stage_links; DROP TABLE studio_workflow_runs; DROP TABLE studio_project_memory; DROP TABLE studio_workflow_handoffs; DROP TABLE studio_workflow_plans; DROP TABLE studio_deferred_drafts; DROP TABLE studio_steer_intents; DROP TABLE project_default_profiles; DROP TABLE studio_turn_usage;
         DROP INDEX turn_intents_thread;
         ALTER TABLE turn_intents DROP COLUMN native_turn_id;
         DROP TABLE studio_draft_attachments;
         DROP TABLE studio_drafts;
         PRAGMA user_version = 3;",
        )
        .unwrap();
    let reopened = Catalog::new(temp.path());
    let read = || {
        reopened.connect().unwrap().query_row(
        "SELECT scope_id, native_thread_id, finished_status FROM turn_intents WHERE id = ?1",
        [intent], |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?, row.get::<_, Option<String>>(2)?)),
    ).unwrap()
    };
    assert_eq!(
        read(),
        (scope.id.clone(), Some("thread-fixture".into()), None)
    );
    assert!(reopened.bind_turn_thread(intent, "other-thread").is_err());
    reopened.bind_native_turn(intent, "turn-fixture").unwrap();
    assert!(reopened.bind_native_turn(intent, "other-turn").is_err());
    let other_scope = reopened
        .authorize_scope(&project.id, &Uuid::new_v4().to_string())
        .unwrap();
    assert!(reopened
        .owned_threads(&other_scope, ["thread-fixture"])
        .unwrap()
        .is_empty());
    let other_project = reopened
        .add_folder(&folder(&temp, "other project"))
        .unwrap()
        .project;
    let other_project_scope = reopened
        .authorize_scope(&other_project.id, &profile)
        .unwrap();
    assert!(reopened
        .owned_threads(&other_project_scope, ["thread-fixture"])
        .unwrap()
        .is_empty());
    let owned = reopened
        .owned_threads(&scope, ["thread-fixture", "other-thread"])
        .unwrap();
    assert_eq!(
        owned,
        std::collections::HashSet::from(["thread-fixture".to_owned()])
    );
    assert_eq!(
        read(),
        (scope.id.clone(), Some("thread-fixture".into()), None)
    );
    reopened.finish_turn_intent(intent, "interrupted").unwrap();
    assert!(reopened.finish_turn_intent(intent, "completed").is_err());
    assert_eq!(
        read(),
        (
            scope.id,
            Some("thread-fixture".into()),
            Some("interrupted".into())
        )
    );
    let native_turn: String = reopened
        .connect()
        .unwrap()
        .query_row(
            "SELECT native_turn_id FROM turn_intents WHERE id = ?1",
            [intent],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(native_turn, "turn-fixture");
}

#[test]
fn pending_turn_recovery_is_scope_bound_and_review_does_not_claim_success() {
    let temp = tempfile::tempdir().unwrap();
    let catalog = Catalog::new(temp.path());
    let project = catalog
        .add_folder(&folder(&temp, "project"))
        .unwrap()
        .project;
    let owner_profile = Uuid::new_v4().to_string();
    let owner = catalog
        .authorize_scope(&project.id, &owner_profile)
        .unwrap();
    let other_profile = catalog
        .authorize_scope(&project.id, &Uuid::new_v4().to_string())
        .unwrap();
    let other_project = catalog
        .add_folder(&folder(&temp, "other project"))
        .unwrap()
        .project;
    let other_project_scope = catalog
        .authorize_scope(&other_project.id, &owner_profile)
        .unwrap();

    let interrupted = catalog.record_turn_intent(&owner).unwrap();
    catalog
        .bind_turn_thread(interrupted, "thread-interrupted")
        .unwrap();
    catalog
        .bind_native_turn(interrupted, "turn-interrupted")
        .unwrap();
    let active = catalog.record_turn_intent(&owner).unwrap();
    let completed = catalog.record_turn_intent(&owner).unwrap();
    catalog.finish_turn_intent(completed, "completed").unwrap();
    let another_profile = catalog.record_turn_intent(&other_profile).unwrap();
    let another_project = catalog.record_turn_intent(&other_project_scope).unwrap();

    let pending = catalog
        .pending_turn_recoveries(&owner, Some(active))
        .unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].intent_id, interrupted.to_string());
    assert_eq!(
        pending[0].native_thread_id.as_deref(),
        Some("thread-interrupted")
    );
    assert_eq!(
        pending[0].native_turn_id.as_deref(),
        Some("turn-interrupted")
    );
    assert!(catalog
        .pending_turn_recoveries(&other_profile, None)
        .unwrap()
        .iter()
        .any(|turn| turn.intent_id == another_profile.to_string()));
    assert!(catalog
        .pending_turn_recoveries(&other_project_scope, None)
        .unwrap()
        .iter()
        .any(|turn| turn.intent_id == another_project.to_string()));

    catalog
        .mark_turn_recovery_reviewed(&owner, interrupted)
        .unwrap();
    assert!(catalog
        .pending_turn_recoveries(&owner, Some(active))
        .unwrap()
        .is_empty());
    assert!(catalog
        .mark_turn_recovery_reviewed(&owner, interrupted)
        .is_err());
    assert!(catalog
        .mark_turn_recovery_reviewed(&other_profile, active)
        .is_err());
    let status: String = catalog
        .connect()
        .unwrap()
        .query_row(
            "SELECT finished_status FROM turn_intents WHERE id = ?1",
            [interrupted],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(status, "recovery-reviewed");
}

#[test]
fn v1_catalog_keeps_recent_projects_and_requires_new_scope_consent() {
    let temp = tempfile::tempdir().unwrap();
    let catalog = Catalog::new(temp.path());
    let first = catalog.add_folder(&folder(&temp, "first")).unwrap().project;
    let second = catalog
        .add_folder(&folder(&temp, "second"))
        .unwrap()
        .project;
    let connection = catalog.connect().unwrap();
    connection
        .execute_batch(
            "DROP TRIGGER studio_workflow_stage_revision; DROP TRIGGER studio_workflow_stage_deleted; DROP TABLE studio_workflow_stage_links; DROP TABLE studio_workflow_runs; DROP TABLE studio_project_memory; DROP TABLE studio_workflow_handoffs; DROP TABLE studio_workflow_plans; DROP TABLE studio_deferred_drafts; DROP TABLE studio_steer_intents; DROP TABLE project_default_profiles; DROP TABLE studio_turn_usage; DROP TABLE studio_draft_attachments; DROP TABLE studio_drafts;
             DROP TABLE turn_intents; DROP TABLE runtime_scopes; PRAGMA user_version = 1;",
        )
        .unwrap();
    drop(connection);

    let profile = Uuid::new_v4().to_string();
    assert!(catalog
        .authorized_scope(&first.id, &profile)
        .unwrap()
        .is_none());
    let scope = catalog.authorize_scope(&first.id, &profile).unwrap();
    assert_eq!(catalog.recent().unwrap(), vec![second, first]);
    assert_eq!(
        catalog
            .connect()
            .unwrap()
            .pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
            .unwrap(),
        SCHEMA_VERSION
    );
    assert!(!scope.home.join("auth.json").exists());
}

#[test]
fn scope_is_stable_and_its_private_home_is_per_profile() {
    let temp = tempfile::tempdir().unwrap();
    let catalog = Catalog::new(temp.path());
    let first = catalog.add_folder(&folder(&temp, "first")).unwrap().project;
    let second = catalog
        .add_folder(&folder(&temp, "second"))
        .unwrap()
        .project;
    let profile = Uuid::new_v4().to_string();
    let other = Uuid::new_v4().to_string();
    let scope = catalog.authorize_scope(&first.id, &profile).unwrap();
    assert!(catalog
        .authorized_scope(&second.id, &profile)
        .unwrap()
        .is_none());
    assert_eq!(
        catalog.authorize_scope(&first.id, &profile).unwrap().id,
        scope.id
    );
    let same_account = catalog.authorize_scope(&second.id, &profile).unwrap();
    assert_eq!(same_account.home, scope.home);
    assert_ne!(same_account.id, scope.id);
    assert_ne!(
        catalog.authorize_scope(&first.id, &other).unwrap().home,
        scope.home
    );
    assert_eq!(
        catalog
            .authorize_scope(&first.id, "../outside")
            .unwrap_err(),
        WorkspaceError::InvalidProfile
    );
    fs::rename(&scope.project_folder, temp.path().join("moved")).unwrap();
    assert_eq!(
        catalog.authorized_scope(&first.id, &profile).unwrap_err(),
        WorkspaceError::Folder
    );
    assert!(catalog
        .authorized_scope(&second.id, &profile)
        .unwrap()
        .is_some());
}

#[test]
fn scope_auth_matches_user_and_workspace_without_copying_credentials() {
    fn payload(user: &str, workspace: &str) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({
            "userId": user,
            "tokens": { "account_id": workspace, "access_token": "fixture", "refresh_token": "fixture" }
        })).unwrap()
    }

    let temp = tempfile::tempdir().unwrap();
    let catalog = Catalog::new(temp.path());
    let project = catalog
        .add_folder(&folder(&temp, "project"))
        .unwrap()
        .project;
    let profile = Uuid::new_v4().to_string();
    let scope = catalog.authorize_scope(&project.id, &profile).unwrap();
    let identity = codex_auth::AuthPayload::parse(payload("fixture-user", "fixture-workspace"))
        .unwrap()
        .identity;
    assert_eq!(
        scope.account_status(&identity.fingerprint).unwrap(),
        AccountStatus::SignedOut
    );
    let file = scope.home.join("auth.json");
    for (bytes, expected) in [
        (b"malformed".to_vec(), AccountStatus::InvalidCredentials),
        (
            vec![b' '; 1024 * 1024 + 128],
            AccountStatus::InvalidCredentials,
        ),
        (
            payload("other-user", "fixture-workspace"),
            AccountStatus::IdentityMismatch,
        ),
        (
            payload("fixture-user", "other-workspace"),
            AccountStatus::IdentityMismatch,
        ),
        (
            payload("fixture-user", "fixture-workspace"),
            AccountStatus::Ready,
        ),
    ] {
        fs::write(&file, &bytes).unwrap();
        assert_eq!(
            scope.account_status(&identity.fingerprint).unwrap(),
            expected
        );
        assert_eq!(fs::read(&file).unwrap(), bytes);
    }
}

#[test]
fn relative_files_and_missing_folders_are_rejected_without_losing_recent_entries() {
    let temp = tempfile::tempdir().unwrap();
    let catalog = Catalog::new(temp.path());
    let project = folder(&temp, "project");
    let saved = catalog.add_folder(&project).unwrap().project;
    fs::rename(project, temp.path().join("moved")).unwrap();
    let file = temp.path().join("file");
    fs::write(&file, "").unwrap();
    assert_eq!(
        catalog.add_folder(Path::new(".")).unwrap_err(),
        WorkspaceError::Folder
    );
    assert_eq!(
        catalog.add_folder(&file).unwrap_err(),
        WorkspaceError::Folder
    );
    assert_eq!(
        catalog.open_recent(&saved.id).unwrap_err(),
        WorkspaceError::Folder
    );
    assert_eq!(
        catalog.open_recent("not-an-id").unwrap_err(),
        WorkspaceError::UnknownProject
    );
    assert_eq!(catalog.recent().unwrap(), vec![saved]);
}

#[test]
fn reads_git_root_and_branch_without_opening_linked_worktree_pointers() {
    let temp = tempfile::tempdir().unwrap();
    let repo = folder(&temp, "project");
    let git = repo.join(".git");
    fs::create_dir(&git).unwrap();
    fs::write(git.join("HEAD"), "ref: refs/heads/feature/فارسی\r\n").unwrap();
    let child = repo.join("src");
    fs::create_dir(&child).unwrap();
    let catalog = Catalog::new(temp.path());
    let repo_project = catalog.add_folder(&repo).unwrap().project;
    let source = catalog.add_folder(&child).unwrap();
    let info = source.git.unwrap();
    assert_eq!(info.root, repo_project.path);
    assert_eq!(info.branch.as_deref(), Some("feature/فارسی"));
    assert!(!info.linked);

    let plain = folder(&temp, "plain");
    assert!(catalog.add_folder(&plain).unwrap().git.is_none());
    fs::write(plain.join(".git"), "gitdir: ../project/.git").unwrap();
    let linked = catalog.add_folder(&plain).unwrap().git.unwrap();
    assert_eq!(linked.branch, None);
    assert!(linked.linked);
}

#[test]
fn rejects_unknown_schema_without_replacing_the_database() {
    let temp = tempfile::tempdir().unwrap();
    let catalog = Catalog::new(temp.path());
    let connection = catalog.connect().unwrap();
    connection
        .pragma_update(None, "user_version", SCHEMA_VERSION + 1)
        .unwrap();
    assert_eq!(catalog.recent().unwrap_err(), WorkspaceError::Schema);
    let version: i64 = connection
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert_eq!(version, SCHEMA_VERSION + 1);
}

#[test]
fn corrupt_catalog_is_preserved_for_recovery() {
    let temp = tempfile::tempdir().unwrap();
    let catalog = Catalog::new(temp.path());
    fs::create_dir(&catalog.root).unwrap();
    let database = catalog.root.join("studio.sqlite3");
    let contents = b"corrupt fixture";
    fs::write(&database, contents).unwrap();
    assert_eq!(catalog.recent().unwrap_err(), WorkspaceError::Storage);
    assert_eq!(fs::read(database).unwrap(), contents);
}

#[test]
fn concurrent_adds_use_one_saved_row_for_the_same_folder() {
    let temp = tempfile::tempdir().unwrap();
    let project = folder(&temp, "shared");
    let catalog = Catalog::new(temp.path());
    catalog.recent().unwrap();
    let root = temp.path().to_owned();
    let start = Arc::new(Barrier::new(2));
    let workers: Vec<_> = (0..2)
        .map(|_| {
            let (root, project, start) = (root.clone(), project.clone(), start.clone());
            std::thread::spawn(move || {
                start.wait();
                Catalog::new(&root).add_folder(&project).unwrap().project
            })
        })
        .collect();
    let projects: Vec<_> = workers
        .into_iter()
        .map(|worker| worker.join().unwrap())
        .collect();
    assert_eq!(projects[0], projects[1]);
    assert_eq!(
        catalog.recent().unwrap(),
        vec![projects.into_iter().next().unwrap()]
    );
}

#[cfg(windows)]
#[test]
fn rejects_network_paths_and_returns_a_readable_drive_path() {
    assert!(!local_absolute_path(Path::new(r"\\server\share\demo")));
    assert!(!local_absolute_path(Path::new(
        r"\\?\UNC\server\share\demo"
    )));
    assert_eq!(display_path(r"\\?\D:\Projects\نمونه"), r"D:\Projects\نمونه");
}

#[cfg(windows)]
#[test]
fn reopens_an_extended_length_path() {
    let temp = tempfile::tempdir().unwrap();
    let mut folder = fs::canonicalize(temp.path()).unwrap();
    for _ in 0..5 {
        folder.push("abcdefghij".repeat(7));
    }
    fs::create_dir_all(&folder).unwrap();
    let catalog = Catalog::new(temp.path());
    let project = catalog.add_folder(&folder).unwrap().project;
    assert!(project.path.len() > 260);
    assert_eq!(catalog.open_recent(&project.id).unwrap().project, project);
}

#[cfg(unix)]
#[test]
fn refuses_to_retarget_a_saved_path_through_a_replacement_symlink() {
    let temp = tempfile::tempdir().unwrap();
    let catalog = Catalog::new(temp.path());
    let first = folder(&temp, "first");
    let second = folder(&temp, "second");
    let saved = catalog.add_folder(&first).unwrap().project;
    fs::rename(&first, temp.path().join("moved")).unwrap();
    std::os::unix::fs::symlink(second, first).unwrap();
    assert_eq!(
        catalog.open_recent(&saved.id).unwrap_err(),
        WorkspaceError::Moved
    );
}

#[test]
fn project_default_requires_consent_and_survives_reopen_without_moving_threads() {
    let temp = tempfile::tempdir().unwrap();
    let catalog = Catalog::new(temp.path());
    let a = catalog.add_folder(&folder(&temp, "a")).unwrap().project;
    let b = catalog.add_folder(&folder(&temp, "b")).unwrap().project;
    let first = Uuid::new_v4().to_string();
    let second = Uuid::new_v4().to_string();
    assert_eq!(catalog.project_default_profile(&a.id).unwrap(), None);
    assert!(!catalog.remember_project_profile(&a.id, &first).unwrap());
    let scope = catalog.authorize_scope(&a.id, &first).unwrap();
    let intent = catalog.record_turn_intent(&scope).unwrap();
    catalog.bind_turn_thread(intent, "owned-thread").unwrap();
    assert!(catalog.remember_project_profile(&a.id, &first).unwrap());
    assert!(!catalog.remember_project_profile(&a.id, &second).unwrap());
    catalog.authorize_scope(&b.id, &second).unwrap();
    assert!(catalog.remember_project_profile(&b.id, &second).unwrap());
    let reopened = Catalog::new(temp.path());
    assert_eq!(
        reopened.project_default_profile(&a.id).unwrap(),
        Some(first.clone())
    );
    assert_eq!(
        reopened.project_default_profile(&b.id).unwrap(),
        Some(second.clone())
    );
    let other = reopened.authorize_scope(&a.id, &second).unwrap();
    assert!(reopened.remember_project_profile(&a.id, &second).unwrap());
    assert!(reopened
        .owned_threads(&other, ["owned-thread"])
        .unwrap()
        .is_empty());
    assert!(reopened
        .owned_threads(&scope, ["owned-thread"])
        .unwrap()
        .contains("owned-thread"));
    assert_eq!(
        reopened.project_default_profile(&a.id).unwrap(),
        Some(second)
    );
}

#[test]
fn v6_migration_restores_only_unambiguous_previously_authorized_project() {
    let temp = tempfile::tempdir().unwrap();
    let catalog = Catalog::new(temp.path());
    let a = catalog.add_folder(&folder(&temp, "a")).unwrap().project;
    let b = catalog.add_folder(&folder(&temp, "b")).unwrap().project;
    let c = catalog.add_folder(&folder(&temp, "c")).unwrap().project;
    let first = Uuid::new_v4().to_string();
    let second = Uuid::new_v4().to_string();
    catalog.authorize_scope(&a.id, &first).unwrap();
    catalog.authorize_scope(&b.id, &first).unwrap();
    catalog.authorize_scope(&b.id, &second).unwrap();
    catalog.connect().unwrap().execute_batch(
        "DROP TRIGGER studio_workflow_stage_revision; DROP TRIGGER studio_workflow_stage_deleted; DROP TABLE studio_workflow_stage_links; DROP TABLE studio_workflow_runs; DROP TABLE studio_project_memory; DROP TABLE studio_workflow_handoffs; DROP TABLE studio_workflow_plans; DROP TABLE studio_deferred_drafts; DROP TABLE studio_steer_intents; DROP TABLE project_default_profiles; PRAGMA user_version = 6;",
    ).unwrap();
    let reopened = Catalog::new(temp.path());
    assert_eq!(
        reopened.project_default_profile(&a.id).unwrap(),
        Some(first)
    );
    assert_eq!(reopened.project_default_profile(&b.id).unwrap(), None);
    assert_eq!(reopened.project_default_profile(&c.id).unwrap(), None);
}
