//! 文档同步：didOpen 缓存（initialize 完成前排队）、full didChange、didClose 清诊断。

use std::path::Path;

use serde_json::json;

use crate::language::lsp::client::LspClient;
use crate::language::lsp::convert::request_uri;
use crate::language::types::{DocumentSnapshot, LanguageEvent, LanguageState};

pub(super) struct DocumentState {
    pub(super) snapshot: DocumentSnapshot,
    pub(super) opened: bool,
}

impl LspClient {
    pub(crate) fn open_document(&self, snapshot: DocumentSnapshot) {
        let path = snapshot.path.clone();
        let mut documents = self.inner.documents.lock().expect("documents lock");
        documents.insert(
            path,
            DocumentState {
                snapshot,
                opened: false,
            },
        );
        drop(documents);
        if matches!(self.state(), LanguageState::Running) {
            self.open_pending_documents();
        }
    }

    pub(crate) fn change_document(&self, snapshot: DocumentSnapshot) {
        let path = snapshot.path.clone();
        let mut documents = self.inner.documents.lock().expect("documents lock");
        let Some(document) = documents.get_mut(&path) else {
            documents.insert(
                path,
                DocumentState {
                    snapshot,
                    opened: false,
                },
            );
            drop(documents);
            if matches!(self.state(), LanguageState::Running) {
                self.open_pending_documents();
            }
            return;
        };
        let was_opened = document.opened;
        let old_version = document.snapshot.version;
        document.snapshot = snapshot.clone();
        drop(documents);
        if !matches!(self.state(), LanguageState::Running) {
            return;
        }
        if !was_opened {
            self.open_pending_documents();
            return;
        }
        let Ok(uri) = request_uri(&snapshot.path) else {
            return;
        };
        let version = if snapshot.version == old_version {
            old_version.saturating_add(1)
        } else {
            snapshot.version
        };
        self.send_notification(
            "textDocument/didChange",
            json!({
                "textDocument": {"uri": uri, "version": version},
                "contentChanges": [{"text": snapshot.text}],
            }),
        );
    }

    pub(crate) fn close_document(&self, path: &Path) {
        let removed = self
            .inner
            .documents
            .lock()
            .expect("documents lock")
            .remove(path);
        let Some(removed) = removed else {
            return;
        };
        if removed.opened
            && matches!(self.state(), LanguageState::Running)
            && let Ok(uri) = request_uri(path)
        {
            self.send_notification(
                "textDocument/didClose",
                json!({"textDocument": {"uri": uri}}),
            );
        }
        self.inner
            .diagnostics
            .lock()
            .expect("diagnostics lock")
            .remove(path);
        self.emit(LanguageEvent::Diagnostics {
            path: path.to_path_buf(),
            version: None,
            diagnostics: Vec::new(),
        });
    }

    pub(super) fn flush_documents(&self) {
        self.open_pending_documents();
    }

    pub(super) fn open_pending_documents(&self) {
        let to_open: Vec<(String, DocumentSnapshot)> = {
            let mut documents = self.inner.documents.lock().expect("documents lock");
            let mut result = Vec::new();
            for (path, document) in documents.iter_mut() {
                if document.opened {
                    continue;
                }
                if let Ok(uri) = request_uri(path) {
                    let text = document.snapshot.text.clone();
                    let version = document.snapshot.version as i32;
                    let language_id = document.snapshot.language_id.clone();
                    document.opened = true;
                    result.push((
                        uri.as_str().to_string(),
                        DocumentSnapshot::new(path.clone(), language_id, i64::from(version), text),
                    ));
                }
            }
            result
        };
        for (uri, snapshot) in to_open {
            self.send_notification(
                "textDocument/didOpen",
                json!({
                    "textDocument": {
                        "uri": uri,
                        "languageId": snapshot.language_id,
                        "version": snapshot.version,
                        "text": snapshot.text,
                    }
                }),
            );
        }
    }
}
