//! `sandboxed_process` 能力代理：按清单权限逐请求裁决，复用 Wasm 宿主的文件/网络/凭据实现。
//!
//! 代理运行在宿主进程的专用线程中，只通过两条继承匿名管道与 AppContainer 子进程通信。

use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::Arc;

use keyide_plugin_api::PluginManifest;
use keyide_plugin_api::native_broker::{
    ErrorCode, MAX_REQUEST_BYTES, MAX_RESPONSE_BYTES, Request, Response, read_frame, write_frame,
};
use serde_json::Value;

use crate::credentials::CredentialStore;
use crate::extension_host::plugin_audit;
use crate::extension_host::wasm_host::DirectHostBridge;

pub(crate) struct SandboxBroker {
    bridge: DirectHostBridge,
    plugin_id: String,
    audit_path: Option<PathBuf>,
}

impl SandboxBroker {
    pub(crate) fn new(
        manifest: PluginManifest,
        project_root: Option<PathBuf>,
        plugin_id: String,
        audit_path: Option<PathBuf>,
        credential_store: Option<Arc<dyn CredentialStore>>,
    ) -> Self {
        let bridge = DirectHostBridge::new(manifest, project_root)
            .with_credentials(credential_store)
            .with_audit(plugin_id.clone(), audit_path.clone())
            .for_sandboxed_process();
        Self {
            bridge,
            plugin_id,
            audit_path,
        }
    }

    pub(crate) fn handle(&mut self, request: Request) -> Response {
        match request {
            Request::ReadFile { path } => {
                let result = self.bridge.read_workspace_file(&path);
                if result.is_ok() {
                    self.audit("sandbox_file_read", &format!("path={path}"));
                }
                self.result(result, Value::String)
            }
            Request::HttpGet { url } => {
                let result = self.bridge.fetch_url(&url);
                if result.is_ok() {
                    let host = url::Url::parse(&url)
                        .ok()
                        .and_then(|parsed| parsed.host_str().map(str::to_owned))
                        .unwrap_or_else(|| "unknown".into());
                    self.audit("sandbox_http_get", &format!("host={host}"));
                }
                self.result(result, Value::String)
            }
            Request::GetSecret { key } => match self.bridge.get_secret(&key) {
                Ok(value) => Response::Ok {
                    value: value.map_or(Value::Null, Value::String),
                },
                Err(message) => self.error_response(message),
            },
            Request::SetSecret { key, value } => {
                self.result(self.bridge.set_secret(&key, &value), Value::Bool)
            }
            Request::DeleteSecret { key } => {
                self.result(self.bridge.delete_secret(&key), Value::Bool)
            }
        }
    }

    fn result<T>(&self, result: Result<T, String>, to_value: impl FnOnce(T) -> Value) -> Response {
        match result {
            Ok(value) => Response::Ok {
                value: to_value(value),
            },
            Err(message) => self.error_response(message),
        }
    }

    fn error_response(&self, message: String) -> Response {
        let code = classify_error(&message);
        let lower = message.to_ascii_lowercase();
        let audited_by_bridge =
            code == ErrorCode::PermissionDenied && lower.contains("permission denied");
        if code == ErrorCode::InvalidRequest
            || (code == ErrorCode::PermissionDenied && !audited_by_bridge)
        {
            let event = if code == ErrorCode::InvalidRequest {
                "sandbox_invalid_request"
            } else {
                "sandbox_permission_denied"
            };
            self.audit(event, &message);
        }
        Response::Error { code }
    }

    fn audit(&self, event: &str, detail: &str) {
        if let Some(path) = &self.audit_path {
            plugin_audit::append_audit(path, event, Some(&self.plugin_id), detail);
        }
    }

    fn audit_invalid(&self, detail: &str) {
        self.audit("sandbox_invalid_request", detail);
    }
}

/// 在代理线程中顺序处理能力请求；EOF、格式错误或管道断开时退出。
pub(crate) fn serve<R: Read, W: Write>(mut input: R, mut output: W, mut broker: SandboxBroker) {
    loop {
        match read_frame::<Request>(&mut input, MAX_REQUEST_BYTES) {
            Ok(Some(request)) => {
                let response = broker.handle(request);
                if write_frame(&mut output, &response, MAX_RESPONSE_BYTES).is_err() {
                    break;
                }
            }
            Ok(None) => break,
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::UnexpectedEof
                        | std::io::ErrorKind::BrokenPipe
                        | std::io::ErrorKind::ConnectionAborted
                ) =>
            {
                break;
            }
            Err(error) => {
                broker.audit_invalid(&format!("invalid broker request frame: {error}"));
                if error.kind() == std::io::ErrorKind::InvalidData {
                    let _ = write_frame(
                        &mut output,
                        &Response::Error {
                            code: ErrorCode::InvalidRequest,
                        },
                        MAX_RESPONSE_BYTES,
                    );
                }
                break;
            }
        }
    }
}

fn classify_error(message: &str) -> ErrorCode {
    let lower = message.to_ascii_lowercase();
    if lower.contains("permission denied") {
        ErrorCode::PermissionDenied
    } else if lower.contains("no project is open") || lower.contains("credential store unavailable")
    {
        ErrorCode::Unavailable
    } else if lower.contains("16 kib") || lower.contains("limit") || lower.contains("too large") {
        ErrorCode::LimitExceeded
    } else if lower.contains("only workspace-relative")
        || lower.contains("path cannot contain")
        || lower.contains("path is empty")
        || lower.contains("invalid url")
        || lower.contains("url has no host")
        || lower.contains("only http and https")
        || lower.contains("not a regular file")
    {
        ErrorCode::InvalidRequest
    } else {
        ErrorCode::Io
    }
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;
    use std::sync::Arc;

    use keyide_plugin_api::parse_manifest;
    use serde_json::json;

    use super::*;
    use crate::credentials::MemoryCredentialStore;

    fn temp_root(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "keyide-sandbox-broker-{}-{tag}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    fn manifest() -> PluginManifest {
        let manifest = json!({
            "manifestVersion": 1,
            "id": "com.example.sandboxbroker",
            "name": "Sandbox Broker",
            "version": "1.0.0",
            "publisher": "Example",
            "apiVersion": 1,
            "runtime": {
                "type": "sandboxed_process",
                "program": "./host.exe"
            },
            "permissions": [
                "commands",
                {"name": "process", "constraints": {"program": "./host.exe"}},
                {"name": "filesystem", "constraints": {"roots": ["workspace:allowed"], "read": true}},
                {"name": "network", "constraints": {"hosts": ["127.0.0.1"]}},
                {"name": "secrets", "constraints": {"keys": ["token"]}}
            ],
            "activation": ["onStartup"],
            "contributes": {"commands": [{"id": "sandbox.run", "title": "Run"}]}
        });
        parse_manifest(&manifest.to_string()).expect("broker test manifest")
    }

    #[test]
    fn broker_enforces_permissions_and_audits_without_secret_values() {
        let root = temp_root("policy");
        let workspace = root.join("workspace");
        std::fs::create_dir_all(workspace.join("allowed")).unwrap();
        std::fs::write(workspace.join("allowed/inside.txt"), "inside-value").unwrap();
        std::fs::write(workspace.join("outside.txt"), "outside-value").unwrap();
        let audit = root.join("audit.log");
        let store = Arc::new(MemoryCredentialStore::new());
        let mut broker = SandboxBroker::new(
            manifest(),
            Some(workspace.clone()),
            "com.example.sandboxbroker".into(),
            Some(audit.clone()),
            Some(store.clone()),
        );

        assert_eq!(
            broker.handle(Request::ReadFile {
                path: "allowed/inside.txt".into()
            }),
            Response::Ok {
                value: json!("inside-value")
            }
        );
        assert_eq!(
            broker.handle(Request::ReadFile {
                path: "outside.txt".into()
            }),
            Response::Error {
                code: ErrorCode::PermissionDenied
            }
        );

        assert_eq!(
            broker.handle(Request::HttpGet {
                url: "http://127.0.0.1:1/".into()
            }),
            Response::Error {
                code: ErrorCode::PermissionDenied
            }
        );
        assert_eq!(
            broker.handle(Request::HttpGet {
                url: "https://not-granted.example/".into()
            }),
            Response::Error {
                code: ErrorCode::PermissionDenied
            }
        );
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        assert!(matches!(
            broker.handle(Request::HttpGet {
                url: format!("https://127.0.0.1:{port}/")
            }),
            Response::Error {
                code: ErrorCode::Io | ErrorCode::LimitExceeded
            }
        ));

        assert_eq!(
            broker.handle(Request::SetSecret {
                key: "token".into(),
                value: "broker-secret-value".into()
            }),
            Response::Ok { value: json!(true) }
        );
        assert_eq!(
            broker.handle(Request::GetSecret {
                key: "token".into()
            }),
            Response::Ok {
                value: json!("broker-secret-value")
            }
        );
        assert_eq!(
            broker.handle(Request::GetSecret {
                key: "forbidden".into()
            }),
            Response::Error {
                code: ErrorCode::PermissionDenied
            }
        );
        assert_eq!(
            broker.handle(Request::DeleteSecret {
                key: "token".into()
            }),
            Response::Ok { value: json!(true) }
        );
        assert_eq!(
            broker.handle(Request::GetSecret {
                key: "token".into()
            }),
            Response::Ok { value: Value::Null }
        );

        let audit_text = std::fs::read_to_string(&audit).unwrap();
        for event in [
            "sandbox_file_read",
            "sandbox_permission_denied",
            "sandbox_secret_set",
            "sandbox_secret_read",
            "sandbox_secret_deleted",
        ] {
            assert!(
                audit_text.contains(event),
                "missing audit event {event}: {audit_text}"
            );
        }
        assert!(
            !audit_text.contains("broker-secret-value"),
            "secret value must not enter audit log: {audit_text}"
        );
        assert_eq!(store.len(), 0);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn server_rejects_malformed_frame_and_stops_on_eof() {
        let root = temp_root("protocol");
        let audit = root.join("audit.log");
        let broker = SandboxBroker::new(
            manifest(),
            None,
            "com.example.sandboxbroker".into(),
            Some(audit.clone()),
            None,
        );
        let mut input = Vec::new();
        input.extend_from_slice(&4u32.to_le_bytes());
        input.extend_from_slice(b"oops");
        let mut output = Vec::new();
        serve(&input[..], &mut output, broker);
        let mut cursor = std::io::Cursor::new(output);
        let response: Response = read_frame(&mut cursor, MAX_RESPONSE_BYTES)
            .unwrap()
            .expect("protocol error response");
        assert_eq!(
            response,
            Response::Error {
                code: ErrorCode::InvalidRequest
            }
        );
        assert!(
            std::fs::read_to_string(&audit)
                .unwrap()
                .contains("sandbox_invalid_request")
        );
        let _ = std::fs::remove_dir_all(root);
    }
}
