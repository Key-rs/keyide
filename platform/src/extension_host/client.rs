//! Extension Host JSON-RPC 客户端状态机（INF-P2.2a）。
//!
//! 不直接持有进程：写线程从 `std::sync::mpsc` 通道取 JSON 写宿主 stdin，读线程把解析后的
//! JSON 喂给 [`ExtensionHostClient::handle_incoming`]。因此无进程的内存传输单测可以覆盖
//! 初始化请求/响应、错误传播、日志/通知事件、反向请求拒绝、取消与宿主崩溃/关闭隔离。

use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use futures::StreamExt as _;
use futures::channel::{mpsc, oneshot};
use serde_json::Value;

use crate::extension_host::protocol::{
    self, CancelRequestParams, HostLogLevel, HostLogParams, JsonRpcMessage, RpcError, RpcId,
};

const MAX_LOGS: usize = 200;

/// 请求失败分类：宿主返回 JSON-RPC 错误、传输关闭、宿主崩溃/退出、协议或参数错误。
#[derive(Clone, Debug, PartialEq)]
pub enum HostError {
    Closed(String),
    Rpc {
        code: i64,
        message: String,
        data: Option<Value>,
    },
    Protocol(String),
    UnsupportedApiVersion {
        expected: u32,
        actual: u32,
    },
    PermissionDenied(String),
    InvalidContribution(String),
    UnknownPlugin(String),
    DuplicatePlugin(String),
    Spawn(String),
    AlreadyRunning(String),
}

impl HostError {
    pub fn is_closed(&self) -> bool {
        matches!(self, Self::Closed(_))
    }

    pub fn rpc_code(&self) -> Option<i64> {
        match self {
            Self::Rpc { code, .. } => Some(*code),
            _ => None,
        }
    }
}

impl fmt::Display for HostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Closed(reason) => write!(f, "Extension Host 已关闭: {reason}"),
            Self::Rpc {
                code,
                message,
                data,
            } => match data {
                Some(data) => write!(f, "Extension Host 请求失败（{code}）: {message} ({data})"),
                None => write!(f, "Extension Host 请求失败（{code}）: {message}"),
            },
            Self::Protocol(message) => write!(f, "Extension Host 协议错误: {message}"),
            Self::UnsupportedApiVersion { expected, actual } => write!(
                f,
                "Extension Host API 版本不匹配：宿主支持 {expected}，扩展声明 {actual}"
            ),
            Self::PermissionDenied(message) => write!(f, "Extension Host 权限不足: {message}"),
            Self::InvalidContribution(message) => {
                write!(f, "Extension Host 贡献无效: {message}")
            }
            Self::UnknownPlugin(id) => write!(f, "未知运行时插件: {id}"),
            Self::DuplicatePlugin(id) => write!(f, "运行时插件重复注册: {id}"),
            Self::Spawn(message) => write!(f, "启动 Extension Host 失败: {message}"),
            Self::AlreadyRunning(id) => write!(f, "Extension Host 已在运行: {id}"),
        }
    }
}

impl std::error::Error for HostError {}

pub type HostFuture = Pin<Box<dyn Future<Output = Result<Value, HostError>> + Send>>;

/// 客户端可消费的宿主事件（日志、自定义通知、关闭/崩溃）。
#[derive(Clone, Debug, PartialEq)]
pub enum HostEvent {
    Log {
        level: HostLogLevel,
        message: String,
    },
    Notification {
        method: String,
        params: Value,
    },
    Closed {
        reason: String,
    },
}

pub struct HostEventStream {
    receiver: mpsc::UnboundedReceiver<HostEvent>,
}

impl HostEventStream {
    pub async fn next(&mut self) -> Option<HostEvent> {
        self.receiver.next().await
    }
}

struct ClientInner {
    next_id: AtomicI64,
    outgoing: Mutex<Option<Sender<Value>>>,
    pending: Mutex<HashMap<RpcId, oneshot::Sender<Result<Value, HostError>>>>,
    events: Mutex<Option<mpsc::UnboundedSender<HostEvent>>>,
    logs: Mutex<VecDeque<String>>,
    closed: AtomicBool,
    closed_reason: Mutex<Option<String>>,
    request_handler: Mutex<Option<HostRequestHandler>>,
}

/// 宿主→客户端反向请求处理器（读线程调用，必须 Send + Sync；用于权限沙箱等同步能力裁决）。
pub type HostRequestHandler =
    Arc<dyn Fn(&str, &Value) -> Result<Value, RpcError> + Send + Sync + 'static>;

/// 可克隆的 Extension Host JSON-RPC 客户端；克隆共享同一连接/待响应表。
#[derive(Clone)]
pub struct ExtensionHostClient {
    inner: Arc<ClientInner>,
}

impl ExtensionHostClient {
    /// 用外部写通道构造客户端与事件流；`outgoing` 里的 JSON 消息由调用方写到宿主 stdin/传输层。
    pub fn new(outgoing: Sender<Value>) -> (Self, HostEventStream) {
        let (event_tx, event_rx) = mpsc::unbounded();
        let client = Self {
            inner: Arc::new(ClientInner {
                next_id: AtomicI64::new(1),
                outgoing: Mutex::new(Some(outgoing)),
                pending: Mutex::new(HashMap::new()),
                events: Mutex::new(Some(event_tx)),
                logs: Mutex::new(VecDeque::new()),
                closed: AtomicBool::new(false),
                closed_reason: Mutex::new(None),
                request_handler: Mutex::new(None),
            }),
        };
        (client, HostEventStream { receiver: event_rx })
    }

    /// 安装宿主→客户端反向请求处理器（未安装时统一回复 method not found）。
    pub fn set_request_handler<
        F: Fn(&str, &Value) -> Result<Value, RpcError> + Send + Sync + 'static,
    >(
        &self,
        handler: F,
    ) {
        *self
            .inner
            .request_handler
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = Some(Arc::new(handler));
    }

    pub fn is_closed(&self) -> bool {
        self.inner.closed.load(Ordering::SeqCst)
    }

    pub fn closed_reason(&self) -> Option<String> {
        self.inner
            .closed_reason
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }

    pub fn logs(&self) -> Vec<String> {
        self.inner
            .logs
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .iter()
            .cloned()
            .collect()
    }

    fn record_log(&self, line: impl Into<String>) {
        let line = line.into();
        let mut logs = self
            .inner
            .logs
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if logs.len() >= MAX_LOGS {
            logs.pop_front();
        }
        logs.push_back(line);
    }

    /// 记录一条宿主日志（环形缓冲 + `HostEvent::Log`）。
    pub fn push_log(&self, level: HostLogLevel, message: impl Into<String>) {
        let message = message.into();
        self.record_log(format!("[{}] {message}", level.as_str()));
        self.emit(HostEvent::Log { level, message });
    }

    fn emit(&self, event: HostEvent) {
        let sender = self
            .inner
            .events
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        if let Some(sender) = sender {
            let _ = sender.unbounded_send(event);
        }
    }

    fn send_value(&self, value: Value) -> bool {
        let sender = self
            .inner
            .outgoing
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        sender.is_some_and(|sender| sender.send(value).is_ok())
    }

    fn allocate_id(&self) -> RpcId {
        RpcId::Number(self.inner.next_id.fetch_add(1, Ordering::SeqCst))
    }

    /// 发送一条 JSON-RPC 请求，返回等待响应的 Future；优先用 `next_id` 分配递增 id。
    pub fn request(&self, method: &str, params: Value) -> HostFuture {
        let id = self.allocate_id();
        self.request_with_id(id, method, params)
    }

    /// 指定 id 发送请求（测试取消/乱序响应与协议层复用）。
    pub fn request_with_id(&self, id: RpcId, method: &str, params: Value) -> HostFuture {
        if let Some(reason) = self.closed_reason() {
            return Box::pin(async move { Err(HostError::Closed(reason)) });
        }
        let (sender, receiver) = oneshot::channel();
        self.inner
            .pending
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .insert(id.clone(), sender);
        let message = protocol::request_value(id.clone(), method, params);
        if !self.send_value(message) {
            self.inner
                .pending
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .remove(&id);
            self.mark_closed("扩展宿主传输通道已关闭");
            return Box::pin(async move {
                Err(HostError::Closed("扩展宿主传输通道已关闭".into()))
            });
        }
        Box::pin(async move {
            match receiver.await {
                Ok(result) => result,
                Err(_) => Err(HostError::Closed("请求等待通道已关闭".into())),
            }
        })
    }

    /// 发送一条 JSON-RPC 通知（无响应）；传输已关闭时返回错误并标记关闭。
    pub fn notify(&self, method: &str, params: Value) -> Result<(), HostError> {
        if let Some(reason) = self.closed_reason() {
            return Err(HostError::Closed(reason));
        }
        let message = protocol::notification_value(method, params);
        if self.send_value(message) {
            Ok(())
        } else {
            self.mark_closed("扩展宿主传输通道已关闭");
            Err(HostError::Closed("扩展宿主传输通道已关闭".into()))
        }
    }

    /// 取消一个仍在等待响应的请求：移除待响应项并发送 `$/cancelRequest` 通知。
    pub fn cancel_request(&self, id: RpcId) -> bool {
        let removed = self
            .inner
            .pending
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .remove(&id)
            .is_some();
        if !removed {
            return false;
        }
        let params = serde_json::to_value(CancelRequestParams { id }).unwrap_or(Value::Null);
        let _ = self.send_value(protocol::notification_value(
            protocol::METHOD_CANCEL_REQUEST,
            params,
        ));
        true
    }

    /// 处理一条来自宿主/传输层解析出的 JSON 消息（读线程/测试夹具入口）。
    pub fn handle_incoming(&self, value: Value) {
        let message = match JsonRpcMessage::parse(&value) {
            Ok(message) => message,
            Err(error) => {
                self.record_log(format!("忽略无效 JSON-RPC 消息: {error}"));
                return;
            }
        };
        match message {
            JsonRpcMessage::Success { id, result } => {
                let pending = self
                    .inner
                    .pending
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .remove(&id);
                match pending {
                    Some(sender) => {
                        let _ = sender.send(Ok(result));
                    }
                    None => self.record_log(format!("忽略未知请求 id 的响应: {id}")),
                }
            }
            JsonRpcMessage::Failure { id, error } => {
                if let Some(id) = id {
                    let pending = self
                        .inner
                        .pending
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner())
                        .remove(&id);
                    match pending {
                        Some(sender) => {
                            let _ = sender.send(Err(HostError::Rpc {
                                code: error.code,
                                message: error.message,
                                data: error.data,
                            }));
                        }
                        None => self
                            .record_log(format!("忽略未知请求 id 的错误响应（{}）: {error}", id)),
                    }
                } else {
                    self.record_log(format!("扩展宿主发送了无 id 的错误响应: {error}"));
                }
            }
            JsonRpcMessage::Notification { method, params } => {
                if method == protocol::METHOD_LOG {
                    match serde_json::from_value::<HostLogParams>(params) {
                        Ok(log) => self.push_log(log.level, log.message),
                        Err(error) => {
                            self.record_log(format!("忽略无效的宿主日志通知: {error}"));
                        }
                    }
                } else {
                    self.record_log(format!("收到宿主通知 {method}"));
                    self.emit(HostEvent::Notification { method, params });
                }
            }
            JsonRpcMessage::Request { id, method, params } => {
                let handler = self
                    .inner
                    .request_handler
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .clone();
                let (response, log) = match handler {
                    Some(handler) => match handler(&method, &params) {
                        Ok(result) => (
                            protocol::success_response_value(id.clone(), result),
                            format!("响应宿主反向请求 {method}: 已允许"),
                        ),
                        Err(error) => (
                            protocol::error_response_value(Some(id), &error),
                            format!("拒绝宿主反向请求 {method}: {}", error.message),
                        ),
                    },
                    None => {
                        let error = RpcError::method_not_found(&method);
                        (
                            protocol::error_response_value(Some(id), &error),
                            format!("拒绝宿主反向请求 {method}: {}", error.message),
                        )
                    }
                };
                let _ = self.send_value(response);
                self.record_log(log);
            }
        }
    }

    /// 标记连接关闭（进程退出/EOF/写失败/主动停止）：失败所有待响应请求并广播一次 `Closed`。
    pub fn mark_closed(&self, reason: impl Into<String>) {
        let reason = reason.into();
        {
            let mut guard = self
                .inner
                .closed_reason
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            if guard.is_some() {
                return;
            }
            *guard = Some(reason.clone());
        }
        self.inner.closed.store(true, Ordering::SeqCst);
        self.inner
            .outgoing
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take();
        let pending = std::mem::take(
            &mut *self
                .inner
                .pending
                .lock()
                .unwrap_or_else(|poison| poison.into_inner()),
        );
        for (_, sender) in pending {
            let _ = sender.send(Err(HostError::Closed(reason.clone())));
        }
        self.record_log(format!("扩展宿主连接关闭: {reason}"));
        self.emit(HostEvent::Closed { reason });
        // 关闭事件后终止事件流（drop 发送端），await 事件的消费者看到 Closed 后再读到 None。
        self.inner
            .events
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take();
    }
}
