//! JSON-RPC 消息路由与服务器主动消息处理：initialize 响应、诊断/日志通知与
//! workspace/* 等服务器请求的最小回复。

use std::sync::atomic::Ordering;

use futures::channel::oneshot;
use lsp_types as lsp;
use serde_json::{Value, json};

use crate::language::lsp::capabilities::negotiate_capabilities;
use crate::language::lsp::client::{LspClient, PendingRequest};
use crate::language::lsp::convert::diagnostics_from_lsp;
use crate::language::types::{LanguageError, LanguageEvent, LanguageState};

impl LspClient {
    /// 发送 initialize 请求并进入 Starting；响应由 [`Self::handle_incoming`] 驱动到 Running/Failed。
    pub(crate) fn start_initialize(&self) {
        let folders = self
            .inner
            .workspace_folders
            .read()
            .expect("folders lock")
            .clone();
        let root_uri = folders
            .first()
            .and_then(|folder| crate::language::lsp::convert::path_to_file_uri(&folder.path));
        let root_path = folders
            .first()
            .map(|folder| folder.path.to_string_lossy().into_owned());
        let workspace_folders = if folders.is_empty() {
            Value::Null
        } else {
            Value::Array(
                folders
                    .iter()
                    .filter_map(|folder| {
                        crate::language::lsp::convert::path_to_file_uri(&folder.path).map(|uri| {
                            json!({
                                "uri": uri,
                                "name": folder.name,
                            })
                        })
                    })
                    .collect(),
            )
        };
        let client_info_value = match &self.inner.client_info.version {
            Some(version) => json!({"name": self.inner.client_info.name, "version": version}),
            None => json!({"name": self.inner.client_info.name}),
        };
        let params = json!({
            "processId": std::process::id(),
            "clientInfo": client_info_value,
            "rootUri": root_uri,
            "rootPath": root_path,
            "workspaceFolders": workspace_folders,
            "capabilities": {
                "workspace": {
                    "configuration": true,
                    "workspaceFolders": true,
                    "workspaceEdit": {"documentChanges": true},
                },
                "textDocument": {
                    "synchronization": {
                        "dynamicRegistration": false,
                        "willSave": false,
                        "willSaveWaitUntil": false,
                        "didSave": false,
                    },
                    "publishDiagnostics": {
                        "relatedInformation": true,
                        "versionSupport": true,
                    },
                    "hover": {"contentFormat": ["markdown", "plaintext"]},
                    "completion": {
                        "completionItem": {
                            "snippetSupport": false,
                            "documentationFormat": ["markdown", "plaintext"],
                            "resolveSupport": {
                                "properties": ["documentation", "detail", "additionalTextEdits"],
                            },
                        },
                        "completionItemKind": {"valueSet": []},
                    },
                    "definition": {"linkSupport": true},
                    "references": {},
                    "documentSymbol": {"hierarchicalDocumentSymbolSupport": true},
                    "documentHighlight": {},
                    "formatting": {},
                    "codeAction": {
                        "codeActionLiteralSupport": {
                            "codeActionKind": {"valueSet": ["quickfix", "refactor", "source"]},
                        },
                        "isPreferredSupport": true,
                        "disabledSupport": true,
                    },
                    "rename": {"prepareSupport": true},
                    "signatureHelp": {
                        "signatureInformation": {
                            "documentationFormat": ["markdown", "plaintext"],
                            "parameterInformation": {"labelOffsetSupport": true},
                            "activeParameterSupport": true,
                        },
                        "contextSupport": true,
                    },
                    "inlayHint": {},
                    "semanticTokens": {
                        "requests": {"full": true, "range": true},
                        "tokenTypes": [
                            "namespace", "type", "class", "enum", "interface", "struct",
                            "typeParameter", "parameter", "variable", "property", "enumMember",
                            "event", "function", "method", "macro", "keyword", "modifier",
                            "comment", "string", "number", "regexp", "operator", "decorator",
                        ],
                        "tokenModifiers": [
                            "declaration", "definition", "readonly", "static", "deprecated",
                            "abstract", "async", "modification", "documentation",
                            "defaultLibrary",
                        ],
                        "formats": ["relative"],
                        "overlappingTokenSupport": false,
                        "multilineTokenSupport": false,
                    },
                    "diagnostic": {
                        "dynamicRegistration": false,
                        "relatedDocumentSupport": false,
                    },
                },
                "window": {"workDoneProgress": true},
            },
        });
        let id = self.inner.next_id.fetch_add(1, Ordering::SeqCst);
        let (tx, _rx) = oneshot::channel();
        self.inner.pending.lock().expect("pending lock").insert(
            id,
            PendingRequest {
                sender: tx,
                initialize: true,
            },
        );
        if !self.send_value(json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "initialize",
            "params": params,
        })) {
            self.mark_exited("无法写出 initialize 请求");
        }
    }

    /// 处理一条来自服务器（或 fake transport）的 JSON-RPC 消息。
    pub(crate) fn handle_incoming(&self, value: Value) {
        let has_method = value.get("method").and_then(Value::as_str);
        if let (Some(id), Some(method)) = (value.get("id").cloned(), has_method) {
            self.handle_server_request(
                id,
                method,
                value.get("params").cloned().unwrap_or(Value::Null),
            );
            return;
        }
        if let Some(id_value) = value.get("id") {
            let Some(id) = id_value.as_i64() else {
                return;
            };
            let pending = self.inner.pending.lock().expect("pending lock").remove(&id);
            let Some(pending) = pending else {
                return;
            };
            let result = match value.get("error") {
                Some(error) if !error.is_null() => {
                    let message = error
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("未知 LSP 错误");
                    Err(LanguageError::Protocol(message.to_string()))
                }
                _ => Ok(value.get("result").cloned().unwrap_or(Value::Null)),
            };
            if pending.initialize {
                match &result {
                    Ok(initialize_result) => {
                        let negotiated = negotiate_capabilities(initialize_result);
                        *self.inner.capabilities.write().expect("capabilities lock") =
                            negotiated.capabilities;
                        *self
                            .inner
                            .semantic_tokens_legend
                            .write()
                            .expect("legend lock") = negotiated.semantic_tokens_legend;
                        self.send_notification("initialized", json!({}));
                        self.finish_document_initialization();
                        self.emit(LanguageEvent::StateChanged(LanguageState::Running));
                    }
                    Err(error) => {
                        let reason = error.to_string();
                        *self.inner.state.lock().expect("state lock") =
                            LanguageState::Failed(reason.clone());
                        self.fail_pending(reason.clone());
                        self.emit(LanguageEvent::StateChanged(LanguageState::Failed(reason)));
                    }
                }
            }
            let _ = pending.sender.send(result);
            return;
        }
        if let Some(method) = has_method {
            self.handle_notification(method, value.get("params").cloned().unwrap_or(Value::Null));
        }
    }

    pub(super) fn handle_notification(&self, method: &str, params: Value) {
        match method {
            "textDocument/publishDiagnostics" => {
                let Ok(params) = serde_json::from_value::<lsp::PublishDiagnosticsParams>(params)
                else {
                    self.push_log("LSP: publishDiagnostics 参数无法解析");
                    return;
                };
                let Some((path, version, diagnostics)) = diagnostics_from_lsp(params) else {
                    return;
                };
                let documents = self.inner.documents.lock().expect("documents lock");
                if let Some(version) = version
                    && !documents.get(&path).is_some_and(|document| {
                        document.opened && document.snapshot.version == version
                    })
                {
                    return;
                }
                self.inner
                    .diagnostics
                    .lock()
                    .expect("diagnostics lock")
                    .insert(path.clone(), diagnostics.clone());
                self.emit(LanguageEvent::Diagnostics {
                    path,
                    version,
                    diagnostics,
                });
            }
            "window/logMessage" | "window/showMessage" => {
                if let Some(message) = params.get("message").and_then(Value::as_str) {
                    self.push_log(message.to_string());
                }
            }
            "$/progress" => {
                let kind = params
                    .get("value")
                    .and_then(|value| value.get("kind"))
                    .and_then(Value::as_str);
                if kind == Some("end") {
                    let token = match params.get("token") {
                        Some(Value::String(text)) => text.clone(),
                        Some(other) => other.to_string(),
                        None => String::new(),
                    };
                    self.emit(LanguageEvent::ProgressEnd { token });
                }
            }
            "telemetry/event" => {}
            _ => {}
        }
    }

    pub(super) fn handle_server_request(&self, id: Value, method: &str, params: Value) {
        match method {
            "workspace/configuration" => {
                let count = params
                    .get("items")
                    .and_then(Value::as_array)
                    .map_or(0, Vec::len);
                let result = Value::Array(vec![Value::Null; count]);
                self.send_response(id, Ok(result));
            }
            "workspace/workspaceFolders" => {
                let folders = self
                    .inner
                    .workspace_folders
                    .read()
                    .expect("folders lock")
                    .clone();
                let result = if folders.is_empty() {
                    Value::Null
                } else {
                    Value::Array(
                        folders
                            .iter()
                            .filter_map(|folder| {
                                crate::language::lsp::convert::path_to_file_uri(&folder.path).map(
                                    |uri| {
                                        json!({
                                            "uri": uri,
                                            "name": folder.name,
                                        })
                                    },
                                )
                            })
                            .collect(),
                    )
                };
                self.send_response(id, Ok(result));
            }
            "client/registerCapability"
            | "client/unregisterCapability"
            | "window/workDoneProgress/create" => {
                self.send_response(id, Ok(Value::Null));
            }
            "workspace/diagnostic/refresh" => {
                self.send_response(id, Ok(Value::Null));
                self.emit(LanguageEvent::WorkspaceDiagnosticsRefresh);
            }
            "workspace/applyEdit" => {
                // P3 不自动应用服务器端 workspace/applyEdit（编辑入口由客户端 codeAction 显式触发）。
                self.send_response(
                    id,
                    Ok(json!({"applied": false, "failureReason": "not supported"})),
                );
            }
            _ => {
                self.send_response(
                    id,
                    Err((
                        -32601,
                        format!("keyide LSP 客户端不支持服务器请求 {method}"),
                    )),
                );
            }
        }
    }
}
