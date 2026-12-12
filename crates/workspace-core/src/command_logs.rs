use crate::{reject_link, Catalog, RuntimeScope, WorkspaceError};
use profile_vault::{Dpapi, Protector};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::Serialize;
use std::time::Duration;
use std::{fs, io::ErrorKind};
use zeroize::Zeroizing;

const RETENTION_SECONDS: i64 = 7 * 24 * 60 * 60;
const RETAINED_TURNS: i64 = 24;
const MAX_COMMANDS: usize = 12;
const MAX_LOG_BYTES: usize = 128 * 1024;
const PAGE_BYTES: usize = 8 * 1024;
const ARCHIVE_NAME: &str = "command-logs.sqlite3";

pub struct RetainedCommandLog {
    pub id: String,
    pub name: Option<String>,
    pub text: String,
    pub exit_code: Option<i32>,
    pub partial: bool,
    pub redacted: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredCommandLog {
    intent: String,
    id: String,
    name: Option<String>,
    exit_code: Option<i32>,
    partial: bool,
    redacted: bool,
    captured_at: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandLogPage {
    text: String,
    next_offset: Option<usize>,
}

impl Catalog {
    pub fn prune_command_logs(&self) -> Result<(), WorkspaceError> {
        reject_link(&self.root)?;
        match fs::symlink_metadata(self.root.join(ARCHIVE_NAME)) {
            Ok(metadata) if metadata.is_file() => trim_logs(&self.command_log_database()?),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            _ => Err(WorkspaceError::Storage),
        }
    }

    pub fn save_command_logs(
        &self,
        scope: &RuntimeScope,
        intent: i64,
        logs: &[RetainedCommandLog],
    ) -> Result<(), WorkspaceError> {
        if logs.is_empty() {
            return Ok(());
        }
        let thread: String = self.connect()?.query_row(
            "SELECT native_thread_id FROM turn_intents
             WHERE id = ?1 AND scope_id = ?2 AND native_turn_id IS NOT NULL",
            params![intent, scope.id],
            |row| row.get(0),
        )?;
        if logs.len() > MAX_COMMANDS || !valid_id(&thread) {
            return Err(WorkspaceError::Storage);
        }
        let mut connection = self.command_log_database()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        for log in logs {
            if !valid_id(&log.id)
                || log.text.len() > MAX_LOG_BYTES
                || log.name.as_ref().is_some_and(|name| name.len() > 1024)
            {
                return Err(WorkspaceError::Storage);
            }
            let key = archive_key(&scope.id, &thread, intent, &log.id);
            let label = log
                .name
                .as_deref()
                .map(|name| protect(&format!("{key}label\0"), name))
                .transpose()?;
            let output = protect(&format!("{key}output\0"), &log.text)?;
            transaction.execute(
                "INSERT INTO command_logs
                 (scope_id, thread_id, intent, command_id, label, output, exit_code, partial, redacted)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT(scope_id, intent, command_id) DO NOTHING",
                params![scope.id, thread, intent, log.id, label, output, log.exit_code, log.partial, log.redacted],
            )?;
        }
        trim_logs(&transaction)?;
        transaction.commit()?;
        Ok(())
    }

    pub fn list_command_logs(
        &self,
        scope: &RuntimeScope,
        thread: &str,
    ) -> Result<Vec<StoredCommandLog>, WorkspaceError> {
        self.check_log_thread(scope, thread)?;
        let connection = self.command_log_database()?;
        trim_logs(&connection)?;
        let mut query = connection.prepare(
            "SELECT intent, command_id, label, exit_code, partial, redacted, captured_at
             FROM command_logs WHERE scope_id = ?1 AND thread_id = ?2
             ORDER BY intent DESC, rowid ASC",
        )?;
        let mut rows = query.query(params![scope.id, thread])?;
        let mut logs = Vec::new();
        while let Some(row) = rows.next()? {
            let intent: i64 = row.get(0)?;
            let id: String = row.get(1)?;
            let label: Option<Vec<u8>> = row.get(2)?;
            let name = label
                .map(|encrypted| {
                    let key = archive_key(&scope.id, thread, intent, &id);
                    let bytes = unprotect(&encrypted)?;
                    Ok::<_, WorkspaceError>(decoded(&format!("{key}label\0"), &bytes)?.to_owned())
                })
                .transpose()?;
            logs.push(StoredCommandLog {
                intent: intent.to_string(),
                id,
                name,
                exit_code: row.get(3)?,
                partial: row.get(4)?,
                redacted: row.get(5)?,
                captured_at: row.get(6)?,
            });
        }
        Ok(logs)
    }

    pub fn read_command_log(
        &self,
        scope: &RuntimeScope,
        thread: &str,
        intent: &str,
        command_id: &str,
        offset: usize,
    ) -> Result<CommandLogPage, WorkspaceError> {
        self.check_log_thread(scope, thread)?;
        let intent: i64 = intent.parse().map_err(|_| WorkspaceError::Storage)?;
        if intent <= 0 || !valid_id(command_id) || offset > MAX_LOG_BYTES {
            return Err(WorkspaceError::Storage);
        }
        let connection = self.command_log_database()?;
        trim_logs(&connection)?;
        let encrypted: Vec<u8> = connection
            .query_row(
                "SELECT output FROM command_logs
             WHERE scope_id = ?1 AND thread_id = ?2 AND intent = ?3 AND command_id = ?4",
                params![scope.id, thread, intent, command_id],
                |row| row.get(0),
            )
            .optional()?
            .ok_or(WorkspaceError::Storage)?;
        let key = archive_key(&scope.id, thread, intent, command_id);
        let bytes = unprotect(&encrypted)?;
        let output_key = format!("{key}output\0");
        let text = decoded(&output_key, &bytes)?;
        if !text.is_char_boundary(offset) {
            return Err(WorkspaceError::Storage);
        }
        let mut end = offset.saturating_add(PAGE_BYTES).min(text.len());
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        Ok(CommandLogPage {
            text: text[offset..end].to_owned(),
            next_offset: (end < text.len()).then_some(end),
        })
    }

    fn check_log_thread(&self, scope: &RuntimeScope, thread: &str) -> Result<(), WorkspaceError> {
        if !valid_id(thread) || !self.owned_threads(scope, [thread])?.contains(thread) {
            return Err(WorkspaceError::Storage);
        }
        Ok(())
    }

    fn command_log_database(&self) -> Result<Connection, WorkspaceError> {
        let path = self.root.join(ARCHIVE_NAME);
        reject_link(&path)?;
        for sidecar in [
            "command-logs.sqlite3-journal",
            "command-logs.sqlite3-shm",
            "command-logs.sqlite3-wal",
        ] {
            reject_link(&self.root.join(sidecar))?;
        }
        let connection = Connection::open(path)?;
        connection.busy_timeout(Duration::from_secs(3))?;
        connection.execute_batch(
            "PRAGMA secure_delete = ON;
             CREATE TABLE IF NOT EXISTS command_logs (
                scope_id TEXT NOT NULL, thread_id TEXT NOT NULL, intent INTEGER NOT NULL,
                command_id TEXT NOT NULL, label BLOB, output BLOB NOT NULL,
                exit_code INTEGER, partial INTEGER NOT NULL, redacted INTEGER NOT NULL,
                captured_at INTEGER NOT NULL DEFAULT (unixepoch()),
                PRIMARY KEY (scope_id, intent, command_id)
             );",
        )?;
        Ok(connection)
    }
}

fn trim_logs(connection: &Connection) -> Result<(), WorkspaceError> {
    connection.execute(
        "DELETE FROM command_logs
         WHERE captured_at <= unixepoch() - ?1 OR intent IN
         (SELECT DISTINCT intent FROM command_logs ORDER BY intent DESC LIMIT -1 OFFSET ?2)",
        params![RETENTION_SECONDS, RETAINED_TURNS],
    )?;
    Ok(())
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

fn archive_key(scope: &str, thread: &str, intent: i64, command_id: &str) -> String {
    format!("{scope}/{thread}/{intent}/{command_id}\0")
}

fn protect(key: &str, text: &str) -> Result<Vec<u8>, WorkspaceError> {
    let mut plain = Zeroizing::new(Vec::with_capacity(key.len() + text.len()));
    plain.extend_from_slice(key.as_bytes());
    plain.extend_from_slice(text.as_bytes());
    Dpapi.protect(&plain).map_err(|_| WorkspaceError::Storage)
}

fn unprotect(encrypted: &[u8]) -> Result<Zeroizing<Vec<u8>>, WorkspaceError> {
    if encrypted.len() > MAX_LOG_BYTES + 2048 {
        return Err(WorkspaceError::Storage);
    }
    Dpapi
        .unprotect(encrypted)
        .map_err(|_| WorkspaceError::Storage)
}

fn decoded<'a>(key: &str, bytes: &'a [u8]) -> Result<&'a str, WorkspaceError> {
    std::str::from_utf8(bytes)
        .ok()
        .and_then(|plain| plain.strip_prefix(key))
        .ok_or(WorkspaceError::Storage)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::fs;

    fn turn(catalog: &Catalog, scope: &RuntimeScope) -> i64 {
        let intent = catalog.record_turn_intent(scope).unwrap();
        catalog.bind_turn_thread(intent, "thread-fixture").unwrap();
        catalog.bind_native_turn(intent, "turn-fixture").unwrap();
        intent
    }

    #[test]
    fn retained_command_logs_are_encrypted_paged_and_scoped_after_reopen() {
        let scratch = tempfile::tempdir().unwrap();
        let app_data = scratch.path().join("app");
        let project_path = scratch.path().join("project");
        fs::create_dir(&project_path).unwrap();
        let catalog = Catalog::new(&app_data);
        let project = catalog.add_folder(&project_path).unwrap().project;
        let a = catalog
            .authorize_scope(&project.id, &uuid::Uuid::new_v4().to_string())
            .unwrap();
        let b = catalog
            .authorize_scope(&project.id, &uuid::Uuid::new_v4().to_string())
            .unwrap();
        let intent = turn(&catalog, &a);
        turn(&catalog, &b);
        let source = format!("{}بازخوانی محلی\n", "x".repeat(PAGE_BYTES - 1));
        catalog
            .save_command_logs(
                &a,
                intent,
                &[RetainedCommandLog {
                    id: "command-fixture".into(),
                    name: Some("fixture runner".into()),
                    text: source.clone(),
                    exit_code: Some(7),
                    partial: false,
                    redacted: true,
                }],
            )
            .unwrap();
        assert!(!fs::read(catalog.root.join(ARCHIVE_NAME))
            .unwrap()
            .windows(b"fixture runner".len())
            .any(|window| window == b"fixture runner"));
        let catalog = Catalog::new(&app_data);
        let saved = catalog.list_command_logs(&a, "thread-fixture").unwrap();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].name.as_deref(), Some("fixture runner"));
        assert_eq!(saved[0].exit_code, Some(7));
        assert!(saved[0].redacted && !saved[0].partial);
        let page = catalog
            .read_command_log(&a, "thread-fixture", &saved[0].intent, &saved[0].id, 0)
            .unwrap();
        assert_eq!(page.next_offset, Some(PAGE_BYTES - 1));
        let rest = catalog
            .read_command_log(
                &a,
                "thread-fixture",
                &saved[0].intent,
                &saved[0].id,
                page.next_offset.unwrap(),
            )
            .unwrap();
        assert_eq!(
            format!("{}{rest_text}", page.text, rest_text = rest.text),
            source
        );
        assert_eq!(rest.next_offset, None);
        assert!(catalog
            .list_command_logs(&b, "thread-fixture")
            .unwrap()
            .is_empty());
        assert!(catalog
            .read_command_log(&b, "thread-fixture", &saved[0].intent, &saved[0].id, 0)
            .is_err());
        assert!(catalog
            .read_command_log(
                &a,
                "thread-fixture",
                &saved[0].intent,
                &saved[0].id,
                PAGE_BYTES
            )
            .is_err());
        catalog
            .command_log_database()
            .unwrap()
            .execute("UPDATE command_logs SET captured_at = 0", [])
            .unwrap();
        catalog.prune_command_logs().unwrap();
        let remaining: i64 = catalog
            .command_log_database()
            .unwrap()
            .query_row("SELECT count(*) FROM command_logs", [], |row| row.get(0))
            .unwrap();
        assert_eq!(remaining, 0);
        assert!(catalog
            .list_command_logs(&a, "thread-fixture")
            .unwrap()
            .is_empty());
    }
}
