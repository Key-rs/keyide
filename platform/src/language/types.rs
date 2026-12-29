//! 平台语言服务的中性数据类型与 `LanguageService` 契约。
//!
//! 本文件不出现任何 LSP 协议类型：诊断/补全/hover/位置等全部是平台自有结构，
//! LSP 适配器只在内部转换（`language/lsp`）。

use std::fmt;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;

use futures::channel::mpsc;
use serde::{Deserialize, Serialize};

/// 语言无关的异步返回值；平台内部用 `futures`，对外不要求调用方认识具体 future 类型。
pub type LanguageFuture<T> =
    Pin<Box<dyn Future<Output = Result<T, LanguageError>> + Send + 'static>>;

/// 语言服务失败分类（含未配置/未就绪/协议/IO）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LanguageError {
    Unsupported {
        feature: &'static str,
    },
    Unavailable {
        language: String,
        reason: String,
    },
    NotReady {
        language: String,
    },
    Protocol(String),
    /// The server supplied an edit this client cannot apply in full.
    WorkspaceEditRejected(String),
    Io(String),
}

impl fmt::Display for LanguageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported { feature } => write!(f, "语言服务不支持该能力: {feature}"),
            Self::Unavailable { language, reason } => {
                write!(f, "语言服务不可用 [{language}]: {reason}")
            }
            Self::NotReady { language } => write!(f, "语言服务尚未就绪 [{language}]"),
            Self::Protocol(message) => write!(f, "语言服务协议错误: {message}"),
            Self::WorkspaceEditRejected(reason) => write!(f, "拒绝工作区编辑: {reason}"),
            Self::Io(message) => write!(f, "语言服务 IO 错误: {message}"),
        }
    }
}

impl std::error::Error for LanguageError {}

/// 零基行列位置；`character` 是 UTF-16 码元数（与 LSP 的文本位置口径一致）。
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct LineColumn {
    pub line: u32,
    pub character: u32,
}

impl LineColumn {
    pub const fn new(line: u32, character: u32) -> Self {
        Self { line, character }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TextRange {
    pub start: LineColumn,
    pub end: LineColumn,
}

impl TextRange {
    pub const fn new(start: LineColumn, end: LineColumn) -> Self {
        Self { start, end }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DiagnosticSeverity {
    Error,
    Warning,
    Information,
    Hint,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub range: TextRange,
    pub severity: DiagnosticSeverity,
    pub message: String,
    pub source: Option<String>,
    pub code: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CompletionContext {
    pub trigger_character: Option<char>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CompletionKind {
    Text,
    Method,
    Function,
    Constructor,
    Field,
    Variable,
    Class,
    Interface,
    Module,
    Property,
    Keyword,
    Snippet,
    Enum,
    Constant,
    Struct,
    Operator,
    TypeParameter,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompletionItem {
    pub label: String,
    pub detail: Option<String>,
    pub documentation: Option<String>,
    pub kind: CompletionKind,
    pub insert_text: String,
    pub replace: Option<TextRange>,
    pub sort_text: Option<String>,
    pub filter_text: Option<String>,
    /// 服务器不透明 resolve 数据（JSON 文本），用于 `completionItem/resolve` 回传。
    pub data: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DocumentHighlightKind {
    Text,
    Read,
    Write,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocumentHighlight {
    pub range: TextRange,
    pub kind: DocumentHighlightKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParameterInformation {
    pub label: String,
    pub documentation: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignatureInformation {
    pub label: String,
    pub documentation: Option<String>,
    pub parameters: Vec<ParameterInformation>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SignatureHelp {
    pub signatures: Vec<SignatureInformation>,
    pub active_signature: Option<u32>,
    pub active_parameter: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InlayHintKind {
    Type,
    Parameter,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlayHint {
    pub position: LineColumn,
    pub label: String,
    pub kind: Option<InlayHintKind>,
    pub padding_left: bool,
    pub padding_right: bool,
    pub tooltip: Option<String>,
}

/// 语义 token 的服务器图例（用于解释 token 类型/修饰符名字）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SemanticTokensLegend {
    pub token_types: Vec<String>,
    pub token_modifiers: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SemanticToken {
    pub range: TextRange,
    pub token_type: String,
    pub modifiers: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileEdit {
    pub path: PathBuf,
    pub edits: Vec<TextEdit>,
    /// The target document version used to calculate these ranges, if known.
    pub version: Option<i64>,
    /// The exact target text used to calculate these ranges, if available.
    pub expected_text: Option<String>,
    /// The provider explicitly based these ranges on the on-disk document.
    pub disk_base: bool,
    /// Logical-content fingerprint captured when these ranges were computed (e.g. search).
    pub base_fingerprint: Option<u128>,
}

impl FileEdit {
    pub fn new(path: impl Into<PathBuf>, edits: Vec<TextEdit>) -> Self {
        Self {
            path: path.into(),
            edits,
            version: None,
            expected_text: None,
            disk_base: false,
            base_fingerprint: None,
        }
    }
}

/// 跨文件工作区编辑（rename/code action 等）：按文件分组的有序文本编辑。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkspaceEdit {
    pub changes: Vec<FileEdit>,
}

impl WorkspaceEdit {
    pub fn is_empty(&self) -> bool {
        self.changes.iter().all(|change| change.edits.is_empty())
    }

    pub fn files(&self) -> impl Iterator<Item = &PathBuf> {
        self.changes.iter().map(|change| &change.path)
    }

    pub fn edits_for(&self, path: &Path) -> Vec<TextEdit> {
        self.changes
            .iter()
            .filter(|change| change.path == path)
            .flat_map(|change| change.edits.iter().cloned())
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hover {
    pub contents: String,
    pub range: Option<TextRange>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Location {
    pub path: PathBuf,
    pub range: TextRange,
}

/// 语法层大纲 / LSP 文档符号共用的符号分类。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OutlineKind {
    File,
    Module,
    Namespace,
    Package,
    Class,
    Struct,
    Enum,
    Interface,
    Function,
    Method,
    Field,
    Variable,
    Constant,
    Macro,
    Type,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocumentSymbol {
    pub name: String,
    pub detail: Option<String>,
    pub kind: OutlineKind,
    pub range: TextRange,
    pub selection_range: TextRange,
    pub children: Vec<DocumentSymbol>,
}

/// 工作区符号（`workspace/symbol`）：符号名 + 类型 + 文件位置，用于进入工程符号索引。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspaceSymbol {
    pub name: String,
    pub detail: Option<String>,
    pub kind: OutlineKind,
    pub location: Location,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextEdit {
    pub range: TextRange,
    pub new_text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeAction {
    pub title: String,
    pub kind: Option<String>,
    pub workspace_edit: Option<WorkspaceEdit>,
    pub disabled_reason: Option<String>,
    pub is_preferred: bool,
    /// Opaque JSON payload for host-side side effects (e.g. Grazi exception quick fix).
    pub data: Option<String>,
}

/// LSP `clientInfo` 身份：由产品/宿主提供，平台不硬编码产品名或版本。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageClientInfo {
    pub name: String,
    pub version: Option<String>,
}

impl LanguageClientInfo {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            version: None,
        }
    }

    pub fn with_version(mut self, version: impl Into<String>) -> Self {
        self.version = Some(version.into());
        self
    }
}

/// LSP 多根工作区文件夹（`workspaceFolders` / `workspace/didChangeWorkspaceFolders`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspaceFolder {
    pub path: PathBuf,
    pub name: String,
}

impl WorkspaceFolder {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| path.to_string_lossy().into_owned());
        Self { path, name }
    }

    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }
}

/// 全文同步使用平台文档的原始版本号。相同版本对应相同文本；关闭后重新打开才可重置版本号。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocumentSnapshot {
    pub path: PathBuf,
    pub language_id: String,
    pub version: i64,
    pub text: String,
}

impl DocumentSnapshot {
    pub fn new(
        path: impl Into<PathBuf>,
        language_id: impl Into<String>,
        version: i64,
        text: impl Into<String>,
    ) -> Self {
        Self {
            path: path.into(),
            language_id: language_id.into(),
            version,
            text: text.into(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextDocumentSyncKind {
    None,
    #[default]
    Full,
    Incremental,
}

/// 服务器 capability 协商结果；缺能力时上层自动降级（隐藏菜单/provider）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LanguageCapabilities {
    pub diagnostics: bool,
    pub pull_diagnostics: bool,
    pub completion: bool,
    pub completion_resolve: bool,
    pub hover: bool,
    pub definition: bool,
    pub references: bool,
    pub document_symbols: bool,
    pub workspace_symbols: bool,
    pub document_highlights: bool,
    pub formatting: bool,
    pub code_actions: bool,
    pub rename: bool,
    pub rename_prepare: bool,
    pub signature_help: bool,
    pub inlay_hints: bool,
    pub semantic_tokens: bool,
    pub workspace_folders: bool,
    pub sync_kind: TextDocumentSyncKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LanguageState {
    Starting,
    Running,
    Failed(String),
    Stopped,
}

/// 后台语言服务推给前台的异步事件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LanguageEvent {
    Diagnostics {
        path: PathBuf,
        version: Option<i64>,
        diagnostics: Vec<Diagnostic>,
    },
    StateChanged(LanguageState),
    Log(String),
    /// 服务端通过 `$/progress` 报告某进度项结束（例如 rust-analyzer 索引完成）。
    /// 前台应据此重新拉取诊断与派生编辑特性（内联提示/语义 token）。
    ProgressEnd {
        token: String,
    },
    /// 服务端请求刷新工作区诊断（`workspace/diagnostic/refresh`）。
    WorkspaceDiagnosticsRefresh,
}

/// 平台事件流的包装：产品层只需 `.next().await`，不直接依赖 `futures`。
pub struct LanguageEventStream {
    receiver: mpsc::UnboundedReceiver<LanguageEvent>,
}

impl LanguageEventStream {
    pub fn new(receiver: mpsc::UnboundedReceiver<LanguageEvent>) -> Self {
        Self { receiver }
    }

    pub async fn next(&mut self) -> Option<LanguageEvent> {
        use futures::StreamExt as _;
        self.receiver.next().await
    }
}

impl fmt::Debug for LanguageEventStream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LanguageEventStream")
            .finish_non_exhaustive()
    }
}

/// 平台语言服务接口：语义层（LSP/未来原生后端）的统一契约。
///
/// 实现必须是 `Send + Sync`，因为请求 Future 会被前台/后台任务持有；文档同步方法
/// 允许从主线程调用，实现内部用锁/通道把工作交给专用 IO 线程。
pub trait LanguageService: Send + Sync {
    fn capabilities(&self) -> LanguageCapabilities {
        LanguageCapabilities::default()
    }

    /// 打开真实文档（全文同步）。服务未就绪时实现可缓存并在就绪后补发。
    fn open_document(&self, document: DocumentSnapshot) {
        let _ = document;
    }

    fn change_document(&self, document: DocumentSnapshot) {
        let _ = document;
    }

    fn close_document(&self, path: &Path) {
        let _ = path;
    }

    /// 最近一次 `publishDiagnostics` 的本地快照（无结果为空）。
    fn diagnostic_snapshot(&self, path: &Path) -> Vec<Diagnostic> {
        let _ = path;
        Vec::new()
    }

    fn document_symbols(&self, path: &Path) -> LanguageFuture<Vec<DocumentSymbol>> {
        let _ = path;
        unsupported("document_symbols")
    }

    fn workspace_symbols(&self, query: &str) -> LanguageFuture<Vec<WorkspaceSymbol>> {
        let _ = query;
        unsupported("workspace_symbols")
    }

    fn hover(&self, path: &Path, position: LineColumn) -> LanguageFuture<Option<Hover>> {
        let _ = (path, position);
        unsupported("hover")
    }

    fn completion(
        &self,
        path: &Path,
        position: LineColumn,
        context: CompletionContext,
    ) -> LanguageFuture<Vec<CompletionItem>> {
        let _ = (path, position, context);
        unsupported("completion")
    }

    fn definition(&self, path: &Path, position: LineColumn) -> LanguageFuture<Vec<Location>> {
        let _ = (path, position);
        unsupported("definition")
    }

    fn references(
        &self,
        path: &Path,
        position: LineColumn,
        include_declaration: bool,
    ) -> LanguageFuture<Vec<Location>> {
        let _ = (path, position, include_declaration);
        unsupported("references")
    }

    fn formatting(&self, path: &Path) -> LanguageFuture<Vec<TextEdit>> {
        let _ = path;
        unsupported("formatting")
    }

    fn code_actions(&self, path: &Path, range: TextRange) -> LanguageFuture<Vec<CodeAction>> {
        let _ = (path, range);
        unsupported("code_actions")
    }

    /// Called by the editor host after a code action carrying `data` has been performed.
    fn apply_code_action_data(&self, data: &str) {
        let _ = data;
    }

    /// 语义 token 图例；`None` 表示服务不支持 semanticTokens 或未协商图例。
    fn semantic_tokens_legend(&self) -> Option<SemanticTokensLegend> {
        None
    }

    fn resolve_completion(&self, item: CompletionItem) -> LanguageFuture<CompletionItem> {
        let _ = item;
        unsupported("completion_resolve")
    }

    fn prepare_rename(
        &self,
        path: &Path,
        position: LineColumn,
    ) -> LanguageFuture<Option<TextRange>> {
        let _ = (path, position);
        unsupported("prepare_rename")
    }

    fn rename(
        &self,
        path: &Path,
        position: LineColumn,
        new_name: &str,
    ) -> LanguageFuture<WorkspaceEdit> {
        let _ = (path, position, new_name);
        unsupported("rename")
    }

    fn document_highlights(
        &self,
        path: &Path,
        position: LineColumn,
    ) -> LanguageFuture<Vec<DocumentHighlight>> {
        let _ = (path, position);
        unsupported("document_highlights")
    }

    fn signature_help(
        &self,
        path: &Path,
        position: LineColumn,
    ) -> LanguageFuture<Option<SignatureHelp>> {
        let _ = (path, position);
        unsupported("signature_help")
    }

    fn inlay_hints(&self, path: &Path, range: TextRange) -> LanguageFuture<Vec<InlayHint>> {
        let _ = (path, range);
        unsupported("inlay_hints")
    }

    fn semantic_tokens(&self, path: &Path) -> LanguageFuture<Vec<SemanticToken>> {
        let _ = path;
        unsupported("semantic_tokens")
    }

    fn pull_diagnostics(&self, path: &Path) -> LanguageFuture<Vec<Diagnostic>> {
        let _ = path;
        unsupported("pull_diagnostics")
    }

    /// 当前多根工作区文件夹。
    fn workspace_folders(&self) -> Vec<WorkspaceFolder> {
        Vec::new()
    }

    /// 更新多根工作区文件夹（运行中的实现应转发 `workspace/didChangeWorkspaceFolders`）。
    fn change_workspace_folders(&self, folders: &[WorkspaceFolder]) {
        let _ = folders;
    }
}

fn unsupported<T: Send + 'static>(feature: &'static str) -> LanguageFuture<T> {
    Box::pin(async move { Err(LanguageError::Unsupported { feature }) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_language_service_reports_unsupported_for_unimplemented_requests() {
        struct Empty;
        impl LanguageService for Empty {}

        let service = Empty;
        assert_eq!(service.capabilities(), LanguageCapabilities::default());
        assert!(service.diagnostic_snapshot(Path::new("a.rs")).is_empty());
        assert_eq!(
            futures::executor::block_on(service.hover(Path::new("a.rs"), LineColumn::new(0, 0))),
            Err(LanguageError::Unsupported { feature: "hover" })
        );
        assert_eq!(
            futures::executor::block_on(service.document_symbols(Path::new("a.rs"))),
            Err(LanguageError::Unsupported {
                feature: "document_symbols"
            })
        );
        assert_eq!(
            futures::executor::block_on(service.workspace_symbols("main")),
            Err(LanguageError::Unsupported {
                feature: "workspace_symbols"
            })
        );
        assert_eq!(
            futures::executor::block_on(
                service.signature_help(Path::new("a.rs"), LineColumn::new(0, 0))
            ),
            Err(LanguageError::Unsupported {
                feature: "signature_help"
            })
        );
        assert_eq!(
            futures::executor::block_on(service.rename(
                Path::new("a.rs"),
                LineColumn::new(0, 0),
                "new_name"
            )),
            Err(LanguageError::Unsupported { feature: "rename" })
        );
        assert_eq!(
            futures::executor::block_on(service.pull_diagnostics(Path::new("a.rs"))),
            Err(LanguageError::Unsupported {
                feature: "pull_diagnostics"
            })
        );
    }

    #[test]
    fn language_error_display_names_the_failed_capability_or_language() {
        let error = LanguageError::Unavailable {
            language: "rust".into(),
            reason: "alpha-lsp not found".into(),
        };
        let text = error.to_string();
        assert!(text.contains("rust"));
        assert!(text.contains("alpha-lsp not found"));
        assert!(
            LanguageError::Unsupported {
                feature: "formatting"
            }
            .to_string()
            .contains("formatting")
        );
    }

    #[test]
    fn document_snapshot_keeps_path_language_version_and_text() {
        let snapshot = DocumentSnapshot::new("src/main.rs", "rust", 3, "fn main() {}\n");
        assert_eq!(snapshot.path, PathBuf::from("src/main.rs"));
        assert_eq!(snapshot.language_id, "rust");
        assert_eq!(snapshot.version, 3);
        assert_eq!(snapshot.text, "fn main() {}\n");
    }
}
