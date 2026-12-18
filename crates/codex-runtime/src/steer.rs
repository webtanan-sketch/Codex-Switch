//! Text-only steering of an acknowledged native turn.
//! A request is never replayed, never changes execution policy, and is
//! correlated by both the transport request ID and expected native turn ID.
use crate::{chat::MAX_PROMPT_BYTES, transport::Transport, ProbeError, TIMEOUT};
use serde_json::{json, Value};
use std::{
    io::Write,
    sync::mpsc,
    time::{Duration, Instant},
};

const MAX_QUEUE_AGE: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SteerResult {
    Accepted,
    Rejected,
    Unsupported,
    NotSent,
    Unknown,
}

/// The caller must retain the draft until a matching native acknowledgement.
/// A disconnected result receiver is not permission to resend.
pub struct SteerRequest {
    expected_turn: String,
    prompt: String,
    queued_at: Instant,
    reply: Option<mpsc::Sender<SteerResult>>,
}

impl SteerRequest {
    pub fn new(expected_turn: String, prompt: String) -> (Self, mpsc::Receiver<SteerResult>) {
        let (reply, result) = mpsc::channel();
        (
            Self {
                expected_turn,
                prompt,
                queued_at: Instant::now(),
                reply: Some(reply),
            },
            result,
        )
    }

    fn finish(&mut self, result: SteerResult) {
        if let Some(reply) = self.reply.take() {
            let _ = reply.send(result);
        }
    }

    pub(super) fn dispatch(
        mut self,
        transport: &mut Transport<impl Write>,
        thread: &str,
        turn: &str,
    ) -> Result<Option<PendingSteer>, ProbeError> {
        if self.expected_turn != turn
            || self.prompt.trim().is_empty()
            || self.prompt.len() > MAX_PROMPT_BYTES
            || self.queued_at.elapsed() >= MAX_QUEUE_AGE
        {
            self.finish(SteerResult::NotSent);
            return Ok(None);
        }
        let params = json!({"threadId": thread, "expectedTurnId": turn,
            "input": [{"type":"text","text":self.prompt,"text_elements":[]}]});
        // A failed write may have partially reached the native process.
        let id = match transport.dispatch("turn/steer", params) {
            Ok(id) => id,
            Err(error) => {
                self.finish(SteerResult::Unknown);
                return Err(error);
            }
        };
        Ok(Some(PendingSteer {
            id,
            turn: turn.to_owned(),
            sent_at: Instant::now(),
            reply: self.reply.take(),
        }))
    }
}

impl Drop for SteerRequest {
    fn drop(&mut self) {
        self.finish(SteerResult::NotSent);
    }
}

pub(super) struct PendingSteer {
    pub(super) id: u64,
    turn: String,
    sent_at: Instant,
    reply: Option<mpsc::Sender<SteerResult>>,
}

impl PendingSteer {
    fn report(&mut self, result: SteerResult) {
        if let Some(reply) = self.reply.take() {
            let _ = reply.send(result);
        }
    }

    pub(super) fn check_timeout(&mut self) -> bool {
        if self.sent_at.elapsed() >= TIMEOUT {
            // Keep the wire ID to correlate a late response. Do not retry.
            self.report(SteerResult::Unknown);
            true
        } else {
            false
        }
    }

    pub(super) fn accepted(mut self, value: &Value) -> Result<(), ProbeError> {
        if value["turnId"].as_str() != Some(self.turn.as_str()) {
            self.report(SteerResult::Unknown);
            return Err(ProbeError::Protocol);
        }
        self.report(SteerResult::Accepted);
        Ok(())
    }

    pub(super) fn rejected(mut self, code: i64) {
        self.report(if code == -32601 {
            SteerResult::Unsupported
        } else {
            SteerResult::Rejected
        });
    }
}

impl Drop for PendingSteer {
    fn drop(&mut self) {
        // Terminal event, transport loss, or mismatched response before an
        // acknowledgement: the caller must reconcile history, not replay.
        self.report(SteerResult::Unknown);
    }
}
