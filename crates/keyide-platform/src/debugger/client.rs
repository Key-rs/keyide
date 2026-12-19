//! DAP 客户端纯状态机与中性调试请求转换。
//!
//! 不持有进程：写线程从 std::sync::mpsc 通道收取 JSON 写到适配器 stdin；读线程调用
//! `handle_incoming`；fake transport 单测可直接喂 JSON 构造响应与事件。
//! 中性调试请求方法在 `requests` 子模块。

mod requests;

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use futures::StreamExt as _;
use futures::channel::{mpsc, oneshot};
use serde_json::{Value, json};

use super::types::{
    Breakpoint, DebugClientInfo, DebugError, DebugEvent, DebugFuture, DebugReverseRequestHandler,
    StoppedEvent,
};

struct ClientInner {
    next_seq: AtomicI64,
    outgoing: Mutex<Option<Sender<Value>>>,
    pending: Mutex<HashMap<i64, oneshot::Sender<Result<Value, DebugError>>>>,
    events: Mutex<Option<mpsc::UnboundedSender<DebugEvent>>>,
    reverse_handler: Mutex<Option<DebugReverseRequestHandler>>,
    client_info: Mutex<DebugClientInfo>,
    closed: AtomicBool,
}

/// 前台可消费的调试事件流（适配器进程退出/协议结束时收到 `ConnectionClosed`）。
pub struct DebugEventStream {
    receiver: mpsc::UnboundedReceiver<DebugEvent>,
}

impl DebugEventStream {
    pub async fn next(&mut self) -> Option<DebugEvent> {
        self.receiver.next().await
    }
}

#[derive(Clone)]
pub struct DapClient {
    inner: Arc<ClientInner>,
}

impl DapClient {
    pub(crate) fn new(outgoing: Sender<Value>) -> (Self, DebugEventStream) {
        let (event_tx, event_rx) = mpsc::unbounded();
        let client = Self {
            inner: Arc::new(ClientInner {
                next_seq: AtomicI64::new(1),
                outgoing: Mutex::new(Some(outgoing)),
                pending: Mutex::new(HashMap::new()),
                events: Mutex::new(Some(event_tx)),
                reverse_handler: Mutex::new(None),
                client_info: Mutex::new(DebugClientInfo::default()),
                closed: AtomicBool::new(false),
            }),
        };
        (client, DebugEventStream { receiver: event_rx })
    }

    /// 由产品/调用方注入 DAP 客户端身份；平台默认保持中性。
    pub fn set_client_info(&self, info: DebugClientInfo) {
        *self.inner.client_info.lock().expect("client info lock") = info;
    }

    pub fn client_info(&self) -> DebugClientInfo {
        self.inner
            .client_info
            .lock()
            .expect("client info lock")
            .clone()
    }

    fn next_seq(&self) -> i64 {
        self.inner.next_seq.fetch_add(1, Ordering::SeqCst)
    }

    /// 设置适配器反向请求处理函数；未设置时默认回复“不支持”。
    pub fn set_reverse_request_handler<F>(&self, handler: F)
    where
        F: Fn(&str, &Value) -> Result<Value, String> + Send + Sync + 'static,
    {
        *self
            .inner
            .reverse_handler
            .lock()
            .expect("reverse handler lock") = Some(Arc::new(handler));
    }

    pub fn clear_reverse_request_handler(&self) {
        *self
            .inner
            .reverse_handler
            .lock()
            .expect("reverse handler lock") = None;
    }

    fn send(&self, value: Value) -> bool {
        let outgoing = self.inner.outgoing.lock().expect("outgoing lock").clone();
        outgoing.is_some_and(|sender| sender.send(value).is_ok())
    }

    fn emit(&self, event: DebugEvent) {
        let events = self.inner.events.lock().expect("events lock").clone();
        if let Some(sender) = events {
            let _ = sender.unbounded_send(event);
        }
    }

    fn request(&self, command: &str, arguments: Value) -> DebugFuture<Value> {
        if self.inner.closed.load(Ordering::SeqCst) {
            return Box::pin(async { Err(DebugError::Disconnected) });
        }
        let seq = self.next_seq();
        let (sender, receiver) = oneshot::channel();
        self.inner
            .pending
            .lock()
            .expect("pending lock")
            .insert(seq, sender);
        let message = json!({
            "seq": seq,
            "type": "request",
            "command": command,
            "arguments": arguments,
        });
        if !self.send(message) {
            self.inner
                .pending
                .lock()
                .expect("pending lock")
                .remove(&seq);
            return Box::pin(async { Err(DebugError::Disconnected) });
        }
        Box::pin(async move {
            match receiver.await {
                Ok(result) => result,
                Err(_) => Err(DebugError::Disconnected),
            }
        })
    }

    pub(crate) fn handle_incoming(&self, message: Value) {
        match message.get("type").and_then(Value::as_str) {
            Some("response") => self.handle_response(&message),
            Some("event") => self.handle_event(&message),
            Some("request") => self.handle_reverse_request(&message),
            _ => {}
        }
    }

    fn handle_response(&self, message: &Value) {
        let Some(request_seq) = message.get("request_seq").and_then(Value::as_i64) else {
            return;
        };
        let pending = self
            .inner
            .pending
            .lock()
            .expect("pending lock")
            .remove(&request_seq);
        let Some(pending) = pending else {
            return;
        };
        let success = message
            .get("success")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let result = if success {
            Ok(message.get("body").cloned().unwrap_or(Value::Null))
        } else {
            let command = message
                .get("command")
                .and_then(Value::as_str)
                .unwrap_or("request");
            let detail = message
                .get("message")
                .and_then(Value::as_str)
                .or_else(|| {
                    message
                        .get("body")
                        .and_then(|body| body.get("error"))
                        .and_then(|error| error.get("format"))
                        .and_then(Value::as_str)
                })
                .unwrap_or("未知 DAP 错误");
            Err(DebugError::Protocol(format!("{command} 失败: {detail}")))
        };
        let _ = pending.send(result);
    }

    fn handle_event(&self, message: &Value) {
        let Some(name) = message.get("event").and_then(Value::as_str) else {
            return;
        };
        let body = message.get("body").cloned().unwrap_or(Value::Null);
        match name {
            "initialized" => self.emit(DebugEvent::Initialized),
            "stopped" => {
                let event = StoppedEvent {
                    reason: string_field(&body, "reason").unwrap_or_else(|| "unknown".into()),
                    thread_id: body.get("threadId").and_then(Value::as_i64),
                    all_threads_stopped: body
                        .get("allThreadsStopped")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    description: string_field(&body, "description"),
                    text: string_field(&body, "text"),
                };
                self.emit(DebugEvent::Stopped(event));
            }
            "continued" => self.emit(DebugEvent::Continued {
                thread_id: body.get("threadId").and_then(Value::as_i64),
                all_threads_continued: body
                    .get("allThreadsContinued")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            }),
            "thread" => {
                if let Some(thread_id) = body.get("threadId").and_then(Value::as_i64) {
                    self.emit(DebugEvent::Thread {
                        reason: string_field(&body, "reason").unwrap_or_default(),
                        thread_id,
                    });
                }
            }
            "output" => self.emit(DebugEvent::Output {
                category: string_field(&body, "category").unwrap_or_else(|| "console".into()),
                text: string_field(&body, "output").unwrap_or_default(),
            }),
            "terminated" => self.emit(DebugEvent::Terminated),
            "exited" => self.emit(DebugEvent::Exited {
                exit_code: body.get("exitCode").and_then(Value::as_i64),
            }),
            "breakpoint" => {
                if let Some(breakpoint) = body.get("breakpoint").and_then(parse_breakpoint) {
                    self.emit(DebugEvent::BreakpointChanged {
                        reason: string_field(&body, "reason").unwrap_or_default(),
                        breakpoint,
                    });
                }
            }
            _ => {}
        }
    }

    fn handle_reverse_request(&self, message: &Value) {
        let Some(request_seq) = message.get("seq").and_then(Value::as_i64) else {
            return;
        };
        let command = message
            .get("command")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
            .to_string();
        let arguments = message.get("arguments").unwrap_or(&Value::Null);
        let handler = self
            .inner
            .reverse_handler
            .lock()
            .expect("reverse handler lock")
            .clone();
        let result = match handler {
            Some(handler) => handler(&command, arguments),
            None => Err(format!("keyide 调试客户端不支持 {command} 请求")),
        };
        let seq = self.next_seq();
        let mut response = json!({
            "seq": seq,
            "type": "response",
            "request_seq": request_seq,
            "command": command,
        });
        match result {
            Ok(body) => {
                response["success"] = json!(true);
                response["body"] = body;
            }
            Err(error) => {
                response["success"] = json!(false);
                response["message"] = json!(error);
            }
        }
        let _ = self.send(response);
    }

    pub(crate) fn mark_closed(&self, reason: impl Into<String>) {
        if self.inner.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        let reason = reason.into();
        self.emit(DebugEvent::ConnectionClosed {
            reason: reason.clone(),
        });
        let pending = std::mem::take(&mut *self.inner.pending.lock().expect("pending lock"));
        for (_, sender) in pending {
            let _ = sender.send(Err(DebugError::Unavailable(reason.clone())));
        }
    }
}

pub(super) fn string_field(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_string)
}

pub(super) fn parse_breakpoint(value: &Value) -> Option<Breakpoint> {
    let line = value.get("line").and_then(Value::as_u64).unwrap_or(0) as u32;
    let path = value
        .get("source")
        .and_then(|source| source.get("path"))
        .and_then(Value::as_str)
        .map(Path::new)
        .map(Path::to_path_buf);
    Some(Breakpoint {
        id: value.get("id").and_then(Value::as_i64),
        verified: value
            .get("verified")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        path,
        line,
        message: string_field(value, "message"),
    })
}
