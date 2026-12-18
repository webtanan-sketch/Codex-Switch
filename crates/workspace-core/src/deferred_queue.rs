//! Durable, bounded references to deferred text drafts. This module can
//! atomically consume an explicitly chosen reference and record a turn
//! intent. It never launches a process or grants access. The caller must
//! validate identity, policy, budget and admission before claiming a row.
use super::{Catalog, RuntimeScope, WorkspaceError};
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::Serialize;

const PER_SCOPE_LIMIT: usize = 16;
const GLOBAL_LIMIT: usize = 128;

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeferredDraft {
    pub id: String,
    pub thread_id: Option<String>,
    pub draft_revision: u32,
    pub created_at: i64,
    pub unchanged_text_only: bool,
    pub scope_has_unfinished_turn: bool,
    pub thread_has_unresolved_steering: bool,
}

impl Catalog {
    /// Queue metadata for the exact saved text-only draft revision. None
    /// indicates invalid/changed draft, duplicate slot or exhausted capacity.
    /// The empty slot denotes the existing single unsent conversation draft.
    pub fn defer_text_draft(
        &self,
        scope: &RuntimeScope,
        slot: &str,
        revision: u32,
    ) -> Result<Option<String>, WorkspaceError> {
        let mut connection = self.connect()?;
        let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let id = tx.query_row(
            r#"INSERT INTO studio_deferred_drafts(scope_id,slot,draft_revision)
SELECT d.scope_id,d.slot,d.revision FROM studio_drafts d
WHERE d.scope_id = ?1 AND d.slot = ?2 AND d.revision = ?3
  AND d.revision > 0 AND d.prompt IS NOT NULL
  AND (d.slot = '' OR EXISTS(SELECT 1 FROM turn_intents t
      WHERE t.scope_id = d.scope_id AND t.native_thread_id = d.slot))
  AND NOT EXISTS(SELECT 1 FROM studio_draft_attachments a
      WHERE a.scope_id = d.scope_id AND a.slot = d.slot)
  AND NOT EXISTS(SELECT 1 FROM studio_workflow_stage_links w WHERE w.scope_id=d.scope_id AND d.slot='')
  AND (SELECT COUNT(*) FROM studio_deferred_drafts WHERE scope_id = ?1) < ?4
  AND (SELECT COUNT(*) FROM studio_deferred_drafts) < ?5
ON CONFLICT(scope_id, slot) DO NOTHING
RETURNING id"#,
            params![scope.id, slot, revision, PER_SCOPE_LIMIT as i64, GLOBAL_LIMIT as i64],
            |row| row.get::<_, i64>(0),
        ).optional()?;
        tx.commit()?;
        Ok(id.map(|value| value.to_string()))
    }

    /// FIFO order for inspection, not authorization to dispatch. No decrypted
    /// prompts, attachments, model selection or access grants are returned.
    pub fn deferred_drafts(
        &self,
        scope: &RuntimeScope,
    ) -> Result<Vec<DeferredDraft>, WorkspaceError> {
        let connection = self.connect()?;
        let mut query = connection.prepare(
            r#"SELECT q.id, q.slot, q.draft_revision, q.created_at,
  CASE WHEN d.revision = q.draft_revision AND d.prompt IS NOT NULL
    AND NOT EXISTS(SELECT 1 FROM studio_draft_attachments a
        WHERE a.scope_id = q.scope_id AND a.slot = q.slot)
    THEN 1 ELSE 0 END,
  EXISTS(SELECT 1 FROM turn_intents t
    WHERE t.scope_id = q.scope_id AND (t.finished_status IS NULL OR t.finished_status='review-required')),
  EXISTS(SELECT 1 FROM studio_steer_intents s
    JOIN turn_intents t ON t.id = s.turn_intent_id
    WHERE t.scope_id = q.scope_id AND t.native_thread_id = q.slot
      AND s.status IN ('pending','unknown'))
FROM studio_deferred_drafts q
LEFT JOIN studio_drafts d ON d.scope_id = q.scope_id AND d.slot = q.slot
WHERE q.scope_id = ?1 ORDER BY q.id"#,
        )?;
        let rows = query.query_map([&scope.id], |row| {
            let slot: String = row.get(1)?;
            Ok(DeferredDraft {
                id: row.get::<_, i64>(0)?.to_string(),
                thread_id: (!slot.is_empty()).then_some(slot),
                draft_revision: row.get(2)?,
                created_at: row.get(3)?,
                unchanged_text_only: row.get(4)?,
                scope_has_unfinished_turn: row.get(5)?,
                thread_has_unresolved_steering: row.get(6)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Atomically consume exactly one queued revision and record the intent
    /// before any native dispatch. No automatic retries. If the process
    /// crashes after commit, normal turn recovery owns reconciliation.
    pub fn claim_deferred_draft(
        &self,
        scope: &RuntimeScope,
        id: i64,
        slot: &str,
        revision: u32,
    ) -> Result<Option<i64>, WorkspaceError> {
        let mut connection = self.connect()?;
        let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let removed = tx.execute(
            "DELETE FROM studio_deferred_drafts
             WHERE id=?1 AND scope_id=?2 AND slot=?3 AND draft_revision=?4
               AND EXISTS(SELECT 1 FROM studio_drafts d
                   WHERE d.scope_id=?2 AND d.slot=?3 AND d.revision=?4 AND d.prompt IS NOT NULL)
               AND NOT EXISTS(SELECT 1 FROM studio_draft_attachments a
                   WHERE a.scope_id=?2 AND a.slot=?3)
               AND NOT EXISTS(SELECT 1 FROM studio_workflow_stage_links w WHERE w.scope_id=?2 AND ?3='')
               AND (?3='' OR EXISTS(SELECT 1 FROM turn_intents t
                   WHERE t.scope_id=?2 AND t.native_thread_id=?3))
               AND NOT EXISTS(SELECT 1 FROM turn_intents t WHERE t.scope_id=?2
                   AND (t.finished_status IS NULL OR t.finished_status='review-required'))
               AND NOT EXISTS(SELECT 1 FROM studio_steer_intents s
                   JOIN turn_intents t ON t.id=s.turn_intent_id
                   WHERE t.scope_id=?2 AND t.native_thread_id=?3
                     AND s.status IN ('pending','unknown'))",
            params![id,scope.id,slot,revision],
        )?;
        if removed != 1 {
            return Ok(None);
        }
        let intent = tx.query_row(
            "INSERT INTO turn_intents(scope_id) VALUES (?1) RETURNING id",
            [&scope.id],
            |row| row.get::<_, i64>(0),
        )?;
        tx.commit()?;
        Ok(Some(intent))
    }

    /// Cancel only the queue reference. The encrypted draft is untouched.
    pub fn cancel_deferred_draft(
        &self,
        scope: &RuntimeScope,
        id: i64,
    ) -> Result<bool, WorkspaceError> {
        Ok(self.connect()?.execute(
            "DELETE FROM studio_deferred_drafts WHERE id=?1 AND scope_id=?2",
            params![id, scope.id],
        )? == 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use uuid::Uuid;

    fn fixture() -> (tempfile::TempDir, Catalog, RuntimeScope, RuntimeScope) {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("project");
        fs::create_dir(&folder).unwrap();
        let catalog = Catalog::new(temp.path());
        let project = catalog.add_folder(&folder).unwrap().project;
        let a = catalog
            .authorize_scope(&project.id, &Uuid::new_v4().to_string())
            .unwrap();
        let b = catalog
            .authorize_scope(&project.id, &Uuid::new_v4().to_string())
            .unwrap();
        (temp, catalog, a, b)
    }

    // Synthetic opaque bytes, no DPAPI requirement or real content.
    fn put(catalog: &Catalog, scope: &RuntimeScope, slot: &str, revision: u32) {
        catalog.connect().unwrap().execute(
            "INSERT INTO studio_drafts(scope_id,slot,revision,prompt) VALUES (?1,?2,?3,X'01')
             ON CONFLICT(scope_id,slot) DO UPDATE SET revision=excluded.revision,prompt=excluded.prompt",
            params![scope.id,slot,revision],
        ).unwrap();
    }
    fn own(catalog: &Catalog, scope: &RuntimeScope, thread: &str) -> i64 {
        let run = catalog.record_turn_intent(scope).unwrap();
        catalog.bind_turn_thread(run, thread).unwrap();
        run
    }

    #[test]
    fn survives_reopen_and_never_uses_an_edited_revision() {
        let (temp, catalog, a, b) = fixture();
        put(&catalog, &a, "", 1);
        assert!(catalog.defer_text_draft(&a, "", 2).unwrap().is_none());
        let id = catalog.defer_text_draft(&a, "", 1).unwrap().unwrap();
        assert!(catalog.defer_text_draft(&a, "", 1).unwrap().is_none());
        let reopened = Catalog::new(temp.path());
        let item = reopened.deferred_drafts(&a).unwrap().pop().unwrap();
        assert_eq!(item.id, id);
        assert!(item.unchanged_text_only);
        assert!(reopened.deferred_drafts(&b).unwrap().is_empty());
        put(&reopened, &a, "", 2);
        assert!(!reopened.deferred_drafts(&a).unwrap()[0].unchanged_text_only);
        let id: i64 = id.parse().unwrap();
        assert!(!reopened.cancel_deferred_draft(&b, id).unwrap());
        assert!(reopened.cancel_deferred_draft(&a, id).unwrap());
        let revision: u32 = reopened
            .connect()
            .unwrap()
            .query_row(
                "SELECT revision FROM studio_drafts WHERE scope_id=?1 AND slot=''",
                [&a.id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(revision, 2);
    }

    #[test]
    fn rejects_foreign_threads_and_reports_unfinished_and_uncertain_work() {
        let (_temp, catalog, a, b) = fixture();
        let run = own(&catalog, &a, "thread");
        catalog.bind_native_turn(run, "turn").unwrap();
        put(&catalog, &a, "thread", 1);
        put(&catalog, &b, "thread", 1);
        assert!(catalog.defer_text_draft(&b, "thread", 1).unwrap().is_none());
        let steer = catalog
            .begin_steering(&a, run, "thread", "turn", 1)
            .unwrap();
        catalog
            .finish_steering(&a, steer, crate::SteeringOutcome::Unknown)
            .unwrap();
        assert!(catalog.defer_text_draft(&a, "thread", 1).unwrap().is_some());
        let item = catalog.deferred_drafts(&a).unwrap().pop().unwrap();
        assert!(item.scope_has_unfinished_turn && item.thread_has_unresolved_steering);
        catalog.finish_turn_intent(run, "completed").unwrap();
        let item = catalog.deferred_drafts(&a).unwrap().pop().unwrap();
        assert!(!item.scope_has_unfinished_turn && item.thread_has_unresolved_steering);
    }

    #[test]
    fn explicit_claim_is_atomic_and_survives_reopen_without_replay() {
        let (temp, catalog, a, b) = fixture();
        put(&catalog, &a, "", 1);
        let id: i64 = catalog
            .defer_text_draft(&a, "", 1)
            .unwrap()
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(catalog.claim_deferred_draft(&b, id, "", 1).unwrap(), None);
        assert_eq!(catalog.claim_deferred_draft(&a, id, "", 2).unwrap(), None);
        let intent = catalog
            .claim_deferred_draft(&a, id, "", 1)
            .unwrap()
            .unwrap();
        let reopened = Catalog::new(temp.path());
        assert!(reopened.deferred_drafts(&a).unwrap().is_empty());
        assert_eq!(reopened.claim_deferred_draft(&a, id, "", 1).unwrap(), None);
        assert_eq!(
            reopened.pending_turn_recoveries(&a, None).unwrap()[0].intent_id,
            intent.to_string()
        );
        let present: bool = reopened
            .connect()
            .unwrap()
            .query_row(
                "SELECT prompt IS NOT NULL FROM studio_drafts WHERE scope_id=?1 AND slot=''",
                [&a.id],
                |row| row.get(0),
            )
            .unwrap();
        assert!(present);
    }

    #[test]
    fn changed_draft_and_unreviewed_run_block_claim_without_consuming_reference() {
        let (_temp, catalog, a, _b) = fixture();
        put(&catalog, &a, "", 1);
        let id: i64 = catalog
            .defer_text_draft(&a, "", 1)
            .unwrap()
            .unwrap()
            .parse()
            .unwrap();
        put(&catalog, &a, "", 2);
        assert_eq!(catalog.claim_deferred_draft(&a, id, "", 1).unwrap(), None);
        assert_eq!(catalog.claim_deferred_draft(&a, id, "", 2).unwrap(), None);
        catalog.cancel_deferred_draft(&a, id).unwrap();
        let id: i64 = catalog
            .defer_text_draft(&a, "", 2)
            .unwrap()
            .unwrap()
            .parse()
            .unwrap();
        let previous = catalog.record_turn_intent(&a).unwrap();
        assert_eq!(catalog.claim_deferred_draft(&a, id, "", 2).unwrap(), None);
        catalog
            .finish_turn_intent(previous, "review-required")
            .unwrap();
        assert!(catalog.deferred_drafts(&a).unwrap()[0].scope_has_unfinished_turn);
        assert_eq!(catalog.claim_deferred_draft(&a, id, "", 2).unwrap(), None);
        catalog.mark_turn_recovery_reviewed(&a, previous).unwrap();
        assert!(catalog
            .claim_deferred_draft(&a, id, "", 2)
            .unwrap()
            .is_some());
    }

    #[test]
    fn cancelled_queue_id_is_not_reused_after_reopen() {
        let (temp, catalog, a, _b) = fixture();
        put(&catalog, &a, "", 1);
        let old: i64 = catalog
            .defer_text_draft(&a, "", 1)
            .unwrap()
            .unwrap()
            .parse()
            .unwrap();
        assert!(catalog.cancel_deferred_draft(&a, old).unwrap());
        let reopened = Catalog::new(temp.path());
        let next: i64 = reopened
            .defer_text_draft(&a, "", 1)
            .unwrap()
            .unwrap()
            .parse()
            .unwrap();
        assert!(next > old);
        assert!(!reopened.cancel_deferred_draft(&a, old).unwrap());
        assert_eq!(
            reopened.deferred_drafts(&a).unwrap()[0].id,
            next.to_string()
        );
    }

    #[test]
    fn v9_migration_preserves_existing_queue_rows() {
        let (temp, catalog, a, _b) = fixture();
        // Recreate the actual v9 schema; current fixtures normally use v10.
        catalog.connect().unwrap().execute_batch(
            "DROP TRIGGER studio_workflow_stage_revision; DROP TRIGGER studio_workflow_stage_deleted; DROP TABLE studio_workflow_stage_links; DROP TABLE studio_workflow_runs; DROP TABLE studio_project_memory; DROP TABLE studio_workflow_handoffs; DROP TABLE studio_workflow_plans; DROP TABLE studio_deferred_drafts;"
        ).unwrap();
        catalog
            .connect()
            .unwrap()
            .execute_batch(include_str!("deferred_queue.sql"))
            .unwrap();
        put(&catalog, &a, "", 1);
        // The v9 catalog does not have the later workflow tables queried by
        // defer_text_draft, so seed the legacy queue row using its v9 schema.
        let id = catalog
            .connect()
            .unwrap()
            .query_row(
                "INSERT INTO studio_deferred_drafts(scope_id,slot,draft_revision) VALUES (?1,'',1) RETURNING id",
                [&a.id],
                |row| row.get::<_, i64>(0),
            )
            .unwrap();
        catalog
            .connect()
            .unwrap()
            .pragma_update(None, "user_version", 9)
            .unwrap();
        let reopened = Catalog::new(temp.path());
        let migrated = reopened.deferred_drafts(&a).unwrap();
        assert_eq!(migrated.len(), 1);
        assert_eq!(migrated[0].id, id.to_string());
        assert_eq!(migrated[0].draft_revision, 1);
        assert!(migrated[0].unchanged_text_only);
        let old = id;
        assert!(reopened.cancel_deferred_draft(&a, old).unwrap());
        let new: i64 = reopened
            .defer_text_draft(&a, "", 1)
            .unwrap()
            .unwrap()
            .parse()
            .unwrap();
        assert!(new > old);
    }

    #[test]
    fn bounds_scope_queue_and_keeps_fifo_order() {
        let (_temp, catalog, a, b) = fixture();
        for n in 0..=PER_SCOPE_LIMIT {
            let slot = format!("thread-{n}");
            own(&catalog, &a, &slot);
            put(&catalog, &a, &slot, 1);
            let accepted = catalog.defer_text_draft(&a, &slot, 1).unwrap();
            assert_eq!(accepted.is_some(), n < PER_SCOPE_LIMIT);
        }
        let items = catalog.deferred_drafts(&a).unwrap();
        assert_eq!(items.len(), PER_SCOPE_LIMIT);
        assert_eq!(items[0].thread_id.as_deref(), Some("thread-0"));
        put(&catalog, &b, "", 1);
        assert!(catalog.defer_text_draft(&b, "", 1).unwrap().is_some());
    }
}
