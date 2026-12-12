use super::{project_folder, project_id, reject_link, Catalog, WorkspaceError};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use std::{
    collections::HashSet,
    fs::File,
    io::{ErrorKind, Read},
    path::{Path, PathBuf},
};
use uuid::Uuid;
use zeroize::Zeroizing;

#[derive(Debug)]
pub struct RuntimeScope {
    pub id: String,
    pub project_folder: PathBuf,
    pub home: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum AccountStatus {
    SignedOut,
    InvalidCredentials,
    IdentityMismatch,
    Ready,
}

impl RuntimeScope {
    pub fn account_status(&self, expected: &str) -> Result<AccountStatus, WorkspaceError> {
        reject_local_auth_links(&self.home)?;
        let file = match File::open(self.home.join("auth.json")) {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Ok(AccountStatus::SignedOut)
            }
            Err(_) => return Err(WorkspaceError::Storage),
        };
        if !file
            .metadata()
            .map_err(|_| WorkspaceError::Storage)?
            .is_file()
        {
            return Err(WorkspaceError::Storage);
        }
        let mut bytes = Zeroizing::new(Vec::new());
        file.take(1024 * 1024 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| WorkspaceError::Storage)?;
        // This is a local identity hint. The official Codex runtime authenticates the session.
        let Ok(auth) = codex_auth::AuthPayload::parse(std::mem::take(&mut *bytes)) else {
            return Ok(AccountStatus::InvalidCredentials);
        };
        Ok(if auth.identity.fingerprint == expected {
            AccountStatus::Ready
        } else {
            AccountStatus::IdentityMismatch
        })
    }
}

impl Catalog {
    pub fn owned_threads<'a>(
        &self,
        scope: &RuntimeScope,
        candidates: impl IntoIterator<Item = &'a str>,
    ) -> Result<HashSet<String>, WorkspaceError> {
        let connection = self.connect()?;
        let mut query = connection.prepare(
            "SELECT EXISTS(SELECT 1 FROM turn_intents WHERE scope_id = ?1 AND native_thread_id = ?2)",
        )?;
        let mut owned = HashSet::new();
        for id in candidates {
            if query.query_row(params![scope.id, id], |row| row.get::<_, bool>(0))? {
                owned.insert(id.to_owned());
            }
        }
        Ok(owned)
    }

    pub fn record_turn_intent(&self, scope: &RuntimeScope) -> Result<i64, WorkspaceError> {
        let connection = self.connect()?;
        Ok(connection.query_row(
            "INSERT INTO turn_intents (scope_id) VALUES (?1) RETURNING id",
            [&scope.id],
            |row| row.get(0),
        )?)
    }

    pub fn bind_turn_thread(&self, intent: i64, thread: &str) -> Result<(), WorkspaceError> {
        let updated = self.connect()?.execute(
            "UPDATE turn_intents SET native_thread_id = ?1
             WHERE id = ?2 AND native_thread_id IS NULL AND finished_status IS NULL",
            params![thread, intent],
        )?;
        if updated != 1 {
            return Err(WorkspaceError::Storage);
        }
        Ok(())
    }

    pub fn finish_turn_intent(&self, intent: i64, status: &str) -> Result<(), WorkspaceError> {
        let updated = self.connect()?.execute(
            "UPDATE turn_intents SET finished_status = ?1 WHERE id = ?2 AND finished_status IS NULL",
            params![status, intent],
        )?;
        if updated != 1 {
            return Err(WorkspaceError::Storage);
        }
        Ok(())
    }

    pub fn bind_native_turn(&self, intent: i64, turn: &str) -> Result<(), WorkspaceError> {
        let updated = self.connect()?.execute(
            "UPDATE turn_intents SET native_turn_id = ?1
             WHERE id = ?2 AND native_turn_id IS NULL AND native_thread_id IS NOT NULL AND finished_status IS NULL",
            params![turn, intent],
        )?;
        if updated != 1 {
            return Err(WorkspaceError::Storage);
        }
        Ok(())
    }

    pub fn authorize_scope(
        &self,
        project: &str,
        profile: &str,
    ) -> Result<RuntimeScope, WorkspaceError> {
        let project = project_id(project)?;
        let profile = profile_id(profile)?;
        let connection = self.connect()?;
        let project_folder = project_folder(&connection, &project)?;
        let home = self.profile_home(&profile)?;
        let id = connection.query_row(
            "INSERT INTO runtime_scopes (id, project_id, profile_id) VALUES (?1, ?2, ?3)
             ON CONFLICT(project_id, profile_id) DO UPDATE SET profile_id = excluded.profile_id
             RETURNING id",
            params![Uuid::new_v4().to_string(), project, profile],
            |row| row.get(0),
        )?;
        Ok(RuntimeScope {
            id,
            project_folder,
            home,
        })
    }

    pub fn authorized_scope(
        &self,
        project: &str,
        profile: &str,
    ) -> Result<Option<RuntimeScope>, WorkspaceError> {
        let project = project_id(project)?;
        let profile = profile_id(profile)?;
        let connection = self.connect()?;
        let project_folder = project_folder(&connection, &project)?;
        let id = connection
            .query_row(
                "SELECT id FROM runtime_scopes WHERE project_id = ?1 AND profile_id = ?2",
                params![project, profile],
                |row| row.get(0),
            )
            .optional()?;
        let Some(id) = id else { return Ok(None) };
        let home = self.profile_home(&profile)?;
        Ok(Some(RuntimeScope {
            id,
            project_folder,
            home,
        }))
    }

    fn profile_home(&self, profile: &str) -> Result<PathBuf, WorkspaceError> {
        let parent = self.root.join("codex-homes");
        let home = parent.join(profile);
        for directory in [&parent, &home] {
            reject_link(directory)?;
            profile_vault::private_dir(directory).map_err(|_| WorkspaceError::Storage)?;
        }
        reject_local_auth_links(&home)?;
        Ok(home)
    }
}

fn profile_id(id: &str) -> Result<String, WorkspaceError> {
    Uuid::parse_str(id)
        .map(|uuid| uuid.to_string())
        .map_err(|_| WorkspaceError::InvalidProfile)
}

fn reject_local_auth_links(home: &Path) -> Result<(), WorkspaceError> {
    reject_link(&home.join("auth.json"))?;
    reject_link(&home.join("config.toml"))
}
