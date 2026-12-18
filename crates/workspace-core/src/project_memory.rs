//! Explicitly maintained project notes, not agent instructions or permissions.
use super::{project_folder, project_id, Catalog, WorkspaceError};
use profile_vault::{Dpapi, Protector};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

const FIELD_LIMIT: usize = 1500;
const MAX_PLAIN: usize = 48 * 1024;
const MAX_ENCRYPTED: usize = 64 * 1024;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectNotes {
    pub architecture: String,
    pub constraints: String,
    pub evidence: String,
    pub open_issues: String,
}
impl ProjectNotes {
    pub fn valid(&self) -> bool {
        [
            &self.architecture,
            &self.constraints,
            &self.evidence,
            &self.open_issues,
        ]
        .iter()
        .all(|value| value.encode_utf16().count() <= FIELD_LIMIT)
    }
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectMemory {
    pub revision: u32,
    pub notes: ProjectNotes,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    project: String,
    revision: u32,
    notes: ProjectNotes,
}

impl Catalog {
    pub fn read_project_memory(&self, project: &str) -> Result<ProjectMemory, WorkspaceError> {
        self.read_project_memory_with(project, &Dpapi)
    }
    fn read_project_memory_with(
        &self,
        project: &str,
        protector: &impl Protector,
    ) -> Result<ProjectMemory, WorkspaceError> {
        let project = project_id(project)?;
        let connection = self.connect()?;
        project_folder(&connection, &project)?;
        Self::read_project_memory_on(&connection, &project, protector)
    }
    pub(super) fn read_project_memory_on(
        connection: &Connection,
        project: &str,
        protector: &impl Protector,
    ) -> Result<ProjectMemory, WorkspaceError> {
        let row: Option<(u32, Vec<u8>)> = connection
            .query_row(
                "SELECT revision,payload FROM studio_project_memory WHERE project_id=?1",
                [&project],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((revision, payload)) = row else {
            return Ok(ProjectMemory {
                revision: 0,
                notes: ProjectNotes::default(),
            });
        };
        if revision == 0 || payload.is_empty() || payload.len() > MAX_ENCRYPTED {
            return Err(WorkspaceError::Storage);
        }
        let plain = protector
            .unprotect(&payload)
            .map_err(|_| WorkspaceError::Storage)?;
        if plain.len() > MAX_PLAIN {
            return Err(WorkspaceError::Storage);
        }
        let envelope: Envelope =
            serde_json::from_slice(&plain).map_err(|_| WorkspaceError::Storage)?;
        if envelope.project != project || envelope.revision != revision || !envelope.notes.valid() {
            return Err(WorkspaceError::Storage);
        }
        Ok(ProjectMemory {
            revision,
            notes: envelope.notes,
        })
    }
    pub fn save_project_memory(
        &self,
        project: &str,
        expected: u32,
        notes: ProjectNotes,
    ) -> Result<u32, WorkspaceError> {
        self.save_project_memory_with(project, expected, notes, &Dpapi)
    }
    pub(super) fn save_project_memory_with(
        &self,
        project: &str,
        expected: u32,
        notes: ProjectNotes,
        protector: &impl Protector,
    ) -> Result<u32, WorkspaceError> {
        if !notes.valid() {
            return Err(WorkspaceError::Storage);
        }
        let project = project_id(project)?;
        let revision = expected
            .checked_add(1)
            .ok_or(WorkspaceError::DraftConflict)?;
        let plain = Zeroizing::new(
            serde_json::to_vec(&Envelope {
                project: project.clone(),
                revision,
                notes,
            })
            .map_err(|_| WorkspaceError::Storage)?,
        );
        if plain.len() > MAX_PLAIN {
            return Err(WorkspaceError::Storage);
        }
        let payload = protector
            .protect(&plain)
            .map_err(|_| WorkspaceError::Storage)?;
        if payload.is_empty() || payload.len() > MAX_ENCRYPTED {
            return Err(WorkspaceError::Storage);
        }
        let mut connection = self.connect()?;
        let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        project_folder(&tx, &project)?;
        let changed = if expected == 0 {
            tx.execute(
                "INSERT INTO studio_project_memory(project_id,revision,payload) VALUES(?1,?2,?3)
                ON CONFLICT(project_id) DO NOTHING",
                params![project, revision, payload],
            )?
        } else {
            tx.execute("UPDATE studio_project_memory SET revision=?2,payload=?3 WHERE project_id=?1 AND revision=?4",
                params![project,revision,payload,expected])?
        };
        if changed != 1 {
            return Err(WorkspaceError::DraftConflict);
        }
        // Retain the revision even when all fields are cleared.
        tx.commit()?;
        Ok(revision)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use profile_vault::VaultError;
    struct Fixture;
    impl Protector for Fixture {
        fn protect(&self, plain: &[u8]) -> Result<Vec<u8>, VaultError> {
            Ok(plain.to_vec())
        }
        fn unprotect(&self, encrypted: &[u8]) -> Result<Zeroizing<Vec<u8>>, VaultError> {
            Ok(Zeroizing::new(encrypted.to_vec()))
        }
    }
    fn notes() -> ProjectNotes {
        ProjectNotes {
            architecture: "معماری".into(),
            constraints: "Keep compatibility".into(),
            ..ProjectNotes::default()
        }
    }
    fn project(catalog: &Catalog, root: &std::path::Path, name: &str) -> String {
        let folder = root.join(name);
        std::fs::create_dir(&folder).unwrap();
        catalog.add_folder(&folder).unwrap().project.id
    }
    #[test]
    fn revision_and_project_isolation_survive_reopen() {
        let tmp = tempfile::tempdir().unwrap();
        let c = Catalog::new(tmp.path());
        let a = project(&c, tmp.path(), "a");
        let b = project(&c, tmp.path(), "b");
        assert_eq!(c.save_project_memory_with(&a, 0, notes(), &Fixture), Ok(1));
        let c = Catalog::new(tmp.path());
        assert_eq!(
            c.read_project_memory_with(&a, &Fixture).unwrap(),
            ProjectMemory {
                revision: 1,
                notes: notes()
            }
        );
        assert_eq!(
            c.read_project_memory_with(&b, &Fixture).unwrap().revision,
            0
        );
        assert_eq!(
            c.save_project_memory_with(&a, 0, notes(), &Fixture),
            Err(WorkspaceError::DraftConflict)
        );
        assert_eq!(
            c.save_project_memory_with(&a, 1, ProjectNotes::default(), &Fixture),
            Ok(2)
        );
        assert_eq!(
            c.save_project_memory_with(&a, 0, notes(), &Fixture),
            Err(WorkspaceError::DraftConflict)
        );
        assert_eq!(
            c.read_project_memory_with(&a, &Fixture).unwrap().notes,
            ProjectNotes::default()
        );
    }
    #[test]
    fn envelope_rejects_copied_payload() {
        let tmp = tempfile::tempdir().unwrap();
        let c = Catalog::new(tmp.path());
        let a = project(&c, tmp.path(), "a");
        let b = project(&c, tmp.path(), "b");
        c.save_project_memory_with(&a, 0, notes(), &Fixture)
            .unwrap();
        c.connect().unwrap().execute("INSERT INTO studio_project_memory SELECT ?1,revision,payload FROM studio_project_memory WHERE project_id=?2",
            params![b,a]).unwrap();
        assert_eq!(
            c.read_project_memory_with(&b, &Fixture),
            Err(WorkspaceError::Storage)
        );
    }
    #[test]
    fn utf16_field_limit_matches_ui() {
        let mut n = notes();
        n.evidence = "😀".repeat(750);
        assert!(n.valid());
        n.evidence.push('x');
        assert!(!n.valid());
    }
    #[cfg(windows)]
    #[test]
    fn dpapi_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let c = Catalog::new(tmp.path());
        let a = project(&c, tmp.path(), "a");
        assert_eq!(c.save_project_memory(&a, 0, notes()), Ok(1));
        assert_eq!(c.read_project_memory(&a).unwrap().notes, notes());
    }
}
