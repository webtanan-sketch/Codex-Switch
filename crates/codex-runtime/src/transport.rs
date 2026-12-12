use crate::ProbeError;
use serde::{de::DeserializeOwned, Deserialize, Deserializer};
use serde_json::{json, Value};
use std::{
    io::{BufRead, Read, Write},
    sync::mpsc,
    time::{Duration, Instant},
};

pub(super) const MAX_FRAME: usize = 512 * 1024;
pub(super) const QUEUE_DEPTH: usize = 4;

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
}

impl<W: Write> Transport<W> {
    pub(super) fn new(input: W, output: mpsc::Receiver<Result<Frame, ProbeError>>) -> Self {
        Self {
            input,
            output,
            next_id: 1,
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
        let id = self.next_id;
        self.next_id = id.checked_add(1).ok_or(ProbeError::Protocol)?;
        self.send(&json!({"id":id, "method":method, "params":params}))?;
        Ok(id)
    }

    pub(super) fn receive(&self, timeout: Duration) -> Result<Option<Frame>, ProbeError> {
        match self.output.recv_timeout(timeout) {
            Ok(frame) => frame.map(Some),
            Err(mpsc::RecvTimeoutError::Timeout) => Ok(None),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(ProbeError::Disconnected),
        }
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
        serde_json::to_writer(&mut self.input, frame).map_err(|_| ProbeError::Disconnected)?;
        self.input
            .write_all(b"\n")
            .and_then(|()| self.input.flush())
            .map_err(|_| ProbeError::Disconnected)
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
