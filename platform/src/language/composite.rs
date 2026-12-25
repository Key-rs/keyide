//! 多服务器组合 `LanguageService`：同语言/同文件可同时路由到多个后端。
//!
//! 文档同步广播给全部子服务；请求按能力路由到首个声明支持的子服务；
//! 符号/诊断按来源聚合，语义 token 图例取首个可用图例。

use std::path::Path;
use std::sync::Arc;

use crate::language::types::{
    CodeAction, CompletionContext, CompletionItem, Diagnostic, DocumentHighlight, DocumentSnapshot,
    DocumentSymbol, Hover, InlayHint, LanguageCapabilities, LanguageError, LanguageFuture,
    LanguageService, Location, SemanticToken, SemanticTokensLegend, SignatureHelp,
    TextDocumentSyncKind, TextEdit, TextRange, WorkspaceEdit, WorkspaceFolder, WorkspaceSymbol,
};

pub struct CompositeLanguageService {
    services: Vec<Arc<dyn LanguageService>>,
}

impl CompositeLanguageService {
    pub fn new(services: Vec<Arc<dyn LanguageService>>) -> Self {
        Self { services }
    }

    pub fn services(&self) -> &[Arc<dyn LanguageService>] {
        &self.services
    }

    fn route<R: Send + 'static>(
        &self,
        feature: &'static str,
        supports: impl Fn(LanguageCapabilities) -> bool,
        call: impl FnOnce(Arc<dyn LanguageService>) -> LanguageFuture<R>,
    ) -> LanguageFuture<R> {
        match self
            .services
            .iter()
            .find(|service| supports(service.capabilities()))
            .cloned()
        {
            Some(service) => call(service),
            None => Box::pin(async move { Err(LanguageError::Unsupported { feature }) }),
        }
    }
}

/// 0 → None；1 → 原服务；多个 → 组合服务。
pub fn merge_language_services(
    services: Vec<Arc<dyn LanguageService>>,
) -> Option<Arc<dyn LanguageService>> {
    match services.len() {
        0 => None,
        1 => services.into_iter().next(),
        _ => Some(Arc::new(CompositeLanguageService::new(services))),
    }
}

impl LanguageService for CompositeLanguageService {
    fn capabilities(&self) -> LanguageCapabilities {
        let mut caps = LanguageCapabilities::default();
        for service in &self.services {
            let next = service.capabilities();
            caps.diagnostics |= next.diagnostics;
            caps.pull_diagnostics |= next.pull_diagnostics;
            caps.completion |= next.completion;
            caps.completion_resolve |= next.completion_resolve;
            caps.hover |= next.hover;
            caps.definition |= next.definition;
            caps.references |= next.references;
            caps.document_symbols |= next.document_symbols;
            caps.workspace_symbols |= next.workspace_symbols;
            caps.document_highlights |= next.document_highlights;
            caps.formatting |= next.formatting;
            caps.code_actions |= next.code_actions;
            caps.rename |= next.rename;
            caps.rename_prepare |= next.rename_prepare;
            caps.signature_help |= next.signature_help;
            caps.inlay_hints |= next.inlay_hints;
            caps.semantic_tokens |= next.semantic_tokens;
            caps.workspace_folders |= next.workspace_folders;
            caps.sync_kind = match (caps.sync_kind, next.sync_kind) {
                (TextDocumentSyncKind::Incremental, _) | (_, TextDocumentSyncKind::Incremental) => {
                    TextDocumentSyncKind::Incremental
                }
                (TextDocumentSyncKind::Full, _) | (_, TextDocumentSyncKind::Full) => {
                    TextDocumentSyncKind::Full
                }
                _ => TextDocumentSyncKind::None,
            };
        }
        caps
    }

    fn open_document(&self, document: DocumentSnapshot) {
        for service in &self.services {
            service.open_document(document.clone());
        }
    }

    fn change_document(&self, document: DocumentSnapshot) {
        for service in &self.services {
            service.change_document(document.clone());
        }
    }

    fn close_document(&self, path: &Path) {
        for service in &self.services {
            service.close_document(path);
        }
    }

    fn diagnostic_snapshot(&self, path: &Path) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        for service in &self.services {
            for diagnostic in service.diagnostic_snapshot(path) {
                if !out.contains(&diagnostic) {
                    out.push(diagnostic);
                }
            }
        }
        out
    }

    fn document_symbols(&self, path: &Path) -> LanguageFuture<Vec<DocumentSymbol>> {
        let path = path.to_path_buf();
        self.route(
            "document_symbols",
            |caps| caps.document_symbols,
            move |service| service.document_symbols(&path),
        )
    }

    fn workspace_symbols(&self, query: &str) -> LanguageFuture<Vec<WorkspaceSymbol>> {
        let futures: Vec<_> = self
            .services
            .iter()
            .filter(|service| service.capabilities().workspace_symbols)
            .map(|service| service.workspace_symbols(query))
            .collect();
        if futures.is_empty() {
            return Box::pin(async move {
                Err(LanguageError::Unsupported {
                    feature: "workspace_symbols",
                })
            });
        }
        Box::pin(async move {
            let mut out = Vec::new();
            let mut last_error = None;
            let mut succeeded = false;
            for future in futures {
                match future.await {
                    Ok(symbols) => {
                        succeeded = true;
                        out.extend(symbols);
                    }
                    Err(LanguageError::Unsupported { .. }) => {}
                    Err(error) => last_error = Some(error),
                }
            }
            if !succeeded && let Some(error) = last_error {
                return Err(error);
            }
            Ok(out)
        })
    }

    fn hover(
        &self,
        path: &Path,
        position: crate::language::types::LineColumn,
    ) -> LanguageFuture<Option<Hover>> {
        let path = path.to_path_buf();
        self.route(
            "hover",
            |caps| caps.hover,
            move |service| service.hover(&path, position),
        )
    }

    fn completion(
        &self,
        path: &Path,
        position: crate::language::types::LineColumn,
        context: CompletionContext,
    ) -> LanguageFuture<Vec<CompletionItem>> {
        let path = path.to_path_buf();
        self.route(
            "completion",
            |caps| caps.completion,
            move |service| service.completion(&path, position, context),
        )
    }

    fn definition(
        &self,
        path: &Path,
        position: crate::language::types::LineColumn,
    ) -> LanguageFuture<Vec<Location>> {
        let path = path.to_path_buf();
        self.route(
            "definition",
            |caps| caps.definition,
            move |service| service.definition(&path, position),
        )
    }

    fn references(
        &self,
        path: &Path,
        position: crate::language::types::LineColumn,
        include_declaration: bool,
    ) -> LanguageFuture<Vec<Location>> {
        let path = path.to_path_buf();
        self.route(
            "references",
            |caps| caps.references,
            move |service| service.references(&path, position, include_declaration),
        )
    }

    fn formatting(&self, path: &Path) -> LanguageFuture<Vec<TextEdit>> {
        let path = path.to_path_buf();
        self.route(
            "formatting",
            |caps| caps.formatting,
            move |service| service.formatting(&path),
        )
    }

    fn code_actions(&self, path: &Path, range: TextRange) -> LanguageFuture<Vec<CodeAction>> {
        let path = path.to_path_buf();
        let services: Vec<Arc<dyn LanguageService>> = self
            .services
            .iter()
            .filter(|service| service.capabilities().code_actions)
            .cloned()
            .collect();
        if services.is_empty() {
            return Box::pin(async move {
                Err(LanguageError::Unsupported {
                    feature: "code_actions",
                })
            });
        }
        Box::pin(async move {
            let mut out = Vec::new();
            let mut last_error = None;
            let mut succeeded = false;
            for service in services {
                match service.code_actions(&path, range).await {
                    Ok(actions) => {
                        succeeded = true;
                        out.extend(actions);
                    }
                    Err(LanguageError::Unsupported { .. }) => {}
                    Err(error) => last_error = Some(error),
                }
            }
            if !succeeded && let Some(error) = last_error {
                return Err(error);
            }
            Ok(out)
        })
    }

    fn apply_code_action_data(&self, data: &str) {
        for service in &self.services {
            service.apply_code_action_data(data);
        }
    }

    fn semantic_tokens_legend(&self) -> Option<SemanticTokensLegend> {
        self.services
            .iter()
            .find_map(|service| service.semantic_tokens_legend())
    }

    fn resolve_completion(&self, item: CompletionItem) -> LanguageFuture<CompletionItem> {
        self.route(
            "completion_resolve",
            |caps| caps.completion_resolve,
            move |service| service.resolve_completion(item),
        )
    }

    fn prepare_rename(
        &self,
        path: &Path,
        position: crate::language::types::LineColumn,
    ) -> LanguageFuture<Option<TextRange>> {
        let path = path.to_path_buf();
        self.route(
            "prepare_rename",
            |caps| caps.rename,
            move |service| service.prepare_rename(&path, position),
        )
    }

    fn rename(
        &self,
        path: &Path,
        position: crate::language::types::LineColumn,
        new_name: &str,
    ) -> LanguageFuture<WorkspaceEdit> {
        let path = path.to_path_buf();
        let new_name = new_name.to_string();
        self.route(
            "rename",
            |caps| caps.rename,
            move |service| service.rename(&path, position, &new_name),
        )
    }

    fn document_highlights(
        &self,
        path: &Path,
        position: crate::language::types::LineColumn,
    ) -> LanguageFuture<Vec<DocumentHighlight>> {
        let path = path.to_path_buf();
        self.route(
            "document_highlights",
            |caps| caps.document_highlights,
            move |service| service.document_highlights(&path, position),
        )
    }

    fn signature_help(
        &self,
        path: &Path,
        position: crate::language::types::LineColumn,
    ) -> LanguageFuture<Option<SignatureHelp>> {
        let path = path.to_path_buf();
        self.route(
            "signature_help",
            |caps| caps.signature_help,
            move |service| service.signature_help(&path, position),
        )
    }

    fn inlay_hints(&self, path: &Path, range: TextRange) -> LanguageFuture<Vec<InlayHint>> {
        let path = path.to_path_buf();
        self.route(
            "inlay_hints",
            |caps| caps.inlay_hints,
            move |service| service.inlay_hints(&path, range),
        )
    }

    fn semantic_tokens(&self, path: &Path) -> LanguageFuture<Vec<SemanticToken>> {
        let path = path.to_path_buf();
        self.route(
            "semantic_tokens",
            |caps| caps.semantic_tokens,
            move |service| service.semantic_tokens(&path),
        )
    }

    fn pull_diagnostics(&self, path: &Path) -> LanguageFuture<Vec<Diagnostic>> {
        let path = path.to_path_buf();
        let services: Vec<Arc<dyn LanguageService>> = self
            .services
            .iter()
            .filter(|service| service.capabilities().pull_diagnostics)
            .cloned()
            .collect();
        if services.is_empty() {
            return Box::pin(async move {
                Err(LanguageError::Unsupported {
                    feature: "pull_diagnostics",
                })
            });
        }
        Box::pin(async move {
            let mut out = Vec::new();
            let mut last_error = None;
            let mut succeeded = false;
            for service in services {
                match service.pull_diagnostics(&path).await {
                    Ok(diagnostics) => {
                        succeeded = true;
                        for diagnostic in diagnostics {
                            if !out.contains(&diagnostic) {
                                out.push(diagnostic);
                            }
                        }
                    }
                    Err(LanguageError::Unsupported { .. }) => {}
                    Err(error) => last_error = Some(error),
                }
            }
            if !succeeded && let Some(error) = last_error {
                return Err(error);
            }
            Ok(out)
        })
    }

    fn workspace_folders(&self) -> Vec<WorkspaceFolder> {
        self.services
            .iter()
            .map(|service| service.workspace_folders())
            .find(|folders| !folders.is_empty())
            .unwrap_or_default()
    }

    fn change_workspace_folders(&self, folders: &[WorkspaceFolder]) {
        for service in &self.services {
            service.change_workspace_folders(folders);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::language::types::{DiagnosticSeverity, LineColumn, OutlineKind, WorkspaceSymbol};
    use std::sync::Mutex;

    #[derive(Default)]
    struct FakeService {
        name: &'static str,
        caps: LanguageCapabilities,
        events: Arc<Mutex<Vec<String>>>,
        workspace_symbols: Vec<WorkspaceSymbol>,
        diagnostics: Vec<Diagnostic>,
    }

    impl LanguageService for FakeService {
        fn capabilities(&self) -> LanguageCapabilities {
            self.caps
        }

        fn hover(&self, _path: &Path, _position: LineColumn) -> LanguageFuture<Option<Hover>> {
            let name = self.name;
            Box::pin(async move {
                Ok(Some(Hover {
                    contents: name.to_string(),
                    range: None,
                }))
            })
        }

        fn open_document(&self, document: DocumentSnapshot) {
            self.events.lock().unwrap().push(format!(
                "{}:open:{}",
                self.name,
                document.path.display()
            ));
        }

        fn change_document(&self, document: DocumentSnapshot) {
            self.events
                .lock()
                .unwrap()
                .push(format!("{}:change:{}", self.name, document.version));
        }

        fn workspace_symbols(&self, _query: &str) -> LanguageFuture<Vec<WorkspaceSymbol>> {
            let symbols = self.workspace_symbols.clone();
            Box::pin(async move { Ok(symbols) })
        }

        fn diagnostic_snapshot(&self, _path: &Path) -> Vec<Diagnostic> {
            self.diagnostics.clone()
        }

        fn semantic_tokens_legend(&self) -> Option<SemanticTokensLegend> {
            self.caps.semantic_tokens.then(|| SemanticTokensLegend {
                token_types: vec![self.name.into()],
                token_modifiers: Vec::new(),
            })
        }

        fn change_workspace_folders(&self, folders: &[WorkspaceFolder]) {
            self.events
                .lock()
                .unwrap()
                .push(format!("{}:folders:{}", self.name, folders.len()));
        }
    }

    fn location(name: &str) -> WorkspaceSymbol {
        WorkspaceSymbol {
            name: name.into(),
            detail: None,
            kind: OutlineKind::Function,
            location: Location {
                path: "src/lib.rs".into(),
                range: TextRange::new(LineColumn::new(0, 0), LineColumn::new(0, 1)),
            },
        }
    }

    #[test]
    fn composite_broadcasts_documents_and_routes_requests_by_capability() {
        let events = Arc::new(Mutex::new(Vec::new()));
        let primary = Arc::new(FakeService {
            name: "primary",
            caps: LanguageCapabilities {
                workspace_symbols: true,
                ..Default::default()
            },
            events: Arc::clone(&events),
            workspace_symbols: vec![location("PrimarySymbol")],
            diagnostics: Vec::new(),
        });
        let extra = Arc::new(FakeService {
            name: "extra",
            caps: LanguageCapabilities {
                hover: true,
                workspace_symbols: true,
                semantic_tokens: true,
                ..Default::default()
            },
            events: Arc::clone(&events),
            workspace_symbols: vec![location("ExtraSymbol")],
            diagnostics: vec![Diagnostic {
                range: TextRange::new(LineColumn::new(0, 0), LineColumn::new(0, 1)),
                severity: DiagnosticSeverity::Warning,
                message: "extra diagnostic".into(),
                source: Some("extra".into()),
                code: None,
            }],
        });
        let services: Vec<Arc<dyn LanguageService>> = vec![primary, extra];

        let composite = CompositeLanguageService::new(services);
        assert!(composite.capabilities().hover);
        assert!(composite.capabilities().workspace_symbols);
        assert!(composite.capabilities().semantic_tokens);

        let snapshot = DocumentSnapshot::new("src/lib.rs", "rust", 1, "fn a() {}");
        composite.open_document(snapshot.clone());
        composite.change_document(DocumentSnapshot::new("src/lib.rs", "rust", 2, "fn b() {}"));
        composite.change_workspace_folders(&[WorkspaceFolder::new("a"), WorkspaceFolder::new("b")]);
        let events = events.lock().unwrap();
        assert!(events.contains(&"primary:open:src/lib.rs".to_string()));
        assert!(events.contains(&"extra:open:src/lib.rs".to_string()));
        assert!(events.contains(&"primary:change:2".to_string()));
        assert!(events.contains(&"extra:folders:2".to_string()));
        drop(events);

        let hover =
            futures::executor::block_on(composite.hover(Path::new("a.rs"), LineColumn::new(0, 0)))
                .expect("extra 的 hover 能力应被路由");
        assert_eq!(hover.expect("hover").contents, "extra");

        let symbols = futures::executor::block_on(composite.workspace_symbols(""))
            .expect("workspace symbols");
        assert_eq!(symbols.len(), 2);
        assert_eq!(composite.diagnostic_snapshot(Path::new("a.rs")).len(), 1);
        assert_eq!(
            composite
                .semantic_tokens_legend()
                .expect("图例")
                .token_types,
            vec!["extra".to_string()]
        );

        let merged = merge_language_services(Vec::new());
        assert!(merged.is_none());
        let single =
            merge_language_services(vec![Arc::new(FakeService::default())]).expect("single");
        assert!(Arc::ptr_eq(&single, &single));
        let unsupported = CompositeLanguageService::new(vec![Arc::new(FakeService::default())]);
        assert!(matches!(
            futures::executor::block_on(
                unsupported.hover(Path::new("a.rs"), LineColumn::new(0, 0))
            ),
            Err(LanguageError::Unsupported { feature: "hover" })
        ));
    }
}
