//! 平台语言层：中性语言服务契约、语言注册表、语法快照与 LSP 适配器。

pub mod analysis_exclusions;
pub mod composite;
pub mod descriptor;
pub mod edits;
pub mod grazi;
pub mod inspections;
pub mod json_schema;
pub mod lsp;
pub mod psi;
pub mod registry;
pub mod restart;
pub mod router;
pub mod schema_store;
pub mod syntax;
pub mod template_data;
pub mod text;
pub mod types;

pub use composite::{CompositeLanguageService, merge_language_services};
pub use descriptor::{
    LanguageDescriptor, LanguageServerConfig, LanguageServerOverride, LanguageServerSettings,
    merge_language_server_overrides,
};
pub use edits::apply_text_edits;
pub use grazi::{GRAZI_DIAGNOSTIC_SOURCE, GraziLanguageService, GraziRuleInfo, grazi_rule_catalog};
pub use json_schema::{
    JSON_SCHEMA_DIAGNOSTIC_SOURCE, JsonSchemaLanguageService, JsonSchemaRemoteSettings,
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
pub use router::{
    DEFAULT_LSP_FEATURE_TIMEOUT, FeatureSource, LanguageFeature, LanguageFeatureRouter,
    PSI_DIAGNOSTIC_SOURCE, RouteMeta, Routed, RoutedLocation,
};
pub use schema_store::{SCHEMASTORE_CATALOG_URL, SchemaCatalogEntry};
pub use syntax::{
    FoldRange, SyntaxEngine, SyntaxError, SyntaxLanguage, SyntaxRegistry, SyntaxSnapshot,
    SyntaxSpan,
};
pub use text::{
    MAX_SYNTAX_FILE_BYTES, MAX_SYNTAX_LINE_BYTES, byte_offset_to_line_column,
    line_column_to_byte_offset, line_column_to_char_column, syntax_within_budget,
    within_syntax_budget,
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
