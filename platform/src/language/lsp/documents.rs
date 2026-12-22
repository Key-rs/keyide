//! 文档同步：didOpen 缓存（initialize 完成前排队）、full didChange、didClose 清诊断。

use std::path::Path;

use serde_json::json;

use crate::language::lsp::client::LspClient;
use crate::language::lsp::convert::request_uri;
use crate::language::types::{
    DocumentSnapshot, LanguageEvent, LanguageState, LineColumn, TextDocumentSyncKind,
};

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
        let old_text = document.snapshot.text.clone();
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
        let content_change = match self.capabilities().sync_kind {
            TextDocumentSyncKind::Incremental => {
                incremental_content_change(&old_text, &snapshot.text)
            }
            TextDocumentSyncKind::Full | TextDocumentSyncKind::None => {
                json!({"text": snapshot.text})
            }
        };
        self.send_notification(
            "textDocument/didChange",
            json!({
                "textDocument": {"uri": uri, "version": version},
                "contentChanges": [content_change],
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

fn incremental_content_change(old_text: &str, new_text: &str) -> serde_json::Value {
    if old_text == new_text {
        return json!({
            "range": {
                "start": {"line": 0, "character": 0},
                "end": {"line": 0, "character": 0},
            },
            "text": "",
        });
    }
    let old_chars: Vec<char> = old_text.chars().collect();
    let new_chars: Vec<char> = new_text.chars().collect();
    let prefix = old_chars
        .iter()
        .zip(new_chars.iter())
        .take_while(|(left, right)| left == right)
        .count();
    let suffix = old_chars[prefix..]
        .iter()
        .rev()
        .zip(new_chars[prefix..].iter().rev())
        .take_while(|(left, right)| left == right)
        .count();
    let old_end_char = old_chars.len() - suffix;
    let new_end_char = new_chars.len() - suffix;
    let start_byte: usize = old_chars[..prefix].iter().map(|ch| ch.len_utf8()).sum();
    let end_byte: usize = old_chars[..old_end_char]
        .iter()
        .map(|ch| ch.len_utf8())
        .sum();
    let inserted: String = new_chars[prefix..new_end_char].iter().collect();
    let start = line_column_at(old_text, start_byte);
    let end = line_column_at(old_text, end_byte);
    json!({
        "range": {
            "start": {"line": start.line, "character": start.character},
            "end": {"line": end.line, "character": end.character},
        },
        "text": inserted,
    })
}

fn line_column_at(text: &str, byte_offset: usize) -> LineColumn {
    let offset = byte_offset.min(text.len());
    let prefix = &text[..offset];
    let line = prefix.bytes().filter(|byte| *byte == b'\n').count() as u32;
    let line_start = prefix.rfind('\n').map_or(0, |index| index + 1);
    let character = prefix[line_start..]
        .chars()
        .map(|ch| ch.len_utf16() as u32)
        .sum();
    LineColumn::new(line, character)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn incremental_change_covers_only_the_edited_middle_with_utf16_columns() {
        let change = incremental_content_change(
            "fn main() {\n    let x = 1;\n}\n",
            "fn main() {\n    let x = 2;\n}\n",
        );
        assert_eq!(change["range"]["start"]["line"], 1);
        assert_eq!(change["range"]["start"]["character"], 12);
        assert_eq!(change["range"]["end"]["line"], 1);
        assert_eq!(change["range"]["end"]["character"], 13);
        assert_eq!(change["text"], "2");

        let change = incremental_content_change("a😀b", "a😀xc");
        assert_eq!(change["range"]["start"]["character"], 3);
        assert_eq!(change["range"]["end"]["character"], 4);
        assert_eq!(change["text"], "xc");
    }
}
