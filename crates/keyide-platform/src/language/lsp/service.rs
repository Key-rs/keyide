//! 中性 `LanguageService` 的 LSP 适配器；`lsp_types` 类型不离开本模块。

use std::path::Path;

use lsp_types as lsp;
use serde_json::{Value, json};

use crate::language::lsp::client::LspClient;
use crate::language::lsp::convert::{
    code_actions_from_lsp, completion_from_lsp, definition_from_lsp, document_symbols_from_lsp,
    formatting_from_lsp, hover_from_lsp, references_from_lsp, request_uri, to_lsp_position,
    to_lsp_range, workspace_symbols_from_lsp,
};
use crate::language::types::{
    CodeAction, CompletionContext, CompletionItem, DocumentSnapshot, DocumentSymbol, Hover,
    LanguageCapabilities, LanguageError, LanguageFuture, LanguageService, LanguageState,
    LineColumn, Location, TextEdit, TextRange, WorkspaceSymbol,
};

#[derive(Clone)]
pub struct LspLanguageService {
    client: LspClient,
}

impl LspLanguageService {
    pub(crate) fn new(client: LspClient) -> Self {
        Self { client }
    }

    pub fn client(&self) -> &LspClient {
        &self.client
    }

    pub fn state(&self) -> LanguageState {
        self.client.state()
    }

    fn position_params(&self, path: &Path, position: LineColumn) -> Result<Value, LanguageError> {
        let uri = request_uri(path)?;
        Ok(json!({
            "textDocument": {"uri": uri},
            "position": to_lsp_position(position),
        }))
    }

    fn unsupported<T: Send + 'static>(feature: &'static str) -> LanguageFuture<T> {
        Box::pin(async move { Err(LanguageError::Unsupported { feature }) })
    }
}

impl LanguageService for LspLanguageService {
    fn capabilities(&self) -> LanguageCapabilities {
        self.client.capabilities()
    }

    fn open_document(&self, document: DocumentSnapshot) {
        self.client.open_document(document);
    }

    fn change_document(&self, document: DocumentSnapshot) {
        self.client.change_document(document);
    }

    fn close_document(&self, path: &Path) {
        self.client.close_document(path);
    }

    fn diagnostic_snapshot(&self, path: &Path) -> Vec<crate::language::types::Diagnostic> {
        self.client.diagnostic_snapshot(path)
    }

    fn document_symbols(&self, path: &Path) -> LanguageFuture<Vec<DocumentSymbol>> {
        if !self.capabilities().document_symbols {
            return Self::unsupported("document_symbols");
        }
        let uri = match request_uri(path) {
            Ok(uri) => uri,
            Err(err) => return Box::pin(async move { Err(err) }),
        };
        let future = self.client.request_value(
            "textDocument/documentSymbol",
            json!({"textDocument": {"uri": uri}}),
        );
        Box::pin(async move {
            let value = future.await?;
            let response = serde_json::from_value::<Option<lsp::DocumentSymbolResponse>>(value)
                .map_err(|err| {
                    LanguageError::Protocol(format!("documentSymbol 响应无效: {err}"))
                })?;
            Ok(document_symbols_from_lsp(response))
        })
    }

    fn workspace_symbols(&self, query: &str) -> LanguageFuture<Vec<WorkspaceSymbol>> {
        if !self.capabilities().workspace_symbols {
            return Self::unsupported("workspace_symbols");
        }
        let future = self
            .client
            .request_value("workspace/symbol", json!({"query": query}));
        Box::pin(async move {
            let value = future.await?;
            let response = serde_json::from_value::<Option<lsp::WorkspaceSymbolResponse>>(value)
                .map_err(|err| {
                    LanguageError::Protocol(format!("workspace/symbol 响应无效: {err}"))
                })?;
            Ok(workspace_symbols_from_lsp(response))
        })
    }

    fn hover(&self, path: &Path, position: LineColumn) -> LanguageFuture<Option<Hover>> {
        if !self.capabilities().hover {
            return Self::unsupported("hover");
        }
        let params = match self.position_params(path, position) {
            Ok(params) => params,
            Err(err) => return Box::pin(async move { Err(err) }),
        };
        let future = self.client.request_value("textDocument/hover", params);
        Box::pin(async move {
            let value = future.await?;
            let hover = serde_json::from_value::<Option<lsp::Hover>>(value)
                .map_err(|err| LanguageError::Protocol(format!("hover 响应无效: {err}")))?;
            Ok(hover_from_lsp(hover))
        })
    }

    fn completion(
        &self,
        path: &Path,
        position: LineColumn,
        context: CompletionContext,
    ) -> LanguageFuture<Vec<CompletionItem>> {
        if !self.capabilities().completion {
            return Self::unsupported("completion");
        }
        let mut params = match self.position_params(path, position) {
            Ok(params) => params,
            Err(err) => return Box::pin(async move { Err(err) }),
        };
        if let Some(character) = context.trigger_character {
            params["context"] = json!({
                "triggerKind": 2,
                "triggerCharacter": character.to_string(),
            });
        } else {
            params["context"] = json!({"triggerKind": 1});
        }
        let future = self.client.request_value("textDocument/completion", params);
        Box::pin(async move {
            let value = future.await?;
            let response = serde_json::from_value::<Option<lsp::CompletionResponse>>(value)
                .map_err(|err| LanguageError::Protocol(format!("completion 响应无效: {err}")))?;
            Ok(completion_from_lsp(response))
        })
    }

    fn definition(&self, path: &Path, position: LineColumn) -> LanguageFuture<Vec<Location>> {
        if !self.capabilities().definition {
            return Self::unsupported("definition");
        }
        let params = match self.position_params(path, position) {
            Ok(params) => params,
            Err(err) => return Box::pin(async move { Err(err) }),
        };
        let future = self.client.request_value("textDocument/definition", params);
        Box::pin(async move {
            let value = future.await?;
            let response = serde_json::from_value::<Option<lsp::GotoDefinitionResponse>>(value)
                .map_err(|err| LanguageError::Protocol(format!("definition 响应无效: {err}")))?;
            Ok(definition_from_lsp(response))
        })
    }

    fn references(
        &self,
        path: &Path,
        position: LineColumn,
        include_declaration: bool,
    ) -> LanguageFuture<Vec<Location>> {
        if !self.capabilities().references {
            return Self::unsupported("references");
        }
        let mut params = match self.position_params(path, position) {
            Ok(params) => params,
            Err(err) => return Box::pin(async move { Err(err) }),
        };
        params["context"] = json!({"includeDeclaration": include_declaration});
        let future = self.client.request_value("textDocument/references", params);
        Box::pin(async move {
            let value = future.await?;
            let locations = serde_json::from_value::<Option<Vec<lsp::Location>>>(value)
                .map_err(|err| LanguageError::Protocol(format!("references 响应无效: {err}")))?
                .unwrap_or_default();
            Ok(references_from_lsp(locations))
        })
    }

    fn formatting(&self, path: &Path) -> LanguageFuture<Vec<TextEdit>> {
        if !self.capabilities().formatting {
            return Self::unsupported("formatting");
        }
        let uri = match request_uri(path) {
            Ok(uri) => uri,
            Err(err) => return Box::pin(async move { Err(err) }),
        };
        let params = json!({
            "textDocument": {"uri": uri},
            "options": {"tabSize": 4, "insertSpaces": true},
        });
        let future = self.client.request_value("textDocument/formatting", params);
        Box::pin(async move {
            let value = future.await?;
            let edits = serde_json::from_value::<Option<Vec<lsp::TextEdit>>>(value)
                .map_err(|err| LanguageError::Protocol(format!("formatting 响应无效: {err}")))?;
            Ok(formatting_from_lsp(edits))
        })
    }

    fn code_actions(&self, path: &Path, range: TextRange) -> LanguageFuture<Vec<CodeAction>> {
        if !self.capabilities().code_actions {
            return Self::unsupported("code_actions");
        }
        let uri = match request_uri(path) {
            Ok(uri) => uri,
            Err(err) => return Box::pin(async move { Err(err) }),
        };
        let params = json!({
            "textDocument": {"uri": uri},
            "range": to_lsp_range(range),
            "context": {"diagnostics": []},
        });
        let future = self.client.request_value("textDocument/codeAction", params);
        Box::pin(async move {
            let value = future.await?;
            let response = serde_json::from_value::<Option<lsp::CodeActionResponse>>(value)
                .map_err(|err| LanguageError::Protocol(format!("codeAction 响应无效: {err}")))?;
            Ok(code_actions_from_lsp(response, &uri))
        })
    }
}
