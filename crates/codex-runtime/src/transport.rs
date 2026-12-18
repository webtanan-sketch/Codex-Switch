use crate::ProbeError;
use serde::{de::DeserializeOwned, Deserialize, Deserializer};
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    io::{BufRead, Read, Write},
    sync::mpsc,
    time::{Duration, Instant},
};

pub(super) const MAX_FRAME: usize = 512 * 1024;
pub(super) const QUEUE_DEPTH: usize = 4;
// turn/start, interrupt and steering are the largest current overlap.
const MAX_OUTSTANDING: usize = 8;

pub(super) enum Frame {
    Result(u64, Value),
    Rejected(u64, i64),
    Notification {
        method: String,
        params: Value,
    },
    ServerRequest {
        id: Value,
        method: String,
        params: Value,
    },
}

#[derive(Deserialize)]
struct Envelope {
    #[serde(default, deserialize_with = "present")]
    method: Option<Value>,
    #[serde(default, deserialize_with = "present")]
    id: Option<Value>,
    #[serde(default, deserialize_with = "present")]
    result: Option<Value>,
    #[serde(default, deserialize_with = "present")]
    error: Option<Value>,
    #[serde(default)]
    params: Value,
}

fn present<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Value>, D::Error> {
    Value::deserialize(deserializer).map(Some)
}

pub(super) struct Transport<W> {
    input: W,
    output: mpsc::Receiver<Result<Frame, ProbeError>>,
    next_id: u64,
    outstanding: BTreeSet<u64>,
    tainted: bool,
}

impl<W: Write> Transport<W> {
    pub(super) fn new(input: W, output: mpsc::Receiver<Result<Frame, ProbeError>>) -> Self {
        Self {
            input,
            output,
            next_id: 1,
            outstanding: BTreeSet::new(),
            tainted: false,
        }
    }

    pub(super) fn request<T: DeserializeOwned>(
        &mut self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<T, ProbeError> {
        self.request_observing(method, params, timeout, |_, _| ())
    }

    pub(super) fn request_observing<T: DeserializeOwned>(
        &mut self,
        method: &str,
        params: Value,
        timeout: Duration,
        mut notify: impl FnMut(&str, &Value),
    ) -> Result<T, ProbeError> {
        let id = self.dispatch(method, params)?;
        let deadline = Instant::now() + timeout;
        loop {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .ok_or(ProbeError::Timeout)?;
            match self.receive(remaining)?.ok_or(ProbeError::Timeout)? {
                Frame::Result(reply_id, value) if reply_id == id => {
                    return serde_json::from_value(value).map_err(|_| ProbeError::Protocol);
                }
                Frame::Rejected(reply_id, code) if reply_id == id => {
                    return Err(if code == -32601 {
                        ProbeError::Unsupported
                    } else {
                        ProbeError::Rejected
                    });
                }
                Frame::Notification { method, params } => notify(&method, &params),
                Frame::ServerRequest { .. } => return Err(ProbeError::ServerRequest),
                _ => return Err(ProbeError::Protocol),
            }
        }
    }

    pub(super) fn dispatch(&mut self, method: &str, params: Value) -> Result<u64, ProbeError> {
        if self.tainted || self.outstanding.len() >= MAX_OUTSTANDING {
            return Err(ProbeError::Protocol);
        }
        let id = self.next_id;
        self.next_id = id.checked_add(1).ok_or(ProbeError::Protocol)?;
        // Register before writing: partial writes are ambiguous and cannot
        // safely be replayed or forgotten by a future connection owner.
        self.outstanding.insert(id);
        if let Err(error) = self.send(&json!({"id":id, "method":method, "params":params})) {
            self.tainted = true;
            return Err(error);
        }
        Ok(id)
    }

    pub(super) fn receive(&mut self, timeout: Duration) -> Result<Option<Frame>, ProbeError> {
        let frame = match self.output.recv_timeout(timeout) {
            Ok(Ok(frame)) => frame,
            Ok(Err(error)) => {
                self.tainted = true;
                return Err(error);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => return Ok(None),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                self.tainted = true;
                return Err(ProbeError::Disconnected);
            }
        };
        if let Frame::Result(id, _) | Frame::Rejected(id, _) = &frame {
            if !self.outstanding.remove(id) {
                self.tainted = true;
                return Err(ProbeError::Protocol);
            }
        }
        Ok(Some(frame))
    }

    /// Only the wire request ledger is checked here, not native thread state,
    /// server requests, authorization or configuration freshness.
    fn has_pending_replies(&self) -> bool {
        !self.outstanding.is_empty()
    }

    /// At the end of a successful one-shot operation, briefly drain late
    /// replies before closing. Never initiate a request or acknowledge a
    /// server request during retirement. A dirty connection is still closed.
    pub(super) fn settle_before_close(&mut self, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        while !self.tainted && self.has_pending_replies() {
            let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                break;
            };
            if remaining.is_zero() {
                break;
            }
            match self.receive(remaining) {
                Ok(Some(Frame::Result(..) | Frame::Rejected(..) | Frame::Notification { .. })) => {}
                Ok(Some(Frame::ServerRequest { .. })) => {
                    self.tainted = true;
                    break;
                }
                Ok(None) | Err(_) => break,
            }
        }
    }

    pub(super) fn reusable(&self) -> bool {
        !self.tainted && !self.has_pending_replies()
    }

    pub(super) fn ready(&mut self) -> Result<(), ProbeError> {
        self.send(&json!({"method": "initialized"}))
    }

    pub(super) fn decide(&mut self, id: &Value, decision: &str) -> Result<(), ProbeError> {
        self.send(&json!({"id": id, "result": {"decision": decision}}))
    }

    pub(super) fn close_input(self) -> mpsc::Receiver<Result<Frame, ProbeError>> {
        self.output
    }

    fn send(&mut self, frame: &Value) -> Result<(), ProbeError> {
        if self.tainted {
            return Err(ProbeError::Protocol);
        }
        let result = serde_json::to_writer(&mut self.input, frame)
            .map_err(|_| ProbeError::Disconnected)
            .and_then(|()| {
                self.input
                    .write_all(b"\n")
                    .and_then(|()| self.input.flush())
                    .map_err(|_| ProbeError::Disconnected)
            });
        if result.is_err() {
            self.tainted = true;
        }
        result
    }
}

pub(super) fn read_frame(
    output: &mut impl BufRead,
    line: &mut Vec<u8>,
) -> Result<Frame, ProbeError> {
    line.clear();
    let count = Read::take(output, (MAX_FRAME + 1) as u64)
        .read_until(b'\n', line)
        .map_err(|_| ProbeError::Disconnected)?;
    if count == 0 {
        return Err(ProbeError::Disconnected);
    }
    if count > MAX_FRAME || !line.ends_with(b"\n") {
        return Err(ProbeError::Protocol);
    }

    let frame: Envelope = serde_json::from_slice(line).map_err(|_| ProbeError::Protocol)?;
    match (frame.method, frame.id, frame.result, frame.error) {
        (Some(Value::String(method)), id, None, None) if !method.is_empty() => match id {
            None => Ok(Frame::Notification {
                method,
                params: frame.params,
            }),
            Some(id)
                if id
                    .as_str()
                    .is_some_and(|id| !id.is_empty() && id.len() <= 256)
                    || id.as_i64().is_some()
                    || id.as_u64().is_some() =>
            {
                Ok(Frame::ServerRequest {
                    id,
                    method,
                    params: frame.params,
                })
            }
            _ => Err(ProbeError::Protocol),
        },
        (None, Some(id), Some(result), None) => Ok(Frame::Result(
            id.as_u64().ok_or(ProbeError::Protocol)?,
            result,
        )),
        (None, Some(id), None, Some(error)) => Ok(Frame::Rejected(
            id.as_u64().ok_or(ProbeError::Protocol)?,
            error["code"].as_i64().ok_or(ProbeError::Protocol)?,
        )),
        _ => Err(ProbeError::Protocol),
    }
}

#[cfg(test)]
mod ledger_tests {
    use super::*;
    use std::io;

    #[test]
    fn replies_can_arrive_in_any_order_but_only_once() {
        let (sender, receiver) = mpsc::channel();
        let mut transport = Transport::new(Vec::new(), receiver);
        let first = transport.dispatch("first", json!({})).unwrap();
        let second = transport.dispatch("second", json!({})).unwrap();
        sender.send(Ok(Frame::Result(second, json!({})))).unwrap();
        sender.send(Ok(Frame::Rejected(first, -32602))).unwrap();
        sender.send(Ok(Frame::Result(second, json!({})))).unwrap();
        assert!(
            matches!(transport.receive(Duration::ZERO), Ok(Some(Frame::Result(id,_))) if id == second)
        );
        assert!(transport.has_pending_replies());
        assert!(
            matches!(transport.receive(Duration::ZERO), Ok(Some(Frame::Rejected(id,_))) if id == first)
        );
        assert!(!transport.has_pending_replies());
        assert!(matches!(
            transport.receive(Duration::ZERO),
            Err(ProbeError::Protocol)
        ));
        assert_eq!(
            transport.dispatch("again", json!({})),
            Err(ProbeError::Protocol)
        );
    }

    #[test]
    fn bounded_ledger_does_not_send_extra_requests() {
        let (_sender, receiver) = mpsc::channel();
        let mut transport = Transport::new(Vec::new(), receiver);
        for _ in 0..MAX_OUTSTANDING {
            transport.dispatch("test", json!({})).unwrap();
        }
        assert_eq!(
            transport.dispatch("extra", json!({})),
            Err(ProbeError::Protocol)
        );
        assert_eq!(transport.outstanding.len(), MAX_OUTSTANDING);
        assert_eq!(
            transport
                .input
                .iter()
                .filter(|byte| **byte == b'\n')
                .count(),
            MAX_OUTSTANDING
        );
    }

    #[test]
    fn write_failure_is_ambiguous_and_retires_transport() {
        struct Broken;
        impl Write for Broken {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::ErrorKind::BrokenPipe.into())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let (_sender, receiver) = mpsc::channel();
        let mut transport = Transport::new(Broken, receiver);
        assert_eq!(
            transport.dispatch("test", json!({})),
            Err(ProbeError::Disconnected)
        );
        assert!(transport.has_pending_replies());
        assert_eq!(
            transport.dispatch("retry", json!({})),
            Err(ProbeError::Protocol)
        );
    }

    #[test]
    fn retirement_drains_only_existing_replies_and_never_approves() {
        let (sender, receiver) = mpsc::channel();
        let mut transport = Transport::new(Vec::new(), receiver);
        let id = transport.dispatch("test", json!({})).unwrap();
        sender.send(Ok(Frame::Result(id, json!({})))).unwrap();
        transport.settle_before_close(Duration::from_secs(1));
        assert!(!transport.has_pending_replies());
        let _id = transport.dispatch("test", json!({})).unwrap();
        sender
            .send(Ok(Frame::ServerRequest {
                id: json!(99),
                method: "approval".into(),
                params: json!({}),
            }))
            .unwrap();
        transport.settle_before_close(Duration::from_secs(1));
        assert!(transport.has_pending_replies());
        assert!(transport.tainted);
        assert_eq!(
            transport
                .input
                .iter()
                .filter(|byte| **byte == b'\n')
                .count(),
            2
        );
    }
}
