use crate::history::valid_id;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const MAX_STUDIO_TOKENS: u64 = 9_007_199_254_740_991;
pub(super) const USAGE_METHOD: &str = "thread/tokenUsage/updated";
const MAX_EARLY_UPDATES: usize = 16;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenCounts {
    pub input_tokens: u64,
    pub cached_input_tokens: u64,
    pub cache_write_input_tokens: Option<u64>,
    pub output_tokens: u64,
    pub reasoning_output_tokens: u64,
    pub total_tokens: u64,
}

impl TokenCounts {
    fn valid(self) -> bool {
        [
            self.input_tokens,
            self.cached_input_tokens,
            self.cache_write_input_tokens.unwrap_or(0),
            self.output_tokens,
            self.reasoning_output_tokens,
            self.total_tokens,
        ]
        .into_iter()
        .all(|count| count <= MAX_STUDIO_TOKENS)
    }

    fn since(self, base: Self) -> Option<Self> {
        let cache_write_input_tokens =
            match (self.cache_write_input_tokens, base.cache_write_input_tokens) {
                (Some(current), Some(previous)) => Some(current.checked_sub(previous)?),
                _ => None,
            };
        Some(Self {
            input_tokens: self.input_tokens.checked_sub(base.input_tokens)?,
            cached_input_tokens: self
                .cached_input_tokens
                .checked_sub(base.cached_input_tokens)?,
            cache_write_input_tokens,
            output_tokens: self.output_tokens.checked_sub(base.output_tokens)?,
            reasoning_output_tokens: self
                .reasoning_output_tokens
                .checked_sub(base.reasoning_output_tokens)?,
            total_tokens: self.total_tokens.checked_sub(base.total_tokens)?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnUsage {
    pub thread: TokenCounts,
    pub latest: TokenCounts,
    pub turn: Option<TokenCounts>,
    pub model_context_window: Option<u64>,
    pub budget: Option<u64>,
    pub budget_reached: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireUsage {
    total: TokenCounts,
    last: TokenCounts,
    model_context_window: Option<u64>,
}

pub(super) struct UsageUpdate {
    turn: String,
    counts: WireUsage,
}

pub(super) fn usage_update(thread: &str, params: &Value) -> Option<UsageUpdate> {
    if params["threadId"] != thread {
        return None;
    }
    let turn = params["turnId"].as_str().filter(|id| valid_id(id))?;
    let mut counts: WireUsage = serde_json::from_value(params["tokenUsage"].clone()).ok()?;
    if !counts.total.valid() || !counts.last.valid() {
        return None;
    }
    counts.model_context_window = counts
        .model_context_window
        .filter(|size| (1..=MAX_STUDIO_TOKENS).contains(size));
    Some(UsageUpdate {
        turn: turn.to_owned(),
        counts,
    })
}

pub(super) struct UsageTracker {
    resumed: bool,
    base: Option<TokenCounts>,
    pending: Vec<UsageUpdate>,
    observed: Option<TurnUsage>,
    budget: Option<u64>,
    budget_reached: bool,
}

impl UsageTracker {
    #[cfg(test)]
    pub(super) fn new(resumed: bool, restored: Option<UsageUpdate>, budget: Option<u64>) -> Self {
        Self::with_checkpoint(resumed, restored, None, budget)
    }

    pub(super) fn with_checkpoint(
        resumed: bool,
        restored: Option<UsageUpdate>,
        checkpoint: Option<TokenCounts>,
        budget: Option<u64>,
    ) -> Self {
        let base = if resumed {
            checkpoint
        } else {
            Some(TokenCounts {
                cache_write_input_tokens: Some(0),
                ..TokenCounts::default()
            })
        };
        Self {
            resumed,
            base,
            pending: restored.into_iter().collect(),
            observed: None,
            budget,
            budget_reached: false,
        }
    }

    pub(super) fn received(
        &mut self,
        update: UsageUpdate,
        acknowledged: Option<&str>,
    ) -> Option<TurnUsage> {
        if let Some(turn) = acknowledged {
            return (update.turn == turn)
                .then(|| self.apply(update.counts))
                .flatten();
        }
        if self.pending.len() == MAX_EARLY_UPDATES {
            // Losing early events can hide a counter reset or the native replay.
            self.base = None;
            self.resumed = false;
            self.pending.remove(0);
        }
        self.pending.push(update);
        None
    }

    pub(super) fn acknowledged(&mut self, turn: &str) -> Option<TurnUsage> {
        let mut published = None;
        for update in std::mem::take(&mut self.pending) {
            if update.turn == turn {
                if let Some(sample) = self.apply(update.counts) {
                    published = Some(sample);
                }
            } else if self.resumed && self.observed.is_none() {
                // The native resume replay belongs to a prior turn. A saved local
                // checkpoint may miss intervening IDE work and cannot replace it.
                self.base = Some(update.counts.total);
            }
        }
        published
    }

    fn apply(&mut self, counts: WireUsage) -> Option<TurnUsage> {
        let current = counts.total;
        if self
            .observed
            .is_some_and(|prior| current.since(prior.thread).is_none())
        {
            self.base = None;
        }
        let turn = self.base.and_then(|start| current.since(start));
        if turn.is_none() {
            self.base = None;
        }
        self.budget_reached |= self
            .budget
            .zip(turn)
            .is_some_and(|(limit, usage)| usage.total_tokens >= limit);
        let update = TurnUsage {
            thread: current,
            latest: counts.last,
            turn,
            model_context_window: counts.model_context_window,
            budget: self.budget,
            budget_reached: self.budget_reached,
        };
        if self.observed == Some(update) {
            return None;
        }
        self.observed = Some(update);
        Some(update)
    }

    pub(super) fn budget_reached(&self) -> bool {
        self.budget_reached
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn update(value: u64) -> UsageUpdate {
        let payload = json!({"threadId":"fixture-thread","turnId":"fixture-turn","tokenUsage":{
            "last":{"inputTokens":3,"cachedInputTokens":0,"outputTokens":2,"reasoningOutputTokens":0,"totalTokens":5},
            "total":{"inputTokens":value,"cachedInputTokens":0,"outputTokens":0,"reasoningOutputTokens":0,"totalTokens":value},
            "modelContextWindow":1000
        }});
        usage_update("fixture-thread", &payload).unwrap()
    }

    #[test]
    fn a_missing_resume_checkpoint_never_infers_turn_spend_from_the_last_request() {
        let mut tracker = UsageTracker::new(true, None, Some(1));
        let sample = tracker.received(update(42), Some("fixture-turn")).unwrap();
        assert_eq!(sample.thread.total_tokens, 42);
        assert_eq!(sample.latest.total_tokens, 5);
        assert!(sample.turn.is_none());
        assert!(!tracker.budget_reached());
    }

    #[test]
    fn a_persistent_session_checkpoint_measures_a_resumed_turn_without_a_replay() {
        let checkpoint = TokenCounts {
            input_tokens: 10,
            cache_write_input_tokens: Some(0),
            total_tokens: 10,
            ..TokenCounts::default()
        };
        let mut tracker = UsageTracker::with_checkpoint(true, None, Some(checkpoint), Some(2));
        let sample = tracker.received(update(12), Some("fixture-turn")).unwrap();
        assert_eq!(sample.turn.unwrap().total_tokens, 2);
        assert!(sample.budget_reached);
        assert!(tracker.budget_reached());
    }

    #[test]
    fn duplicate_snapshots_do_not_accumulate_and_a_reset_invalidates_the_difference() {
        let mut tracker = UsageTracker::new(false, None, Some(30));
        assert_eq!(
            tracker
                .received(update(8), Some("fixture-turn"))
                .unwrap()
                .turn
                .unwrap()
                .total_tokens,
            8
        );
        assert!(tracker.received(update(8), Some("fixture-turn")).is_none());
        assert!(tracker
            .received(update(3), Some("fixture-turn"))
            .unwrap()
            .turn
            .is_none());
        assert!(tracker
            .received(update(40), Some("fixture-turn"))
            .unwrap()
            .turn
            .is_none());
        assert!(!tracker.budget_reached());
    }
}
