//! Durable metadata for text-only steering; message content stays in the
//! existing encrypted draft store. Never use a journal row to auto-replay.
use super::{Catalog, RuntimeScope, WorkspaceError};
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SteeringOutcome {
    Accepted,
    Rejected,
    Unsupported,
    NotSent,
    Unknown,
}

impl SteeringOutcome {
    fn status(self) -> &'static str {
        match self {
            Self::Accepted => "accepted",
            Self::Rejected => "rejected",
            Self::Unsupported => "unsupported",
            Self::NotSent => "not-sent",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SteeringIntent {
    pub id: String,
    pub thread_id: String,
    pub turn_id: String,
    pub draft_revision: u32,
    pub status: String,
    pub created_at: i64,
}

impl Catalog {
    /// Record an intent only for an acknowledged, unfinished turn belonging
    /// to this exact scope and a persisted text-only draft revision. A prior
    /// uncertain submission in the same thread must be reviewed first.
    pub fn begin_steering(
        &self,
        scope: &RuntimeScope,
        parent: i64,
        thread: &str,
        turn: &str,
        revision: u32,
    ) -> Result<i64, WorkspaceError> {
        let mut connection = self.connect()?;
        let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let intent = tx
            .query_row(
                "INSERT INTO studio_steer_intents(turn_intent_id, draft_revision)
             SELECT t.id, d.revision FROM turn_intents t
             JOIN studio_drafts d ON d.scope_id = t.scope_id AND d.slot = t.native_thread_id
             WHERE t.id = ?1 AND t.scope_id = ?2 AND t.native_thread_id = ?3
               AND t.native_turn_id = ?4 AND t.finished_status IS NULL
               AND d.revision = ?5 AND d.prompt IS NOT NULL
               AND NOT EXISTS (SELECT 1 FROM studio_draft_attachments a
                   WHERE a.scope_id = d.scope_id AND a.slot = d.slot)
               AND NOT EXISTS (SELECT 1 FROM studio_steer_intents s
                   JOIN turn_intents p ON p.id = s.turn_intent_id
                   WHERE p.scope_id = t.scope_id AND p.native_thread_id = t.native_thread_id
                     AND s.status IN ('pending','unknown'))
             RETURNING id",
                params![parent, scope.id, thread, turn, revision],
                |row| row.get::<_, i64>(0),
            )
            .optional()?
            .ok_or(WorkspaceError::TurnIntent)?;
        tx.commit()?;
        Ok(intent)
    }

    /// Returns true only if native acceptance cleared the original draft.
    /// The caller must reload the draft after completion. Never clear a
    /// concurrently edited revision or clear on unknown/rejected outcomes.
    pub fn finish_steering(
        &self,
        scope: &RuntimeScope,
        intent: i64,
        outcome: SteeringOutcome,
    ) -> Result<bool, WorkspaceError> {
        let mut connection = self.connect()?;
        let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (thread, revision): (String, u32) = tx
            .query_row(
                "SELECT p.native_thread_id, s.draft_revision FROM studio_steer_intents s
             JOIN turn_intents p ON p.id = s.turn_intent_id
             WHERE s.id = ?1 AND p.scope_id = ?2 AND s.status = 'pending'",
                params![intent, scope.id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?
            .ok_or(WorkspaceError::TurnIntent)?;
        let cleared = if outcome == SteeringOutcome::Accepted {
            tx.execute(
                "UPDATE studio_drafts SET prompt = NULL, revision = revision + 1
                 WHERE scope_id = ?1 AND slot = ?2 AND revision = ?3
                   AND prompt IS NOT NULL",
                params![scope.id, thread, revision],
            )? == 1
        } else {
            false
        };
        if tx.execute(
            "UPDATE studio_steer_intents SET status = ?1 WHERE id = ?2 AND status = 'pending'",
            params![outcome.status(), intent],
        )? != 1
        {
            return Err(WorkspaceError::TurnIntent);
        }
        tx.commit()?;
        Ok(cleared)
    }

    pub fn has_unresolved_steering(
        &self,
        scope: &RuntimeScope,
        thread: &str,
    ) -> Result<bool, WorkspaceError> {
        Ok(self.connect()?.query_row(
            "SELECT EXISTS(SELECT 1 FROM studio_steer_intents s
             JOIN turn_intents p ON p.id = s.turn_intent_id
             WHERE p.scope_id = ?1 AND p.native_thread_id = ?2 AND s.status IN ('pending','unknown'))",
            params![scope.id, thread], |row| row.get(0),
        )?)
    }

    pub fn unresolved_steering(
        &self,
        scope: &RuntimeScope,
    ) -> Result<Vec<SteeringIntent>, WorkspaceError> {
        self.steering_recoveries(scope, None)
    }

    pub fn steering_recoveries(
        &self,
        scope: &RuntimeScope,
        thread: Option<&str>,
    ) -> Result<Vec<SteeringIntent>, WorkspaceError> {
        let connection = self.connect()?;
        let mut query = connection.prepare(
            "SELECT s.id, p.native_thread_id, p.native_turn_id, s.draft_revision, s.status, s.created_at
             FROM studio_steer_intents s JOIN turn_intents p ON p.id = s.turn_intent_id
             WHERE p.scope_id = ?1 AND s.status IN ('pending','unknown')
                 AND (?2 IS NULL OR p.native_thread_id = ?2)
             ORDER BY s.id DESC LIMIT 32",
        )?;
        let rows = query.query_map(params![scope.id, thread], |row| {
            Ok(SteeringIntent {
                id: row.get::<_, i64>(0)?.to_string(),
                thread_id: row.get(1)?,
                turn_id: row.get(2)?,
                draft_revision: row.get(3)?,
                status: row.get(4)?,
                created_at: row.get(5)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Review is an explicit human reconciliation of saved native history.
    /// It does not dispatch, clear a draft, or claim that a message was accepted.
    /// Require the parent run to be closed/recovered before reviewing.
    pub fn mark_steering_reviewed(
        &self,
        scope: &RuntimeScope,
        intent: i64,
    ) -> Result<(), WorkspaceError> {
        let changed = self.connect()?.execute(
            "UPDATE studio_steer_intents SET status = 'reviewed'
             WHERE id = ?1 AND status IN ('pending','unknown')
             AND EXISTS (SELECT 1 FROM turn_intents p WHERE p.id = turn_intent_id
                 AND p.scope_id = ?2 AND p.finished_status IS NOT NULL)",
            params![intent, scope.id],
        )?;
        if changed != 1 {
            return Err(WorkspaceError::TurnIntent);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use uuid::Uuid;

    // Synthetic opaque bytes exercise journal SQL without reading/decrypting
    // real drafts; the production draft writer remains DPAPI-protected.
    fn draft(catalog: &Catalog, scope: &RuntimeScope, revision: u32) {
        catalog.connect().unwrap().execute(
            "INSERT INTO studio_drafts(scope_id,slot,revision,prompt) VALUES (?1,'thread',?2,X'01')
             ON CONFLICT(scope_id,slot) DO UPDATE SET revision=excluded.revision,prompt=excluded.prompt",
            params![scope.id,revision],
        ).unwrap();
    }
    fn parent(catalog: &Catalog, scope: &RuntimeScope, turn: &str) -> i64 {
        let id = catalog.record_turn_intent(scope).unwrap();
        catalog.bind_turn_thread(id, "thread").unwrap();
        catalog.bind_native_turn(id, turn).unwrap();
        id
    }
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
    fn revision(catalog: &Catalog, scope: &RuntimeScope) -> (u32, bool) {
        catalog.connect().unwrap().query_row(
            "SELECT revision,prompt IS NOT NULL FROM studio_drafts WHERE scope_id=?1 AND slot='thread'",
            [&scope.id], |row| Ok((row.get(0)?,row.get(1)?)),
        ).unwrap()
    }
    #[test]
    fn only_exact_active_scope_and_revision_can_start_and_accept() {
        let (_temp, catalog, a, b) = fixture();
        let run = parent(&catalog, &a, "turn");
        draft(&catalog, &a, 1);
        assert!(catalog
            .begin_steering(&b, run, "thread", "turn", 1)
            .is_err());
        assert!(catalog
            .begin_steering(&a, run, "thread", "foreign", 1)
            .is_err());
        assert!(catalog
            .begin_steering(&a, run, "thread", "turn", 2)
            .is_err());
        let id = catalog
            .begin_steering(&a, run, "thread", "turn", 1)
            .unwrap();
        assert!(catalog
            .begin_steering(&a, run, "thread", "turn", 1)
            .is_err());
        assert!(catalog
            .finish_steering(&b, id, SteeringOutcome::Accepted)
            .is_err());
        assert!(catalog
            .finish_steering(&a, id, SteeringOutcome::Accepted)
            .unwrap());
        assert_eq!(revision(&catalog, &a), (2, false));
        assert!(catalog
            .finish_steering(&a, id, SteeringOutcome::Accepted)
            .is_err());
        assert!(catalog.unresolved_steering(&a).unwrap().is_empty());
    }
    #[test]
    fn unknown_survives_reopen_and_blocks_new_intents_until_reviewed() {
        let (temp, catalog, a, b) = fixture();
        let run = parent(&catalog, &a, "turn");
        draft(&catalog, &a, 1);
        let id = catalog
            .begin_steering(&a, run, "thread", "turn", 1)
            .unwrap();
        assert!(!catalog
            .finish_steering(&a, id, SteeringOutcome::Unknown)
            .unwrap());
        let reopened = Catalog::new(temp.path());
        assert_eq!(revision(&reopened, &a), (1, true));
        assert_eq!(
            reopened.unresolved_steering(&a).unwrap()[0].status,
            "unknown"
        );
        assert!(reopened.unresolved_steering(&b).unwrap().is_empty());
        assert!(reopened.has_unresolved_steering(&a, "thread").unwrap());
        assert!(!reopened
            .has_unresolved_steering(&a, "other-thread")
            .unwrap());
        assert!(!reopened.has_unresolved_steering(&b, "thread").unwrap());
        assert_eq!(
            reopened
                .steering_recoveries(&a, Some("thread"))
                .unwrap()
                .len(),
            1
        );
        assert!(reopened
            .steering_recoveries(&a, Some("other-thread"))
            .unwrap()
            .is_empty());
        assert!(reopened.mark_steering_reviewed(&a, id).is_err());
        reopened.finish_turn_intent(run, "completed").unwrap();
        let next = parent(&reopened, &a, "next");
        assert!(reopened
            .begin_steering(&a, next, "thread", "next", 1)
            .is_err());
        reopened.mark_steering_reviewed(&a, id).unwrap();
        assert!(!reopened.has_unresolved_steering(&a, "thread").unwrap());
        assert!(reopened
            .begin_steering(&a, next, "thread", "next", 1)
            .is_ok());
    }
    #[test]
    fn acceptance_does_not_clear_newer_draft_and_rejection_preserves_text() {
        let (_temp, catalog, a, _b) = fixture();
        let run = parent(&catalog, &a, "turn");
        draft(&catalog, &a, 1);
        let id = catalog
            .begin_steering(&a, run, "thread", "turn", 1)
            .unwrap();
        draft(&catalog, &a, 2);
        assert!(!catalog
            .finish_steering(&a, id, SteeringOutcome::Accepted)
            .unwrap());
        assert_eq!(revision(&catalog, &a), (2, true));
        let next = catalog
            .begin_steering(&a, run, "thread", "turn", 2)
            .unwrap();
        assert!(!catalog
            .finish_steering(&a, next, SteeringOutcome::Rejected)
            .unwrap());
        assert_eq!(revision(&catalog, &a), (2, true));
    }
}
