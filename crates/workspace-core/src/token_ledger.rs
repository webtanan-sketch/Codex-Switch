use crate::{Catalog, RuntimeScope, WorkspaceError};
use rusqlite::{params, Connection};
use serde::Serialize;

const MAX_EXACT_COUNT: i64 = (1 << 53) - 1;
const RECENT_SAMPLES: i64 = 12;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenTally {
    pub input_tokens: i64,
    pub cached_input_tokens: i64,
    pub cache_write_input_tokens: Option<i64>,
    pub output_tokens: i64,
    pub reasoning_output_tokens: i64,
    pub total_tokens: i64,
}

pub struct TurnTokenRecord<'a> {
    pub model: &'a str,
    pub turn: Option<TokenTally>,
    pub thread_tokens: i64,
    pub budget_tokens: Option<i64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenLedger {
    pub project: UsageTotals,
    pub thread: Option<UsageTotals>,
    pub recent: Vec<UsageEntry>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageTotals {
    pub recorded_turns: i64,
    pub measured_turns: i64,
    pub total_tokens: Option<i64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageEntry {
    pub model: String,
    pub provider: String,
    pub turn: Option<TokenTally>,
    pub thread_tokens: i64,
    pub budget_tokens: Option<i64>,
    pub recorded_at: i64,
}

impl Catalog {
    pub fn record_codex_usage(
        &self,
        scope: &RuntimeScope,
        intent: i64,
        usage: TurnTokenRecord<'_>,
    ) -> Result<(), WorkspaceError> {
        let turn = usage.turn;
        if [
            Some(usage.thread_tokens),
            usage.budget_tokens,
            turn.map(|count| count.total_tokens),
            turn.map(|count| count.input_tokens),
            turn.map(|count| count.cached_input_tokens),
            turn.and_then(|count| count.cache_write_input_tokens),
            turn.map(|count| count.output_tokens),
            turn.map(|count| count.reasoning_output_tokens),
        ]
        .into_iter()
        .flatten()
        .any(|count| !(0..=MAX_EXACT_COUNT).contains(&count))
            || usage.budget_tokens == Some(0)
        {
            return Err(WorkspaceError::Storage);
        }
        let model = if usage.model.is_empty()
            || usage.model.len() > 96
            || !usage
                .model
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'_' | b':'))
            || usage.model.starts_with("sk-")
        {
            "unknown"
        } else {
            usage.model
        };
        let rows = self.connect()?.execute(
            "INSERT INTO studio_turn_usage (scope_id, native_thread_id, native_turn_id, intent_id, provider, model,
                input_tokens, cached_input_tokens, cache_write_input_tokens, output_tokens, reasoning_output_tokens,
                turn_tokens, thread_tokens, budget_tokens)
             SELECT scope_id, native_thread_id, native_turn_id, id, 'openai', ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11
             FROM turn_intents WHERE id = ?1 AND scope_id = ?2 AND native_turn_id IS NOT NULL
                AND native_thread_id IS NOT NULL AND finished_status IS NULL
             ON CONFLICT(scope_id, native_thread_id, native_turn_id) DO UPDATE SET
                input_tokens = excluded.input_tokens, cached_input_tokens = excluded.cached_input_tokens,
                cache_write_input_tokens = excluded.cache_write_input_tokens, output_tokens = excluded.output_tokens,
                reasoning_output_tokens = excluded.reasoning_output_tokens, turn_tokens = excluded.turn_tokens,
                thread_tokens = excluded.thread_tokens, budget_tokens = excluded.budget_tokens, recorded_at = unixepoch()
             WHERE studio_turn_usage.intent_id = excluded.intent_id",
            params![
                intent, scope.id, model,
                turn.map(|count| count.input_tokens), turn.map(|count| count.cached_input_tokens),
                turn.and_then(|count| count.cache_write_input_tokens), turn.map(|count| count.output_tokens),
                turn.map(|count| count.reasoning_output_tokens), turn.map(|count| count.total_tokens),
                usage.thread_tokens, usage.budget_tokens,
            ],
        )?;
        if rows != 1 {
            return Err(WorkspaceError::Storage);
        }
        Ok(())
    }

    pub fn token_ledger(
        &self,
        scope: &RuntimeScope,
        thread: Option<&str>,
    ) -> Result<TokenLedger, WorkspaceError> {
        let mut connection = self.connect()?;
        let snapshot = connection.transaction()?;
        let project = totals(&snapshot, &scope.id, None)?;
        let thread_totals = thread
            .map(|thread| totals(&snapshot, &scope.id, Some(thread)))
            .transpose()?;
        let recent = {
            let mut query = snapshot.prepare(
                "SELECT model, provider, input_tokens, cached_input_tokens, cache_write_input_tokens,
                    output_tokens, reasoning_output_tokens, turn_tokens, thread_tokens, budget_tokens, recorded_at
                 FROM studio_turn_usage WHERE scope_id = ?1 AND (?2 IS NULL OR native_thread_id = ?2)
                 ORDER BY intent_id DESC LIMIT ?3",
            )?;
            let rows = query.query_map(params![scope.id, thread, RECENT_SAMPLES], |row| {
                let turn_tokens = row.get::<_, Option<i64>>(7)?;
                let turn = turn_tokens
                    .map(|total_tokens| -> rusqlite::Result<TokenTally> {
                        Ok(TokenTally {
                            total_tokens,
                            input_tokens: row.get(2)?,
                            cached_input_tokens: row.get(3)?,
                            cache_write_input_tokens: row.get(4)?,
                            output_tokens: row.get(5)?,
                            reasoning_output_tokens: row.get(6)?,
                        })
                    })
                    .transpose()?;
                Ok(UsageEntry {
                    model: row.get(0)?,
                    provider: row.get(1)?,
                    turn,
                    thread_tokens: row.get(8)?,
                    budget_tokens: row.get(9)?,
                    recorded_at: row.get(10)?,
                })
            })?;
            rows.collect::<Result<Vec<_>, _>>()?
        };
        snapshot.commit()?;
        Ok(TokenLedger {
            project,
            thread: thread_totals,
            recent,
        })
    }
}

fn totals(
    connection: &Connection,
    scope: &str,
    thread: Option<&str>,
) -> rusqlite::Result<UsageTotals> {
    connection.query_row(
        "SELECT COUNT(*), COUNT(turn_tokens),
           CASE WHEN COUNT(turn_tokens) > 0 AND TOTAL(turn_tokens) <= ?3 THEN CAST(TOTAL(turn_tokens) AS INTEGER) END
         FROM studio_turn_usage WHERE scope_id = ?1 AND (?2 IS NULL OR native_thread_id = ?2)",
        params![scope, thread, MAX_EXACT_COUNT],
        |row| Ok(UsageTotals { recorded_turns: row.get(0)?, measured_turns: row.get(1)?, total_tokens: row.get(2)? }),
    )
}
