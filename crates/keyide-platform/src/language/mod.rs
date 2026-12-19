//! 平台语言层：中性语言服务契约、语言注册表、语法快照与 LSP 适配器。

pub mod composite;
pub mod descriptor;
pub mod lsp;
pub mod psi;
pub mod registry;
pub mod restart;
pub mod syntax;
pub mod types;

pub use composite::{CompositeLanguageService, merge_language_services};
pub use descriptor::{
    LanguageDescriptor, LanguageServerConfig, LanguageServerOverride, LanguageServerSettings,
    merge_language_server_overrides,
};
pub use lsp::{LspClient, LspLanguageService, LspServer, file_uri_to_path, path_to_file_uri};
pub use psi::{
    MAX_PSI_INJECTIONS, PsiByteRange, PsiContribution, PsiDiagnostic, PsiDocument, PsiElementRef,
    PsiError, PsiFile, PsiFileView, PsiFileViewProvider, PsiInjectedFile, PsiInjectionProvider,
    PsiInjectionRegion, PsiLanguageProvider, PsiLocalDefinition, PsiLocalReference, PsiNode,
    PsiNodeId, PsiParseInput, PsiParseOutcome, PsiProviderRegistry, PsiReferenceMatch,
    PsiReferenceProvider, PsiRenamePlan, PsiRenameProvider, PsiResolveProvider, PsiResolveResult,
    PsiScope, PsiSemanticRequest, PsiService, PsiSeverity, PsiStampSnapshot, PsiStamps, PsiStub,
    PsiStubIndex, PsiStubProvider, PsiStubRef, PsiStubTree, PsiSymbol, PsiSymbolProvider,
    PsiTarget, PsiTextEdit,
};
pub use registry::{LANGUAGE_EP, LanguageRegistry};
pub use restart::RestartPolicy;
pub use syntax::{
    FoldRange, SyntaxEngine, SyntaxError, SyntaxLanguage, SyntaxRegistry, SyntaxSnapshot,
    SyntaxSpan,
};
pub use types::{
    CodeAction, CompletionContext, CompletionItem, CompletionKind, Diagnostic, DiagnosticSeverity,
    DocumentHighlight, DocumentHighlightKind, DocumentSnapshot, DocumentSymbol, FileEdit, Hover,
    InlayHint, InlayHintKind, LanguageCapabilities, LanguageClientInfo, LanguageError,
    LanguageEvent, LanguageEventStream, LanguageFuture, LanguageService, LanguageState, LineColumn,
    Location, OutlineKind, ParameterInformation, SemanticToken, SemanticTokensLegend,
    SignatureHelp, SignatureInformation, TextDocumentSyncKind, TextEdit, TextRange, WorkspaceEdit,
    WorkspaceFolder, WorkspaceSymbol,
};
