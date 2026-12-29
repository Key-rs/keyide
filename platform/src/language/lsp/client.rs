//! LSP JSON-RPC 客户端状态机。
//!
//! 不直接持有进程：写线程通过 `outgoing` 通道发 JSON，读线程调用 [`LspClient::handle_incoming`]；
//! 因此无进程的 fake-transport 单测可以完整覆盖初始化、请求/响应、诊断推送、取消与崩溃。
//! 文档同步在 `documents`、服务器消息在 `incoming`、中性 `LanguageService` 适配在 `service`。

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, RwLock};

use futures::channel::{mpsc, oneshot};
use serde_json::{Value, json};

use crate::language::lsp::convert::{file_uri_to_path, path_to_file_uri};
use crate::language::lsp::documents::DocumentState;
use crate::language::types::{
    LanguageCapabilities, LanguageClientInfo, LanguageError, LanguageEvent, LanguageEventStream,
    LanguageFuture, LanguageState, SemanticTokensLegend, WorkspaceFolder,
};

pub(super) struct PendingRequest {
    pub(super) sender: oneshot::Sender<Result<Value, LanguageError>>,
    pub(super) initialize: bool,
}

pub(super) struct ClientInner {
    pub(super) language_id: String,
    pub(super) client_info: LanguageClientInfo,
    pub(super) workspace_folders: RwLock<Vec<WorkspaceFolder>>,
    pub(super) next_id: AtomicI64,
    pub(super) outgoing: Mutex<Option<Sender<Value>>>,
    pub(super) pending: Mutex<HashMap<i64, PendingRequest>>,
    pub(super) state: Mutex<LanguageState>,
    pub(super) capabilities: RwLock<LanguageCapabilities>,
    pub(super) semantic_tokens_legend: RwLock<Option<SemanticTokensLegend>>,
    pub(super) documents: Mutex<HashMap<PathBuf, DocumentState>>,
    pub(super) diagnostics: Mutex<HashMap<PathBuf, Vec<crate::language::types::Diagnostic>>>,
    pub(super) events: Mutex<Option<mpsc::UnboundedSender<LanguageEvent>>>,
    pub(super) logs: Mutex<VecDeque<String>>,
    pub(super) stopping: AtomicBool,
}

const MAX_LOGS: usize = 200;

#[derive(Clone)]
pub struct LspClient {
    pub(super) inner: Arc<ClientInner>,
}

impl LspClient {
    /// 创建客户端与事件流；`outgoing` 里的 JSON 消息由调用方负责写到进程 stdin。
    pub(crate) fn new_with_folders(
        language_id: impl Into<String>,
        workspace_folders: Vec<WorkspaceFolder>,
        outgoing: Sender<Value>,
        client_info: LanguageClientInfo,
    ) -> (Self, LanguageEventStream) {
        let (event_tx, event_rx) = mpsc::unbounded();
        let client = Self {
            inner: Arc::new(ClientInner {
                language_id: language_id.into(),
                client_info,
                workspace_folders: RwLock::new(workspace_folders),
                next_id: AtomicI64::new(1),
                outgoing: Mutex::new(Some(outgoing)),
                pending: Mutex::new(HashMap::new()),
                state: Mutex::new(LanguageState::Starting),
                capabilities: RwLock::new(LanguageCapabilities::default()),
                semantic_tokens_legend: RwLock::new(None),
                documents: Mutex::new(HashMap::new()),
                diagnostics: Mutex::new(HashMap::new()),
                events: Mutex::new(Some(event_tx)),
                logs: Mutex::new(VecDeque::new()),
                stopping: AtomicBool::new(false),
            }),
        };
        (client, LanguageEventStream::new(event_rx))
    }

    pub fn state(&self) -> LanguageState {
        self.inner.state.lock().expect("state lock").clone()
    }

    pub fn capabilities(&self) -> LanguageCapabilities {
        *self.inner.capabilities.read().expect("capabilities lock")
    }

    pub(crate) fn semantic_tokens_legend(&self) -> Option<SemanticTokensLegend> {
        self.inner
            .semantic_tokens_legend
            .read()
            .expect("legend lock")
            .clone()
    }

    pub fn workspace_folders(&self) -> Vec<WorkspaceFolder> {
        self.inner
            .workspace_folders
            .read()
            .expect("folders lock")
            .clone()
    }

    pub(crate) fn change_workspace_folders(&self, folders: &[WorkspaceFolder]) {
        let next = folders.to_vec();
        let (added, removed) = {
            let mut current = self.inner.workspace_folders.write().expect("folders lock");
            if *current == next {
                return;
            }
            let added: Vec<WorkspaceFolder> = next
                .iter()
                .filter(|folder| !current.iter().any(|old| old.path == folder.path))
                .cloned()
                .collect();
            let removed: Vec<WorkspaceFolder> = current
                .iter()
                .filter(|folder| !next.iter().any(|new| new.path == folder.path))
                .cloned()
                .collect();
            *current = next;
            (added, removed)
        };
        if !matches!(self.state(), LanguageState::Running) || !self.capabilities().workspace_folders
        {
            return;
        }
        let encode = |folders: &[WorkspaceFolder]| -> Vec<Value> {
            folders
                .iter()
                .filter_map(|folder| {
                    path_to_file_uri(&folder.path).map(|uri| {
                        json!({
                            "uri": uri,
                            "name": folder.name,
                        })
                    })
                })
                .collect()
        };
        if added.is_empty() && removed.is_empty() {
            return;
        }
        self.send_notification(
            "workspace/didChangeWorkspaceFolders",
            json!({
                "event": {
                    "added": encode(&added),
                    "removed": encode(&removed),
                },
            }),
        );
    }

    pub fn logs(&self) -> Vec<String> {
        self.inner
            .logs
            .lock()
            .expect("logs lock")
            .iter()
            .cloned()
            .collect()
    }

    pub(crate) fn push_log(&self, line: impl Into<String>) {
        let line = line.into();
        {
            let mut logs = self.inner.logs.lock().expect("logs lock");
            if logs.len() >= MAX_LOGS {
                logs.pop_front();
            }
            logs.push_back(line.clone());
        }
        self.emit(LanguageEvent::Log(line));
    }

    pub fn diagnostic_snapshot(&self, path: &Path) -> Vec<crate::language::types::Diagnostic> {
        self.inner
            .diagnostics
            .lock()
            .expect("diagnostics lock")
            .get(path)
            .cloned()
            .unwrap_or_default()
    }

    /// 拉取诊断（pull diagnostics）后更新本地快照并广播诊断事件。
    pub(crate) fn replace_diagnostics(
        &self,
        path: &Path,
        diagnostics: Vec<crate::language::types::Diagnostic>,
    ) {
        self.inner
            .diagnostics
            .lock()
            .expect("diagnostics lock")
            .insert(path.to_path_buf(), diagnostics.clone());
        let version = self
            .inner
            .documents
            .lock()
            .expect("documents lock")
            .get(path)
            .map(|document| document.snapshot.version);
        self.emit(LanguageEvent::Diagnostics {
            path: path.to_path_buf(),
            version,
            diagnostics,
        });
    }

    pub(super) fn emit(&self, event: LanguageEvent) {
        let sender = self.inner.events.lock().expect("events lock").clone();
        if let Some(sender) = sender {
            let _ = sender.unbounded_send(event);
        }
    }

    pub(super) fn send_value(&self, value: Value) -> bool {
        let sender = self.inner.outgoing.lock().expect("outgoing lock").clone();
        sender.is_some_and(|sender| sender.send(value).is_ok())
    }

    pub(super) fn send_notification(&self, method: &str, params: Value) -> bool {
        self.send_value(json!({
            "jsonrpc": "2.0",
            "method": method,
            "params": params,
        }))
    }

    pub(super) fn send_response(&self, id: Value, result: Result<Value, (i64, String)>) -> bool {
        let message = match result {
            Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
            Err((code, message)) => {
                json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
            }
        };
        self.send_value(message)
    }

    pub(crate) fn fail_pending(&self, reason: String) {
        let pending = std::mem::take(&mut *self.inner.pending.lock().expect("pending lock"));
        for (_, request) in pending {
            let _ = request.sender.send(Err(LanguageError::Unavailable {
                language: self.inner.language_id.clone(),
                reason: reason.clone(),
            }));
        }
    }

    pub(crate) fn mark_exited(&self, reason: impl Into<String>) {
        if self.inner.stopping.load(Ordering::SeqCst) {
            return;
        }
        let reason = reason.into();
        let message = format!("语言服务器已退出：{reason}");
        {
            let mut state = self.inner.state.lock().expect("state lock");
            if matches!(*state, LanguageState::Failed(_) | LanguageState::Stopped) {
                return;
            }
            *state = LanguageState::Failed(message.clone());
        }
        self.push_log(message.clone());
        self.fail_pending(message.clone());
        self.emit(LanguageEvent::StateChanged(LanguageState::Failed(message)));
    }

    /// 关停：标记 Stopped，发 exit，失败挂起请求；进程终止由调用方负责。
    pub(crate) fn begin_shutdown(&self) {
        if self.inner.stopping.swap(true, Ordering::SeqCst) {
            return;
        }
        let was_running = matches!(self.state(), LanguageState::Running);
        *self.inner.state.lock().expect("state lock") = LanguageState::Stopped;
        if was_running {
            self.send_notification("exit", Value::Null);
        }
        self.fail_pending("服务器已关闭".into());
        self.emit(LanguageEvent::StateChanged(LanguageState::Stopped));
        *self.inner.outgoing.lock().expect("outgoing lock") = None;
    }

    fn send_request(&self, method: &str, params: Value) -> LanguageFuture<Value> {
        match self.state() {
            LanguageState::Running => {}
            LanguageState::Starting => {
                let language = self.inner.language_id.clone();
                return Box::pin(async move { Err(LanguageError::NotReady { language }) });
            }
            LanguageState::Failed(reason) => {
                let language = self.inner.language_id.clone();
                return Box::pin(
                    async move { Err(LanguageError::Unavailable { language, reason }) },
                );
            }
            LanguageState::Stopped => {
                let language = self.inner.language_id.clone();
                return Box::pin(async move {
                    Err(LanguageError::Unavailable {
                        language,
                        reason: "服务器已关闭".into(),
                    })
                });
            }
        }
        let id = self.inner.next_id.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = oneshot::channel();
        self.inner.pending.lock().expect("pending lock").insert(
            id,
            PendingRequest {
                sender: tx,
                initialize: false,
            },
        );
        if !self.send_value(json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        })) {
            self.inner.pending.lock().expect("pending lock").remove(&id);
            let language = self.inner.language_id.clone();
            return Box::pin(async move {
                Err(LanguageError::Unavailable {
                    language,
                    reason: "无法写出请求".into(),
                })
            });
        }
        let client = self.clone();
        let guard = RequestGuard {
            client,
            id,
            finished: Arc::new(AtomicBool::new(false)),
        };
        let language = self.inner.language_id.clone();
        Box::pin(async move {
            let guard = guard;
            let received = rx.await;
            guard.finished.store(true, Ordering::SeqCst);
            match received {
                Ok(result) => result,
                Err(_) => Err(LanguageError::Unavailable {
                    language,
                    reason: "请求等待通道关闭".into(),
                }),
            }
        })
    }

    fn cancel_request(&self, id: i64) {
        self.inner.pending.lock().expect("pending lock").remove(&id);
        if matches!(self.state(), LanguageState::Running) {
            self.send_notification("$/cancelRequest", json!({"id": id}));
        }
    }

    pub(crate) fn request_value(&self, method: &str, params: Value) -> LanguageFuture<Value> {
        self.send_request(method, params)
    }

    pub(super) fn request_workspace_edit(
        &self,
        method: &str,
        params: Value,
    ) -> (LanguageFuture<Value>, HashMap<PathBuf, i64>) {
        // Snapshot the versions in the same critical section as enqueueing the
        // request. Notifications after this point must not affect its base.
        let documents = self.inner.documents.lock().expect("documents lock");
        let request = self.send_request(method, params);
        let versions = documents
            .iter()
            .filter(|(_, document)| document.opened)
            .filter_map(|(path, document)| {
                let uri = path_to_file_uri(path)?;
                let path = file_uri_to_path(&uri)?;
                Some((path, document.snapshot.version))
            })
            .collect();
        (request, versions)
    }
}

struct RequestGuard {
    client: LspClient,
    id: i64,
    finished: Arc<AtomicBool>,
}

impl Drop for RequestGuard {
    fn drop(&mut self) {
        if !self.finished.load(Ordering::SeqCst) {
            self.client.cancel_request(self.id);
        }
    }
}
