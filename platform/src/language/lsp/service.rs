//! 中性 `LanguageService` 的 LSP 适配器；`lsp_types` 类型不离开本模块。

use std::path::Path;

use lsp_types as lsp;
use serde_json::{Value, json};

use crate::language::lsp::client::LspClient;
use crate::language::lsp::convert::{
    code_actions_from_lsp, completion_from_lsp, completion_item_from_lsp, completion_item_to_lsp,
    definition_from_lsp, document_highlights_from_lsp, document_symbols_from_lsp,
    formatting_from_lsp, hover_from_lsp, inlay_hints_from_lsp, prepare_rename_from_lsp,
    pull_diagnostics_from_lsp, references_from_lsp, request_uri, semantic_tokens_from_lsp,
    signature_help_from_lsp, to_lsp_position, to_lsp_range, workspace_edit_from_lsp,
    workspace_symbols_from_lsp,
};
use crate::language::types::{
    CodeAction, CompletionContext, CompletionItem, Diagnostic, DocumentHighlight, DocumentSnapshot,
    DocumentSymbol, Hover, InlayHint, LanguageCapabilities, LanguageError, LanguageFuture,
    LanguageService, LanguageState, LineColumn, Location, SemanticToken, SemanticTokensLegend,
    SignatureHelp, TextEdit, TextRange, WorkspaceEdit, WorkspaceFolder, WorkspaceSymbol,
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
        let (future, open_versions) = self
            .client
            .request_workspace_edit("textDocument/codeAction", params);
        Box::pin(async move {
            let value = future.await?;
            let response = serde_json::from_value::<Option<lsp::CodeActionResponse>>(value)
                .map_err(|err| LanguageError::Protocol(format!("codeAction 响应无效: {err}")))?;
            Ok(code_actions_from_lsp(response, &open_versions))
        })
    }

    fn semantic_tokens_legend(&self) -> Option<SemanticTokensLegend> {
        self.client.semantic_tokens_legend()
    }

    fn resolve_completion(&self, item: CompletionItem) -> LanguageFuture<CompletionItem> {
        if !self.capabilities().completion_resolve {
            return Self::unsupported("completion_resolve");
        }
        let params = match completion_item_to_lsp(item) {
            Ok(item) => match serde_json::to_value(item) {
                Ok(value) => value,
                Err(err) => {
                    return Box::pin(async move {
                        Err(LanguageError::Protocol(format!(
                            "completionItem 序列化失败: {err}"
                        )))
                    });
                }
            },
            Err(err) => return Box::pin(async move { Err(err) }),
        };
        let future = self.client.request_value("completionItem/resolve", params);
        Box::pin(async move {
            let value = future.await?;
            let resolved = serde_json::from_value::<lsp::CompletionItem>(value).map_err(|err| {
                LanguageError::Protocol(format!("completion resolve 响应无效: {err}"))
            })?;
            Ok(completion_item_from_lsp(resolved))
        })
    }

    fn prepare_rename(
        &self,
        path: &Path,
        position: LineColumn,
    ) -> LanguageFuture<Option<TextRange>> {
        let capabilities = self.capabilities();
        if !capabilities.rename {
            return Self::unsupported("prepare_rename");
        }
        if !capabilities.rename_prepare {
            return Box::pin(async move { Ok(None) });
        }
        let params = match self.position_params(path, position) {
            Ok(params) => params,
            Err(err) => return Box::pin(async move { Err(err) }),
        };
        let future = self
            .client
            .request_value("textDocument/prepareRename", params);
        Box::pin(async move {
            let value = future.await?;
            let response = serde_json::from_value::<Option<lsp::PrepareRenameResponse>>(value)
                .map_err(|err| LanguageError::Protocol(format!("prepareRename 响应无效: {err}")))?;
            Ok(prepare_rename_from_lsp(response))
        })
    }

    fn rename(
        &self,
        path: &Path,
        position: LineColumn,
        new_name: &str,
    ) -> LanguageFuture<WorkspaceEdit> {
        if !self.capabilities().rename {
            return Self::unsupported("rename");
        }
        let mut params = match self.position_params(path, position) {
            Ok(params) => params,
            Err(err) => return Box::pin(async move { Err(err) }),
        };
        params["newName"] = json!(new_name);
        let (future, open_versions) = self
            .client
            .request_workspace_edit("textDocument/rename", params);
        Box::pin(async move {
            let value = future.await?;
            let edit =
                serde_json::from_value::<Option<lsp::WorkspaceEdit>>(value).map_err(|err| {
                    LanguageError::WorkspaceEditRejected(format!("rename 响应无效: {err}"))
                })?;
            match edit {
                Some(edit) => workspace_edit_from_lsp(edit, &open_versions),
                None => Ok(WorkspaceEdit::default()),
            }
        })
    }

    fn document_highlights(
        &self,
        path: &Path,
        position: LineColumn,
    ) -> LanguageFuture<Vec<DocumentHighlight>> {
        if !self.capabilities().document_highlights {
            return Self::unsupported("document_highlights");
        }
        let params = match self.position_params(path, position) {
            Ok(params) => params,
            Err(err) => return Box::pin(async move { Err(err) }),
        };
        let future = self
            .client
            .request_value("textDocument/documentHighlight", params);
        Box::pin(async move {
            let value = future.await?;
            let highlights = serde_json::from_value::<Option<Vec<lsp::DocumentHighlight>>>(value)
                .map_err(|err| {
                LanguageError::Protocol(format!("documentHighlight 响应无效: {err}"))
            })?;
            Ok(document_highlights_from_lsp(highlights))
        })
    }

    fn signature_help(
        &self,
        path: &Path,
        position: LineColumn,
    ) -> LanguageFuture<Option<SignatureHelp>> {
        if !self.capabilities().signature_help {
            return Self::unsupported("signature_help");
        }
        let mut params = match self.position_params(path, position) {
            Ok(params) => params,
            Err(err) => return Box::pin(async move { Err(err) }),
        };
        params["context"] = json!({"triggerKind": 1, "isRetrigger": false});
        let future = self
            .client
            .request_value("textDocument/signatureHelp", params);
        Box::pin(async move {
            let value = future.await?;
            let help = serde_json::from_value::<Option<lsp::SignatureHelp>>(value)
                .map_err(|err| LanguageError::Protocol(format!("signatureHelp 响应无效: {err}")))?;
            Ok(signature_help_from_lsp(help))
        })
    }

    fn inlay_hints(&self, path: &Path, range: TextRange) -> LanguageFuture<Vec<InlayHint>> {
        if !self.capabilities().inlay_hints {
            return Self::unsupported("inlay_hints");
        }
        let uri = match request_uri(path) {
            Ok(uri) => uri,
            Err(err) => return Box::pin(async move { Err(err) }),
        };
        let params = json!({
            "textDocument": {"uri": uri},
            "range": to_lsp_range(range),
        });
        let future = self.client.request_value("textDocument/inlayHint", params);
        Box::pin(async move {
            let value = future.await?;
            let hints = serde_json::from_value::<Option<Vec<lsp::InlayHint>>>(value)
                .map_err(|err| LanguageError::Protocol(format!("inlayHint 响应无效: {err}")))?;
            Ok(inlay_hints_from_lsp(hints))
        })
    }

    fn semantic_tokens(&self, path: &Path) -> LanguageFuture<Vec<SemanticToken>> {
        if !self.capabilities().semantic_tokens {
            return Self::unsupported("semantic_tokens");
        }
        let legend = self.client.semantic_tokens_legend().unwrap_or_default();
        let uri = match request_uri(path) {
            Ok(uri) => uri,
            Err(err) => return Box::pin(async move { Err(err) }),
        };
        let future = self.client.request_value(
            "textDocument/semanticTokens/full",
            json!({"textDocument": {"uri": uri}}),
        );
        Box::pin(async move {
            let value = future.await?;
            let tokens = serde_json::from_value::<lsp::SemanticTokens>(value).map_err(|err| {
                LanguageError::Protocol(format!("semanticTokens 响应无效: {err}"))
            })?;
            Ok(semantic_tokens_from_lsp(tokens, &legend))
        })
    }

    fn pull_diagnostics(&self, path: &Path) -> LanguageFuture<Vec<Diagnostic>> {
        if !self.capabilities().pull_diagnostics {
            return Self::unsupported("pull_diagnostics");
        }
        let uri = match request_uri(path) {
            Ok(uri) => uri,
            Err(err) => return Box::pin(async move { Err(err) }),
        };
        let client = self.client.clone();
        let path = path.to_path_buf();
        let future = self.client.request_value(
            "textDocument/diagnostic",
            json!({"textDocument": {"uri": uri}}),
        );
        Box::pin(async move {
            let value = future.await?;
            let report = serde_json::from_value::<lsp::DocumentDiagnosticReportResult>(value)
                .map_err(|err| LanguageError::Protocol(format!("diagnostic 响应无效: {err}")))?;
            match pull_diagnostics_from_lsp(report) {
                Some(diagnostics) => {
                    client.replace_diagnostics(&path, diagnostics.clone());
                    Ok(diagnostics)
                }
                None => Ok(client.diagnostic_snapshot(&path)),
            }
        })
    }

    fn workspace_folders(&self) -> Vec<WorkspaceFolder> {
        self.client.workspace_folders()
    }

    fn change_workspace_folders(&self, folders: &[WorkspaceFolder]) {
        self.client.change_workspace_folders(folders);
    }
}
