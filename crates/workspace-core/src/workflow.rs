//! Durable local plans, never execution or authorization records.
use super::{project_folder, project_id, Catalog, WorkspaceError};
use profile_vault::{Dpapi, Protector};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use zeroize::Zeroizing;

const MAX_PAYLOAD: usize = 128 * 1024;
const MAX_ENCRYPTED: usize = 160 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkflowTask {
    pub id: String,
    pub title: String,
    pub objective: String,
    pub role: String,
    pub policy: String,
    pub depends_on: Vec<String>,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowPlan {
    pub revision: u32,
    pub tasks: Vec<WorkflowTask>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    project: String,
    revision: u32,
    tasks: Vec<WorkflowTask>,
}

fn valid_id(id: &str) -> bool {
    id.strip_prefix("task-").is_some_and(|suffix| {
        !suffix.is_empty()
            && suffix.len() <= 4
            && !suffix.starts_with('0')
            && suffix.bytes().all(|byte| byte.is_ascii_digit())
    })
}

pub fn valid_workflow(tasks: &[WorkflowTask]) -> bool {
    if tasks.len() > 12 {
        return false;
    }
    let mut ids = HashSet::new();
    for task in tasks {
        if !valid_id(&task.id)
            || !ids.insert(task.id.as_str())
            || task.title.encode_utf16().count() > 100
            || task.objective.encode_utf16().count() > 1000
            || !matches!(
                task.role.as_str(),
                "architect" | "backend" | "frontend" | "qa" | "reviewer" | "integrator" | "docs"
            )
            || !matches!(
                task.policy.as_str(),
                "manual" | "auto" | "eco" | "balanced" | "deep"
            )
            || task.depends_on.len() > 4
        {
            return false;
        }
    }
    let mut outgoing = HashMap::<&str, usize>::new();
    for task in tasks {
        let mut incoming = HashSet::new();
        for dependency in &task.depends_on {
            if dependency == &task.id
                || !ids.contains(dependency.as_str())
                || !incoming.insert(dependency.as_str())
            {
                return false;
            }
            let count = outgoing.entry(dependency.as_str()).or_default();
            *count += 1;
            if *count > 4 {
                return false;
            }
        }
    }
    let mut done = HashSet::new();
    for _ in 0..8 {
        if done.len() == tasks.len() {
            return true;
        }
        let stage: Vec<&str> = tasks
            .iter()
            .filter(|task| {
                !done.contains(task.id.as_str())
                    && task
                        .depends_on
                        .iter()
                        .all(|dep| done.contains(dep.as_str()))
            })
            .map(|task| task.id.as_str())
            .collect();
        if stage.is_empty() {
            return false;
        }
        done.extend(stage);
    }
    done.len() == tasks.len()
}

impl Catalog {
    pub fn read_workflow(&self, project: &str) -> Result<WorkflowPlan, WorkspaceError> {
        self.read_workflow_with(project, &Dpapi)
    }
    fn read_workflow_with(
        &self,
        project: &str,
        protector: &impl Protector,
    ) -> Result<WorkflowPlan, WorkspaceError> {
        let project = project_id(project)?;
        let connection = self.connect()?;
        project_folder(&connection, &project)?;
        Self::read_workflow_on(&connection, &project, protector)
    }

    pub(super) fn read_workflow_on(
        connection: &Connection,
        project: &str,
        protector: &impl Protector,
    ) -> Result<WorkflowPlan, WorkspaceError> {
        let row: Option<(u32, Vec<u8>)> = connection
            .query_row(
                "SELECT revision,payload FROM studio_workflow_plans WHERE project_id=?1",
                [&project],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((revision, payload)) = row else {
            return Ok(WorkflowPlan {
                revision: 0,
                tasks: Vec::new(),
            });
        };
        if payload.len() > MAX_ENCRYPTED {
            return Err(WorkspaceError::Storage);
        }
        let bytes = protector
            .unprotect(&payload)
            .map_err(|_| WorkspaceError::Storage)?;
        if bytes.len() > MAX_PAYLOAD {
            return Err(WorkspaceError::Storage);
        }
        let envelope: Envelope =
            serde_json::from_slice(&bytes).map_err(|_| WorkspaceError::Storage)?;
        if envelope.project != project
            || envelope.revision != revision
            || !valid_workflow(&envelope.tasks)
        {
            return Err(WorkspaceError::Storage);
        }
        Ok(WorkflowPlan {
            revision,
            tasks: envelope.tasks,
        })
    }

    pub fn save_workflow(
        &self,
        project: &str,
        expected: u32,
        tasks: Vec<WorkflowTask>,
    ) -> Result<u32, WorkspaceError> {
        self.save_workflow_with(project, expected, tasks, &Dpapi)
    }
    pub(super) fn save_workflow_with(
        &self,
        project: &str,
        expected: u32,
        tasks: Vec<WorkflowTask>,
        protector: &impl Protector,
    ) -> Result<u32, WorkspaceError> {
        if !valid_workflow(&tasks) {
            return Err(WorkspaceError::Storage);
        }
        let project = project_id(project)?;
        let revision = expected.checked_add(1).ok_or(WorkspaceError::Storage)?;
        let bytes = Zeroizing::new(
            serde_json::to_vec(&Envelope {
                project: project.clone(),
                revision,
                tasks,
            })
            .map_err(|_| WorkspaceError::Storage)?,
        );
        if bytes.len() > MAX_PAYLOAD {
            return Err(WorkspaceError::Storage);
        }
        let encrypted = protector
            .protect(&bytes)
            .map_err(|_| WorkspaceError::Storage)?;
        if encrypted.is_empty() || encrypted.len() > MAX_ENCRYPTED {
            return Err(WorkspaceError::Storage);
        }
        let mut connection = self.connect()?;
        let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        project_folder(&tx, &project)?;
        let changed = if expected == 0 {
            tx.execute(
                "INSERT INTO studio_workflow_plans(project_id,revision,payload) VALUES(?1,?2,?3)
                ON CONFLICT(project_id) DO NOTHING",
                params![project, revision, encrypted],
            )?
        } else {
            tx.execute("UPDATE studio_workflow_plans SET revision=?2,payload=?3 WHERE project_id=?1 AND revision=?4",
                params![project,revision,encrypted,expected])?
        };
        if changed != 1 {
            return Err(WorkspaceError::DraftConflict);
        }
        // Keep even empty plans as revision tombstones; stale revisions never
        // become valid again after clearing the plan.
        tx.commit()?;
        Ok(revision)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use profile_vault::VaultError;
    // Identity protector ONLY for synthetic portable storage tests.
    struct FixtureProtector;
    impl Protector for FixtureProtector {
        fn protect(&self, plain: &[u8]) -> Result<Vec<u8>, VaultError> {
            Ok(plain.to_vec())
        }
        fn unprotect(&self, encrypted: &[u8]) -> Result<Zeroizing<Vec<u8>>, VaultError> {
            Ok(Zeroizing::new(encrypted.to_vec()))
        }
    }
    fn task(n: usize, deps: Vec<String>) -> WorkflowTask {
        WorkflowTask {
            id: format!("task-{n}"),
            title: "عنوان".into(),
            objective: "هدف".into(),
            role: "backend".into(),
            policy: "balanced".into(),
            depends_on: deps,
        }
    }
    #[test]
    fn rejects_cycles_unknown_edges_depth_and_fanout() {
        assert!(valid_workflow(&[
            task(1, vec![]),
            task(2, vec!["task-1".into()])
        ]));
        assert!(!valid_workflow(&[
            task(1, vec!["task-2".into()]),
            task(2, vec!["task-1".into()])
        ]));
        assert!(!valid_workflow(&[task(1, vec!["task-2".into()])]));
        let chain: Vec<_> = (1..=9)
            .map(|n| {
                task(
                    n,
                    if n == 1 {
                        vec![]
                    } else {
                        vec![format!("task-{}", n - 1)]
                    },
                )
            })
            .collect();
        assert!(!valid_workflow(&chain));
        let fan: Vec<_> = (1..=6)
            .map(|n| {
                task(
                    n,
                    if n == 1 {
                        vec![]
                    } else {
                        vec!["task-1".into()]
                    },
                )
            })
            .collect();
        assert!(!valid_workflow(&fan));
    }
    #[test]
    fn rejects_copied_envelope_in_other_project() {
        let tmp = tempfile::tempdir().unwrap();
        let catalog = Catalog::new(tmp.path());
        let a = tmp.path().join("a");
        let b = tmp.path().join("b");
        std::fs::create_dir(&a).unwrap();
        std::fs::create_dir(&b).unwrap();
        let a = catalog.add_folder(&a).unwrap().project.id;
        let b = catalog.add_folder(&b).unwrap().project.id;
        catalog
            .save_workflow_with(&a, 0, vec![task(1, vec![])], &FixtureProtector)
            .unwrap();
        catalog.connect().unwrap().execute(
            "INSERT INTO studio_workflow_plans SELECT ?1,revision,payload FROM studio_workflow_plans WHERE project_id=?2",
            params![b,a]).unwrap();
        assert_eq!(
            catalog.read_workflow_with(&b, &FixtureProtector),
            Err(WorkspaceError::Storage)
        );
    }

    #[cfg(windows)]
    #[test]
    fn native_dpapi_round_trip() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = tmp.path().join("project");
        std::fs::create_dir(&folder).unwrap();
        let catalog = Catalog::new(tmp.path());
        let id = catalog.add_folder(&folder).unwrap().project.id;
        let tasks = vec![task(1, vec![])];
        assert_eq!(catalog.save_workflow(&id, 0, tasks.clone()), Ok(1));
        assert_eq!(
            Catalog::new(tmp.path()).read_workflow(&id).unwrap(),
            WorkflowPlan { revision: 1, tasks }
        );
    }

    #[test]
    fn persistence_conflicts_and_empty_revision_survive_reopen() {
        let tmp = tempfile::tempdir().unwrap();
        let a = tmp.path().join("a");
        let b = tmp.path().join("b");
        std::fs::create_dir(&a).unwrap();
        std::fs::create_dir(&b).unwrap();
        let catalog = Catalog::new(tmp.path());
        let a = catalog.add_folder(&a).unwrap().project.id;
        let b = catalog.add_folder(&b).unwrap().project.id;
        let p = FixtureProtector;
        let tasks = vec![task(1, vec![])];
        assert_eq!(catalog.save_workflow_with(&a, 0, tasks.clone(), &p), Ok(1));
        let reopened = Catalog::new(tmp.path());
        assert_eq!(
            reopened.read_workflow_with(&a, &p).unwrap(),
            WorkflowPlan {
                revision: 1,
                tasks: tasks.clone()
            }
        );
        assert_eq!(reopened.read_workflow_with(&b, &p).unwrap().revision, 0);
        assert_eq!(
            reopened.save_workflow_with(&a, 0, tasks.clone(), &p),
            Err(WorkspaceError::DraftConflict)
        );
        assert_eq!(reopened.save_workflow_with(&a, 1, vec![], &p), Ok(2));
        assert_eq!(
            reopened.save_workflow_with(&a, 0, tasks, &p),
            Err(WorkspaceError::DraftConflict)
        );
        assert_eq!(
            reopened.read_workflow_with(&a, &p).unwrap(),
            WorkflowPlan {
                revision: 2,
                tasks: vec![]
            }
        );
    }
}
