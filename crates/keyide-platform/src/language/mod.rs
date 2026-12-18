//! 平台语言层：中性语言服务契约、语言注册表、Tree-sitter 语法快照与 LSP 适配器。

pub mod descriptor;
pub mod lsp;
pub mod registry;
pub mod syntax;
pub mod types;

pub use descriptor::{LanguageDescriptor, LanguageServerConfig};
pub use lsp::{LspClient, LspLanguageService, LspServer, file_uri_to_path, path_to_file_uri};
pub use registry::{LANGUAGE_EP, LanguageRegistry};
pub use syntax::{FoldRange, SyntaxEngine, SyntaxError, SyntaxSnapshot, SyntaxSpan};
pub use types::{
    CodeAction, CompletionContext, CompletionItem, CompletionKind, Diagnostic, DiagnosticSeverity,
    DocumentHighlight, DocumentHighlightKind, DocumentSnapshot, DocumentSymbol, FileEdit, Hover,
    InlayHint, InlayHintKind, LanguageCapabilities, LanguageError, LanguageEvent,
    LanguageEventStream, LanguageFuture, LanguageService, LanguageState, LineColumn, Location,
    OutlineKind, ParameterInformation, SemanticToken, SemanticTokensLegend, SignatureHelp,
    SignatureInformation, TextDocumentSyncKind, TextEdit, TextRange, WorkspaceEdit,
    WorkspaceSymbol,
};
