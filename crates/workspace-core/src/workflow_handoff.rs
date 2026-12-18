//! Manually reported handoffs, immutable per plan revision and task.
//! Reports are unverified evidence, never completion, access or dispatch grants.
use super::{project_folder, project_id, Catalog, WorkspaceError};
use profile_vault::{Dpapi, Protector};
use rusqlite::{params, Connection, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use zeroize::Zeroizing;

const MAX_REPORTS: i64 = 96;
const MAX_PAYLOAD: usize = 48 * 1024;
const MAX_ENCRYPTED: usize = 64 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HandoffInput {
    pub summary: String,
    pub files: String,
    pub checks: String,
    pub limitations: String,
}
impl HandoffInput {
    fn valid(&self) -> bool {
        !self.summary.trim().is_empty()
            && self.summary.encode_utf16().count() <= 1500
            && self.files.encode_utf16().count() <= 1000
            && !self.checks.trim().is_empty()
            && self.checks.encode_utf16().count() <= 1000
            && !self.limitations.trim().is_empty()
            && self.limitations.encode_utf16().count() <= 500
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkflowHandoff {
    pub task_id: String,
    pub report: HandoffInput,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HandoffArchiveEntry {
    pub revision: u32,
    pub count: u32,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HandoffArchive {
    pub current_revision: u32,
    pub total: u32,
    pub capacity: u32,
    pub revisions: Vec<HandoffArchiveEntry>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    project: String,
    revision: u32,
    handoff: WorkflowHandoff,
}

impl Catalog {
    /// Historical records are retained; only reports from the requested
    /// revision are returned. The UI requests the current saved revision.
    pub fn workflow_handoffs(
        &self,
        project: &str,
        revision: u32,
    ) -> Result<Vec<WorkflowHandoff>, WorkspaceError> {
        self.workflow_handoffs_with(project, revision, &Dpapi)
    }
    fn workflow_handoffs_with(
        &self,
        project: &str,
        revision: u32,
        protector: &impl Protector,
    ) -> Result<Vec<WorkflowHandoff>, WorkspaceError> {
        let project = project_id(project)?;
        let connection = self.connect()?;
        project_folder(&connection, &project)?;
        Self::read_handoffs_on(&connection, &project, revision, protector)
    }

    /// Check plan and reports in one consistent SQLite read snapshot.
    pub fn current_workflow_handoffs(
        &self,
        project: &str,
        revision: u32,
    ) -> Result<Vec<WorkflowHandoff>, WorkspaceError> {
        self.current_workflow_handoffs_with(project, revision, &Dpapi)
    }

    fn current_workflow_handoffs_with(
        &self,
        project: &str,
        revision: u32,
        protector: &impl Protector,
    ) -> Result<Vec<WorkflowHandoff>, WorkspaceError> {
        if revision == 0 {
            return Err(WorkspaceError::DraftConflict);
        }
        let project = project_id(project)?;
        let mut connection = self.connect()?;
        let tx = connection.transaction_with_behavior(TransactionBehavior::Deferred)?;
        project_folder(&tx, &project)?;
        let plan = Self::read_workflow_on(&tx, &project, protector)?;
        if plan.revision != revision {
            return Err(WorkspaceError::DraftConflict);
        }
        let reports = Self::read_handoffs_on(&tx, &project, revision, protector)?;
        let seen: HashSet<&str> = reports.iter().map(|row| row.task_id.as_str()).collect();
        for row in &reports {
            let task = plan
                .tasks
                .iter()
                .find(|task| task.id == row.task_id)
                .ok_or(WorkspaceError::Storage)?;
            if task.title.trim().is_empty()
                || task.objective.trim().is_empty()
                || !task
                    .depends_on
                    .iter()
                    .all(|dep| seen.contains(dep.as_str()))
            {
                return Err(WorkspaceError::Storage);
            }
        }
        tx.commit()?;
        Ok(reports)
    }

    pub(super) fn read_handoffs_on(
        connection: &Connection,
        project: &str,
        revision: u32,
        protector: &impl Protector,
    ) -> Result<Vec<WorkflowHandoff>, WorkspaceError> {
        let mut query = connection.prepare(
            "SELECT task_id,payload FROM studio_workflow_handoffs
             WHERE project_id=?1 AND plan_revision=?2 ORDER BY task_id LIMIT 13",
        )?;
        let mut rows = query.query(params![project, revision])?;
        let mut reports = Vec::new();
        while let Some(row) = rows.next()? {
            let task_id: String = row.get(0)?;
            let payload: Vec<u8> = row.get(1)?;
            if reports.len() >= 12 || payload.is_empty() || payload.len() > MAX_ENCRYPTED {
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
                || envelope.handoff.task_id != task_id
                || !envelope.handoff.report.valid()
            {
                return Err(WorkspaceError::Storage);
            }
            reports.push(envelope.handoff);
        }
        Ok(reports)
    }

    /// Metadata only; decrypt a single selected revision separately.
    pub fn workflow_handoff_archive(
        &self,
        project: &str,
        expected_current: u32,
    ) -> Result<HandoffArchive, WorkspaceError> {
        self.workflow_handoff_archive_with(project, expected_current, &Dpapi)
    }
    fn workflow_handoff_archive_with(
        &self,
        project: &str,
        expected_current: u32,
        protector: &impl Protector,
    ) -> Result<HandoffArchive, WorkspaceError> {
        let project = project_id(project)?;
        let mut connection = self.connect()?;
        let tx = connection.transaction_with_behavior(TransactionBehavior::Deferred)?;
        project_folder(&tx, &project)?;
        let plan = Self::read_workflow_on(&tx, &project, protector)?;
        if plan.revision != expected_current {
            return Err(WorkspaceError::DraftConflict);
        }
        let mut total = 0u32;
        let mut revisions = Vec::new();
        {
            let mut query = tx.prepare(
                "SELECT plan_revision,COUNT(*) FROM studio_workflow_handoffs
                 WHERE project_id=?1 GROUP BY plan_revision ORDER BY plan_revision DESC LIMIT 97",
            )?;
            let mut rows = query.query([&project])?;
            while let Some(row) = rows.next()? {
                let revision: u32 = row.get(0)?;
                let count: u32 = row.get(1)?;
                total = total.checked_add(count).ok_or(WorkspaceError::Storage)?;
                if revision == 0
                    || revision > plan.revision
                    || count == 0
                    || count > 12
                    || total > MAX_REPORTS as u32
                {
                    return Err(WorkspaceError::Storage);
                }
                revisions.push(HandoffArchiveEntry { revision, count });
            }
        }
        tx.commit()?;
        Ok(HandoffArchive {
            current_revision: expected_current,
            total,
            capacity: MAX_REPORTS as u32,
            revisions,
        })
    }

    /// Explicit deletion of an entire historical revision. Check the current
    /// plan revision and displayed count again under a write transaction.
    /// No active reports, plan data, or other projects can be affected.
    pub fn prune_workflow_handoffs(
        &self,
        project: &str,
        expected_current: u32,
        archived: u32,
        expected_count: u32,
    ) -> Result<u32, WorkspaceError> {
        self.prune_workflow_handoffs_with(
            project,
            expected_current,
            archived,
            expected_count,
            &Dpapi,
        )
    }
    fn prune_workflow_handoffs_with(
        &self,
        project: &str,
        expected_current: u32,
        archived: u32,
        expected_count: u32,
        protector: &impl Protector,
    ) -> Result<u32, WorkspaceError> {
        if archived == 0
            || archived >= expected_current
            || expected_count == 0
            || expected_count > 12
        {
            return Err(WorkspaceError::DraftConflict);
        }
        let project = project_id(project)?;
        let mut connection = self.connect()?;
        let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        project_folder(&tx, &project)?;
        let plan = Self::read_workflow_on(&tx, &project, protector)?;
        if plan.revision != expected_current {
            return Err(WorkspaceError::DraftConflict);
        }
        let count:u32=tx.query_row(
            "SELECT COUNT(*) FROM studio_workflow_handoffs WHERE project_id=?1 AND plan_revision=?2",
            params![project,archived],|row|row.get(0))?;
        if count != expected_count {
            return Err(WorkspaceError::DraftConflict);
        }
        let deleted = tx.execute(
            "DELETE FROM studio_workflow_handoffs WHERE project_id=?1 AND plan_revision=?2",
            params![project, archived],
        )?;
        if deleted != expected_count as usize {
            return Err(WorkspaceError::DraftConflict);
        }
        tx.commit()?;
        Ok(expected_count)
    }

    pub fn record_workflow_handoff(
        &self,
        project: &str,
        revision: u32,
        task_id: &str,
        report: HandoffInput,
    ) -> Result<(), WorkspaceError> {
        self.record_workflow_handoff_with(project, revision, task_id, report, &Dpapi)
    }

    fn record_workflow_handoff_with(
        &self,
        project: &str,
        revision: u32,
        task_id: &str,
        report: HandoffInput,
        protector: &impl Protector,
    ) -> Result<(), WorkspaceError> {
        if revision == 0 || !report.valid() {
            return Err(WorkspaceError::Storage);
        }
        let project = project_id(project)?;
        let mut connection = self.connect()?;
        let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        project_folder(&tx, &project)?;
        let plan = Self::read_workflow_on(&tx, &project, protector)?;
        if plan.revision != revision {
            return Err(WorkspaceError::DraftConflict);
        }
        let task = plan
            .tasks
            .iter()
            .find(|row| row.id == task_id)
            .ok_or(WorkspaceError::Storage)?;
        if task.title.trim().is_empty() || task.objective.trim().is_empty() {
            return Err(WorkspaceError::Storage);
        }
        // Verify encrypted prerequisite envelopes inside the same transaction.
        // Presence is reported evidence, not proof that a test passed.
        let mut seen = HashSet::new();
        {
            let mut query = tx.prepare(
                "SELECT task_id,payload FROM studio_workflow_handoffs WHERE project_id=?1 AND plan_revision=?2 LIMIT 13")?;
            let mut rows = query.query(params![project, revision])?;
            while let Some(row) = rows.next()? {
                let id: String = row.get(0)?;
                let payload: Vec<u8> = row.get(1)?;
                if seen.len() >= 12 || payload.is_empty() || payload.len() > MAX_ENCRYPTED {
                    return Err(WorkspaceError::Storage);
                }
                let bytes = protector
                    .unprotect(&payload)
                    .map_err(|_| WorkspaceError::Storage)?;
                if bytes.len() > MAX_PAYLOAD {
                    return Err(WorkspaceError::Storage);
                }
                let item: Envelope =
                    serde_json::from_slice(&bytes).map_err(|_| WorkspaceError::Storage)?;
                if item.project != project
                    || item.revision != revision
                    || item.handoff.task_id != id
                    || !item.handoff.report.valid()
                    || !plan.tasks.iter().any(|row| row.id == id)
                {
                    return Err(WorkspaceError::Storage);
                }
                seen.insert(id);
            }
        }
        if seen.contains(task_id) || !task.depends_on.iter().all(|dep| seen.contains(dep)) {
            return Err(WorkspaceError::DraftConflict);
        }
        let count: i64 = tx.query_row(
            "SELECT COUNT(*) FROM studio_workflow_handoffs WHERE project_id=?1",
            [&project],
            |row| row.get(0),
        )?;
        if count >= MAX_REPORTS {
            return Err(WorkspaceError::AttachmentLimit);
        }
        let envelope = Envelope {
            project: project.clone(),
            revision,
            handoff: WorkflowHandoff {
                task_id: task_id.to_owned(),
                report,
            },
        };
        let plain =
            Zeroizing::new(serde_json::to_vec(&envelope).map_err(|_| WorkspaceError::Storage)?);
        if plain.len() > MAX_PAYLOAD {
            return Err(WorkspaceError::Storage);
        }
        let payload = protector
            .protect(&plain)
            .map_err(|_| WorkspaceError::Storage)?;
        if payload.is_empty() || payload.len() > MAX_ENCRYPTED {
            return Err(WorkspaceError::Storage);
        }
        tx.execute("INSERT INTO studio_workflow_handoffs(project_id,plan_revision,task_id,payload) VALUES(?1,?2,?3,?4)",
            params![project,revision,task_id,payload])?;
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::WorkflowTask;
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
    fn report() -> HandoffInput {
        HandoffInput {
            summary: "Reported change".into(),
            files: "src/lib.rs".into(),
            checks: "Not run".into(),
            limitations: "Unverified".into(),
        }
    }
    fn plan() -> Vec<WorkflowTask> {
        (1..=2)
            .map(|n| WorkflowTask {
                id: format!("task-{n}"),
                title: "Task".into(),
                objective: "Goal".into(),
                role: "backend".into(),
                policy: "balanced".into(),
                depends_on: if n == 2 {
                    vec!["task-1".into()]
                } else {
                    vec![]
                },
            })
            .collect()
    }
    #[test]
    fn immutable_revision_bound_reports_require_prerequisites() {
        let tmp = tempfile::tempdir().unwrap();
        let catalog = Catalog::new(tmp.path());
        let folder = tmp.path().join("project");
        std::fs::create_dir(&folder).unwrap();
        let id = catalog.add_folder(&folder).unwrap().project.id;
        let p = Fixture;
        catalog.save_workflow_with(&id, 0, plan(), &p).unwrap();
        assert_eq!(
            catalog.record_workflow_handoff_with(&id, 1, "task-2", report(), &p),
            Err(WorkspaceError::DraftConflict)
        );
        catalog
            .record_workflow_handoff_with(&id, 1, "task-1", report(), &p)
            .unwrap();
        assert_eq!(
            catalog.record_workflow_handoff_with(&id, 1, "task-1", report(), &p),
            Err(WorkspaceError::DraftConflict)
        );
        catalog
            .record_workflow_handoff_with(&id, 1, "task-2", report(), &p)
            .unwrap();
        let reopened = Catalog::new(tmp.path());
        assert_eq!(
            reopened.workflow_handoffs_with(&id, 1, &p).unwrap().len(),
            2
        );
        assert_eq!(
            reopened
                .current_workflow_handoffs_with(&id, 1, &p)
                .unwrap()
                .len(),
            2
        );
        reopened.save_workflow_with(&id, 1, plan(), &p).unwrap();
        assert_eq!(
            reopened.current_workflow_handoffs_with(&id, 1, &p),
            Err(WorkspaceError::DraftConflict)
        );
        assert!(reopened
            .current_workflow_handoffs_with(&id, 2, &p)
            .unwrap()
            .is_empty());
        assert!(reopened
            .workflow_handoffs_with(&id, 2, &p)
            .unwrap()
            .is_empty());
        assert_eq!(
            reopened.record_workflow_handoff_with(&id, 1, "task-1", report(), &p),
            Err(WorkspaceError::DraftConflict)
        );
        assert_eq!(
            reopened.workflow_handoffs_with(&id, 1, &p).unwrap().len(),
            2
        );
    }
    #[test]
    fn archive_index_and_explicit_prune_are_project_and_revision_scoped() {
        let tmp = tempfile::tempdir().unwrap();
        let catalog = Catalog::new(tmp.path());
        let a = tmp.path().join("a");
        let b = tmp.path().join("b");
        std::fs::create_dir(&a).unwrap();
        std::fs::create_dir(&b).unwrap();
        let a = catalog.add_folder(&a).unwrap().project.id;
        let b = catalog.add_folder(&b).unwrap().project.id;
        let p = Fixture;
        for id in [&a, &b] {
            catalog.save_workflow_with(id, 0, plan(), &p).unwrap();
            catalog
                .record_workflow_handoff_with(id, 1, "task-1", report(), &p)
                .unwrap();
            catalog.save_workflow_with(id, 1, plan(), &p).unwrap();
            catalog
                .record_workflow_handoff_with(id, 2, "task-1", report(), &p)
                .unwrap();
        }
        let index = catalog.workflow_handoff_archive_with(&a, 2, &p).unwrap();
        assert_eq!(index.total, 2);
        assert_eq!(index.capacity, 96);
        assert_eq!(
            index.revisions,
            vec![
                HandoffArchiveEntry {
                    revision: 2,
                    count: 1
                },
                HandoffArchiveEntry {
                    revision: 1,
                    count: 1
                }
            ]
        );
        assert_eq!(
            catalog.workflow_handoff_archive_with(&a, 1, &p),
            Err(WorkspaceError::DraftConflict)
        );
        assert_eq!(
            catalog.prune_workflow_handoffs_with(&a, 2, 2, 1, &p),
            Err(WorkspaceError::DraftConflict)
        );
        assert_eq!(
            catalog.prune_workflow_handoffs_with(&a, 2, 1, 2, &p),
            Err(WorkspaceError::DraftConflict)
        );
        assert_eq!(
            catalog.prune_workflow_handoffs_with(&a, 3, 1, 1, &p),
            Err(WorkspaceError::DraftConflict)
        );
        assert_eq!(catalog.prune_workflow_handoffs_with(&a, 2, 1, 1, &p), Ok(1));
        assert_eq!(
            catalog.prune_workflow_handoffs_with(&a, 2, 1, 1, &p),
            Err(WorkspaceError::DraftConflict)
        );
        let reopened = Catalog::new(tmp.path());
        assert_eq!(
            reopened
                .workflow_handoff_archive_with(&a, 2, &p)
                .unwrap()
                .total,
            1
        );
        assert_eq!(
            reopened
                .workflow_handoff_archive_with(&b, 2, &p)
                .unwrap()
                .total,
            2
        );
        assert_eq!(
            reopened
                .current_workflow_handoffs_with(&a, 2, &p)
                .unwrap()
                .len(),
            1
        );
        assert!(reopened
            .workflow_handoffs_with(&a, 1, &p)
            .unwrap()
            .is_empty());
    }
    #[test]
    fn report_bounds_require_explicit_test_and_limitation_notes() {
        let mut r = report();
        assert!(r.valid());
        r.checks.clear();
        assert!(!r.valid());
        r = report();
        r.limitations = " ".into();
        assert!(!r.valid());
        r = report();
        r.summary = "a".repeat(1501);
        assert!(!r.valid());
    }
}
