//! 假实现（INF-P1.6）：语言服务、VCS、测试运行器、进程服务。
//!
//! 全部 `Send + Sync`、无真实子进程/网络/仓库副作用，配置与查询均走确定性内存状态。

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::execution::{
    ProcessConfig, ProcessError, ProcessEvent, ProcessEventStream, ProcessExitReason, ProcessOutput,
};
use crate::language::{
    CodeAction, CompletionContext, CompletionItem, Diagnostic, DocumentHighlight, DocumentSnapshot,
    DocumentSymbol, Hover, InlayHint, LanguageCapabilities, LanguageFuture, LanguageService,
    LineColumn, Location, SemanticToken, SemanticTokensLegend, SignatureHelp, TextEdit, TextRange,
    WorkspaceEdit, WorkspaceFolder, WorkspaceSymbol,
};
use crate::tasks::{CancelToken, ProgressReporter};
use crate::test_runner::{
    TestCase, TestEvent, TestEventSink, TestResult, TestRunError, TestRunSummary, TestRunner,
    TestRunnerCapabilities, TestStatus, TestSuite,
};
use crate::vcs::{
    CommitRequest, CommitResult, FileStatus, VcsAnnotationLine, VcsCapabilities, VcsChange,
    VcsChangeList, VcsError, VcsProvider, VcsRevision,
};

fn ready<T: Send + 'static>(value: T) -> LanguageFuture<T> {
    Box::pin(async move { Ok(value) })
}

#[derive(Clone, Default)]
struct FakeLanguageState {
    capabilities: LanguageCapabilities,
    diagnostics: BTreeMap<PathBuf, Vec<Diagnostic>>,
    completions: Vec<CompletionItem>,
    hover: Option<Hover>,
    document_symbols: Vec<DocumentSymbol>,
    workspace_symbols: Vec<WorkspaceSymbol>,
    definition: Vec<Location>,
    references: Vec<Location>,
    formatting: Vec<TextEdit>,
    code_actions: Vec<CodeAction>,
    highlights: Vec<DocumentHighlight>,
    signature_help: Option<SignatureHelp>,
    inlay_hints: Vec<InlayHint>,
    legend: Option<SemanticTokensLegend>,
    semantic_tokens: Vec<SemanticToken>,
    pull_diagnostics: Option<Vec<Diagnostic>>,
    rename_edit: WorkspaceEdit,
    open_documents: Vec<DocumentSnapshot>,
    changed_documents: Vec<DocumentSnapshot>,
    closed_paths: Vec<PathBuf>,
    workspace_folders: Vec<WorkspaceFolder>,
}

/// 可配置的假语言服务：验证文档同步、诊断/补全/hover/rename/semanticTokens 等契约。
#[derive(Clone, Default)]
pub struct FakeLanguageService {
    state: Arc<Mutex<FakeLanguageState>>,
}

impl FakeLanguageService {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_full_capabilities(self) -> Self {
        let capabilities = LanguageCapabilities {
            diagnostics: true,
            pull_diagnostics: true,
            completion: true,
            completion_resolve: true,
            hover: true,
            definition: true,
            references: true,
            document_symbols: true,
            workspace_symbols: true,
            document_highlights: true,
            formatting: true,
            code_actions: true,
            rename: true,
            rename_prepare: true,
            signature_help: true,
            inlay_hints: true,
            semantic_tokens: true,
            workspace_folders: true,
            sync_kind: crate::language::TextDocumentSyncKind::Incremental,
        };
        self.update(|state| state.capabilities = capabilities)
    }

    pub fn with_capabilities(self, capabilities: LanguageCapabilities) -> Self {
        self.update(|state| state.capabilities = capabilities)
    }

    pub fn with_diagnostic(self, path: impl Into<PathBuf>, diagnostic: Diagnostic) -> Self {
        let path = path.into();
        self.update(|state| state.diagnostics.entry(path).or_default().push(diagnostic))
    }

    pub fn with_completion(self, item: CompletionItem) -> Self {
        self.update(|state| state.completions.push(item))
    }

    pub fn with_hover(self, hover: Hover) -> Self {
        self.update(|state| state.hover = Some(hover))
    }

    pub fn with_document_symbols(self, symbols: Vec<DocumentSymbol>) -> Self {
        self.update(|state| state.document_symbols = symbols)
    }

    pub fn with_workspace_symbols(self, symbols: Vec<WorkspaceSymbol>) -> Self {
        self.update(|state| state.workspace_symbols = symbols)
    }

    pub fn with_definition(self, locations: Vec<Location>) -> Self {
        self.update(|state| state.definition = locations)
    }

    pub fn with_references(self, locations: Vec<Location>) -> Self {
        self.update(|state| state.references = locations)
    }

    pub fn with_formatting(self, edits: Vec<TextEdit>) -> Self {
        self.update(|state| state.formatting = edits)
    }

    pub fn with_code_actions(self, actions: Vec<CodeAction>) -> Self {
        self.update(|state| state.code_actions = actions)
    }

    pub fn with_highlights(self, highlights: Vec<DocumentHighlight>) -> Self {
        self.update(|state| state.highlights = highlights)
    }

    pub fn with_signature_help(self, help: SignatureHelp) -> Self {
        self.update(|state| state.signature_help = Some(help))
    }

    pub fn with_inlay_hints(self, hints: Vec<InlayHint>) -> Self {
        self.update(|state| state.inlay_hints = hints)
    }

    pub fn with_semantic_tokens(
        self,
        legend: SemanticTokensLegend,
        tokens: Vec<SemanticToken>,
    ) -> Self {
        self.update(|state| {
            state.legend = Some(legend);
            state.semantic_tokens = tokens;
        })
    }

    pub fn with_pull_diagnostics(self, diagnostics: Vec<Diagnostic>) -> Self {
        self.update(|state| state.pull_diagnostics = Some(diagnostics))
    }

    pub fn with_rename_edit(self, edit: WorkspaceEdit) -> Self {
        self.update(|state| state.rename_edit = edit)
    }

    pub fn with_workspace_folders(self, folders: Vec<WorkspaceFolder>) -> Self {
        self.update(|state| state.workspace_folders = folders)
    }

    pub fn opened_documents(&self) -> Vec<DocumentSnapshot> {
        self.read(|state| state.open_documents.clone())
    }

    pub fn changed_documents(&self) -> Vec<DocumentSnapshot> {
        self.read(|state| state.changed_documents.clone())
    }

    pub fn closed_paths(&self) -> Vec<PathBuf> {
        self.read(|state| state.closed_paths.clone())
    }

    pub fn capabilities_snapshot(&self) -> LanguageCapabilities {
        self.read(|state| state.capabilities)
    }

    fn update(self, update: impl FnOnce(&mut FakeLanguageState)) -> Self {
        update(
            &mut self
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner()),
        );
        self
    }

    fn read<T>(&self, read: impl FnOnce(&FakeLanguageState) -> T) -> T {
        read(
            &self
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner()),
        )
    }
}

impl LanguageService for FakeLanguageService {
    fn capabilities(&self) -> LanguageCapabilities {
        self.capabilities_snapshot()
    }

    fn open_document(&self, document: DocumentSnapshot) {
        self.state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .open_documents
            .push(document);
    }

    fn change_document(&self, document: DocumentSnapshot) {
        self.state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .changed_documents
            .push(document);
    }

    fn close_document(&self, path: &Path) {
        self.state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .closed_paths
            .push(path.to_path_buf());
    }

    fn diagnostic_snapshot(&self, path: &Path) -> Vec<Diagnostic> {
        self.read(|state| state.diagnostics.get(path).cloned().unwrap_or_default())
    }

    fn document_symbols(&self, _path: &Path) -> LanguageFuture<Vec<DocumentSymbol>> {
        ready(self.read(|state| state.document_symbols.clone()))
    }

    fn workspace_symbols(&self, query: &str) -> LanguageFuture<Vec<WorkspaceSymbol>> {
        let query = query.to_lowercase();
        let symbols = self.read(|state| {
            state
                .workspace_symbols
                .iter()
                .filter(|symbol| query.is_empty() || symbol.name.to_lowercase().contains(&query))
                .cloned()
                .collect()
        });
        ready(symbols)
    }

    fn hover(&self, _path: &Path, _position: LineColumn) -> LanguageFuture<Option<Hover>> {
        ready(self.read(|state| state.hover.clone()))
    }

    fn completion(
        &self,
        _path: &Path,
        _position: LineColumn,
        _context: CompletionContext,
    ) -> LanguageFuture<Vec<CompletionItem>> {
        ready(self.read(|state| state.completions.clone()))
    }

    fn definition(&self, _path: &Path, _position: LineColumn) -> LanguageFuture<Vec<Location>> {
        ready(self.read(|state| state.definition.clone()))
    }

    fn references(
        &self,
        _path: &Path,
        _position: LineColumn,
        _include_declaration: bool,
    ) -> LanguageFuture<Vec<Location>> {
        ready(self.read(|state| state.references.clone()))
    }

    fn formatting(&self, _path: &Path) -> LanguageFuture<Vec<TextEdit>> {
        ready(self.read(|state| state.formatting.clone()))
    }

    fn code_actions(&self, _path: &Path, _range: TextRange) -> LanguageFuture<Vec<CodeAction>> {
        ready(self.read(|state| state.code_actions.clone()))
    }

    fn semantic_tokens_legend(&self) -> Option<SemanticTokensLegend> {
        self.read(|state| state.legend.clone())
    }

    fn resolve_completion(&self, mut item: CompletionItem) -> LanguageFuture<CompletionItem> {
        if item.detail.is_none() {
            item.detail = Some("resolved by fake language service".to_string());
        }
        if item.documentation.is_none() {
            item.documentation = Some("resolved documentation".to_string());
        }
        ready(item)
    }

    fn prepare_rename(
        &self,
        _path: &Path,
        _position: LineColumn,
    ) -> LanguageFuture<Option<TextRange>> {
        let range = self
            .read(|state| state.rename_edit.clone())
            .changes
            .into_iter()
            .flat_map(|change| change.edits)
            .next()
            .map(|edit| edit.range);
        ready(range)
    }

    fn rename(
        &self,
        _path: &Path,
        _position: LineColumn,
        _new_name: &str,
    ) -> LanguageFuture<WorkspaceEdit> {
        ready(self.read(|state| state.rename_edit.clone()))
    }

    fn document_highlights(
        &self,
        _path: &Path,
        _position: LineColumn,
    ) -> LanguageFuture<Vec<DocumentHighlight>> {
        ready(self.read(|state| state.highlights.clone()))
    }

    fn signature_help(
        &self,
        _path: &Path,
        _position: LineColumn,
    ) -> LanguageFuture<Option<SignatureHelp>> {
        ready(self.read(|state| state.signature_help.clone()))
    }

    fn inlay_hints(&self, _path: &Path, _range: TextRange) -> LanguageFuture<Vec<InlayHint>> {
        ready(self.read(|state| state.inlay_hints.clone()))
    }

    fn semantic_tokens(&self, _path: &Path) -> LanguageFuture<Vec<SemanticToken>> {
        ready(self.read(|state| state.semantic_tokens.clone()))
    }

    fn pull_diagnostics(&self, path: &Path) -> LanguageFuture<Vec<Diagnostic>> {
        let configured = self.read(|state| state.pull_diagnostics.clone());
        let diagnostics = configured.unwrap_or_else(|| self.diagnostic_snapshot(path));
        ready(diagnostics)
    }

    fn workspace_folders(&self) -> Vec<WorkspaceFolder> {
        self.read(|state| state.workspace_folders.clone())
    }

    fn change_workspace_folders(&self, folders: &[WorkspaceFolder]) {
        self.state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .workspace_folders = folders.to_vec();
    }
}

struct FakeVcsState {
    id: &'static str,
    display_name: &'static str,
    branch: Option<String>,
    changes: Vec<VcsChange>,
    diffs: BTreeMap<PathBuf, String>,
    contents: BTreeMap<(PathBuf, String), String>,
    capabilities: VcsCapabilities,
    commit_result: Option<CommitResult>,
    history: Vec<VcsRevision>,
    annotations: Vec<VcsAnnotationLine>,
    operations: Vec<String>,
    fail_operations: bool,
}

/// 可配置的假 VCS：验证检测/状态/差异/提交/暂存/回滚/历史/注解与取消契约。
#[derive(Clone)]
pub struct FakeVcs {
    state: Arc<Mutex<FakeVcsState>>,
}

impl FakeVcs {
    pub fn new(id: &'static str, display_name: &'static str) -> Self {
        Self {
            state: Arc::new(Mutex::new(FakeVcsState {
                id,
                display_name,
                branch: Some("main".to_string()),
                changes: Vec::new(),
                diffs: BTreeMap::new(),
                contents: BTreeMap::new(),
                capabilities: VcsCapabilities::ALL,
                commit_result: None,
                history: Vec::new(),
                annotations: Vec::new(),
                operations: Vec::new(),
                fail_operations: false,
            })),
        }
    }

    pub fn with_branch(mut self, branch: Option<&str>) -> Self {
        self.state_mut().branch = branch.map(str::to_owned);
        self
    }

    pub fn with_change(mut self, path: impl Into<PathBuf>, status: FileStatus) -> Self {
        self.state_mut().changes.push(VcsChange::new(path, status));
        self
    }

    pub fn with_changes(mut self, changes: Vec<VcsChange>) -> Self {
        self.state_mut().changes = changes;
        self
    }

    pub fn with_diff(mut self, path: impl Into<PathBuf>, diff: impl Into<String>) -> Self {
        self.state_mut().diffs.insert(path.into(), diff.into());
        self
    }

    pub fn with_file_content(
        mut self,
        path: impl Into<PathBuf>,
        revision: impl Into<String>,
        content: impl Into<String>,
    ) -> Self {
        self.state_mut()
            .contents
            .insert((path.into(), revision.into()), content.into());
        self
    }

    pub fn with_capabilities(mut self, capabilities: VcsCapabilities) -> Self {
        self.state_mut().capabilities = capabilities;
        self
    }

    pub fn with_commit_result(mut self, result: CommitResult) -> Self {
        self.state_mut().commit_result = Some(result);
        self
    }

    pub fn with_history(mut self, history: Vec<VcsRevision>) -> Self {
        self.state_mut().history = history;
        self
    }

    pub fn with_annotations(mut self, annotations: Vec<VcsAnnotationLine>) -> Self {
        self.state_mut().annotations = annotations;
        self
    }

    /// 标记所有操作失败（保留诊断错误路径）。
    pub fn with_failures(mut self) -> Self {
        self.state_mut().fail_operations = true;
        self
    }

    pub fn operations(&self) -> Vec<String> {
        self.state().operations.clone()
    }

    pub fn staged_changes(&self) -> Vec<VcsChange> {
        self.state().changes.clone()
    }

    fn state(&self) -> std::sync::MutexGuard<'_, FakeVcsState> {
        self.state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    fn state_mut(&mut self) -> std::sync::MutexGuard<'_, FakeVcsState> {
        self.state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    fn check(&self, operation: &str, cancel: &CancelToken) -> Result<(), VcsError> {
        if cancel.is_cancelled() {
            return Err(VcsError::Cancelled);
        }
        let mut state = self.state();
        state.operations.push(operation.to_string());
        if state.fail_operations {
            return Err(VcsError::Failed(format!("{operation} 失败")));
        }
        Ok(())
    }
}

impl VcsProvider for FakeVcs {
    fn id(&self) -> &'static str {
        self.state().id
    }

    fn display_name(&self) -> &'static str {
        self.state().display_name
    }

    fn can_handle(&self, _root: &Path) -> bool {
        true
    }

    fn status(&self, root: &Path, cancel: &CancelToken) -> Result<VcsChangeList, VcsError> {
        self.check("status", cancel)?;
        let state = self.state();
        Ok(VcsChangeList {
            root: root.to_path_buf(),
            branch: state.branch.clone(),
            changes: state.changes.clone(),
        })
    }

    fn diff(&self, _root: &Path, path: &Path, cancel: &CancelToken) -> Result<String, VcsError> {
        self.check("diff", cancel)?;
        Ok(self.state().diffs.get(path).cloned().unwrap_or_default())
    }

    fn file_content(
        &self,
        _root: &Path,
        path: &Path,
        revision: &str,
        cancel: &CancelToken,
    ) -> Result<String, VcsError> {
        self.check("file_content", cancel)?;
        self.state()
            .contents
            .get(&(path.to_path_buf(), revision.to_string()))
            .cloned()
            .ok_or_else(|| VcsError::Unsupported("fake revision content missing".to_string()))
    }

    fn capabilities(&self) -> VcsCapabilities {
        self.state().capabilities
    }

    fn stage(&self, _root: &Path, paths: &[PathBuf], cancel: &CancelToken) -> Result<(), VcsError> {
        let label = paths
            .iter()
            .map(|path| path.display().to_string())
            .collect::<Vec<_>>()
            .join(",");
        self.check(&format!("stage:{label}"), cancel)
    }

    fn unstage(
        &self,
        _root: &Path,
        paths: &[PathBuf],
        cancel: &CancelToken,
    ) -> Result<(), VcsError> {
        let label = paths
            .iter()
            .map(|path| path.display().to_string())
            .collect::<Vec<_>>()
            .join(",");
        self.check(&format!("unstage:{label}"), cancel)
    }

    fn commit(
        &self,
        _root: &Path,
        request: &CommitRequest,
        cancel: &CancelToken,
    ) -> Result<CommitResult, VcsError> {
        self.check(
            &format!("commit:{}:amend={}", request.message, request.amend),
            cancel,
        )?;
        Ok(self.state().commit_result.clone().unwrap_or(CommitResult {
            revision: "fake-revision".to_string(),
            summary: request.message.clone(),
        }))
    }

    fn push(&self, _root: &Path, cancel: &CancelToken) -> Result<String, VcsError> {
        self.check("push", cancel)?;
        Ok("origin/main".to_string())
    }

    fn rollback(
        &self,
        _root: &Path,
        paths: &[PathBuf],
        cancel: &CancelToken,
    ) -> Result<(), VcsError> {
        let label = paths
            .iter()
            .map(|path| path.display().to_string())
            .collect::<Vec<_>>()
            .join(",");
        self.check(&format!("rollback:{label}"), cancel)?;
        let mut state = self.state();
        state
            .changes
            .retain(|change| !paths.iter().any(|path| path == &change.path));
        Ok(())
    }

    fn history(
        &self,
        _root: &Path,
        _path: Option<&Path>,
        _limit: usize,
        cancel: &CancelToken,
    ) -> Result<Vec<VcsRevision>, VcsError> {
        self.check("history", cancel)?;
        Ok(self.state().history.clone())
    }

    fn annotate(
        &self,
        _root: &Path,
        _path: &Path,
        cancel: &CancelToken,
    ) -> Result<Vec<VcsAnnotationLine>, VcsError> {
        self.check("annotate", cancel)?;
        Ok(self.state().annotations.clone())
    }
}

/// 可配置的假测试运行器：确定发现套件、结果与事件序列。
#[derive(Clone)]
pub struct FakeTestRunner {
    id: &'static str,
    display_name: &'static str,
    suites: Vec<TestSuite>,
    statuses: BTreeMap<String, TestStatus>,
    capabilities: TestRunnerCapabilities,
    discover_error: Option<String>,
}

impl FakeTestRunner {
    pub fn new(id: &'static str, display_name: &'static str, suites: Vec<TestSuite>) -> Self {
        Self {
            id,
            display_name,
            suites,
            statuses: BTreeMap::new(),
            capabilities: TestRunnerCapabilities {
                parallel: false,
                filtering: false,
                tree_suites: true,
                cancellation: true,
            },
            discover_error: None,
        }
    }

    pub fn with_capabilities(mut self, capabilities: TestRunnerCapabilities) -> Self {
        self.capabilities = capabilities;
        self
    }

    pub fn with_case_status(mut self, case_id: impl Into<String>, status: TestStatus) -> Self {
        self.statuses.insert(case_id.into(), status);
        self
    }

    pub fn with_discover_error(mut self, message: impl Into<String>) -> Self {
        self.discover_error = Some(message.into());
        self
    }
}

impl TestRunner for FakeTestRunner {
    fn id(&self) -> &'static str {
        self.id
    }

    fn display_name(&self) -> &'static str {
        self.display_name
    }

    fn capabilities(&self) -> TestRunnerCapabilities {
        self.capabilities
    }

    fn discover(
        &self,
        _project_root: &Path,
        cancel: &CancelToken,
    ) -> Result<Vec<TestSuite>, TestRunError> {
        if cancel.is_cancelled() {
            return Err(TestRunError::Cancelled);
        }
        if let Some(message) = &self.discover_error {
            return Err(TestRunError::Failed(message.clone()));
        }
        Ok(self.suites.clone())
    }

    fn run(
        &self,
        _project_root: &Path,
        suite: &TestSuite,
        cancel: &CancelToken,
        progress: &ProgressReporter,
        emit: &TestEventSink,
    ) -> Result<TestRunSummary, TestRunError> {
        if cancel.is_cancelled() {
            return Err(TestRunError::Cancelled);
        }
        let mut summary = TestRunSummary::default();
        let mut total = 0usize;
        fn collect_cases<'a>(suite: &'a TestSuite, out: &mut Vec<&'a TestCase>) {
            out.extend(suite.cases.iter());
            for child in &suite.suites {
                collect_cases(child, out);
            }
        }
        let mut cases = Vec::new();
        collect_cases(suite, &mut cases);
        total += cases.len();

        emit(TestEvent::SuiteStarted {
            suite_id: suite.id.clone(),
        });
        for (index, case) in cases.iter().enumerate() {
            if cancel.is_cancelled() {
                return Err(TestRunError::Cancelled);
            }
            emit(TestEvent::CaseStarted {
                case_id: case.id.clone(),
            });
            let status = self
                .statuses
                .get(&case.id)
                .cloned()
                .unwrap_or(TestStatus::Passed);
            summary.record(&status);
            let result = TestResult {
                case_id: case.id.clone(),
                status,
                duration_ms: 1,
                output: format!("fake:{}", case.name),
            };
            emit(TestEvent::CaseFinished(result));
            progress.set_stage(format!("{} ({}/{})", suite.name, index + 1, total));
            progress.set_progress((index + 1) as u64, Some(total as u64));
        }
        emit(TestEvent::SuiteFinished {
            suite_id: suite.id.clone(),
        });
        Ok(summary)
    }
}

struct FakeProcessState {
    outputs: VecDeque<Result<ProcessOutput, ProcessError>>,
    events: VecDeque<Vec<ProcessEvent>>,
    calls: Vec<ProcessConfig>,
    next_pid: u32,
}

/// 假进程服务：按脚本返回 `ProcessOutput` / 事件序列，记录每次调用且不启动子进程。
#[derive(Clone)]
pub struct FakeProcessService {
    state: Arc<Mutex<FakeProcessState>>,
}

impl Default for FakeProcessService {
    fn default() -> Self {
        Self::new()
    }
}

impl FakeProcessService {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(FakeProcessState {
                outputs: VecDeque::new(),
                events: VecDeque::new(),
                calls: Vec::new(),
                next_pid: 4000,
            })),
        }
    }

    pub fn with_output(
        self,
        code: Option<i32>,
        stdout: impl Into<String>,
        stderr: impl Into<String>,
    ) -> Self {
        self.state_mut().outputs.push_back(Ok(ProcessOutput {
            code,
            reason: ProcessExitReason::Exited,
            stdout: stdout.into(),
            stderr: stderr.into(),
        }));
        self
    }

    pub fn with_error(self, error: ProcessError) -> Self {
        self.state_mut().outputs.push_back(Err(error));
        self
    }

    pub fn with_events(self, events: impl IntoIterator<Item = ProcessEvent>) -> Self {
        self.state_mut()
            .events
            .push_back(events.into_iter().collect());
        self
    }

    pub fn calls(&self) -> Vec<ProcessConfig> {
        self.state().calls.clone()
    }

    pub fn run_capture(
        &self,
        config: &ProcessConfig,
        cancel: &CancelToken,
    ) -> Result<ProcessOutput, ProcessError> {
        let mut state = self.state_mut();
        state.calls.push(config.clone());
        if cancel.is_cancelled() {
            return Err(ProcessError::Cancelled);
        }
        state.outputs.pop_front().unwrap_or(Ok(ProcessOutput {
            code: Some(0),
            reason: ProcessExitReason::Exited,
            stdout: String::new(),
            stderr: String::new(),
        }))
    }

    pub fn spawn(
        &self,
        config: &ProcessConfig,
        cancel: &CancelToken,
    ) -> Result<(FakeProcess, ProcessEventStream), ProcessError> {
        let mut state = self.state_mut();
        state.calls.push(config.clone());
        if cancel.is_cancelled() {
            return Err(ProcessError::Cancelled);
        }
        let events = state.events.pop_front().unwrap_or_else(|| {
            vec![ProcessEvent::Exited {
                code: Some(0),
                reason: ProcessExitReason::Exited,
            }]
        });
        state.next_pid += 1;
        let pid = state.next_pid;
        drop(state);
        Ok((
            FakeProcess::new(pid),
            ProcessEventStream::from_events(events),
        ))
    }

    fn state(&self) -> std::sync::MutexGuard<'_, FakeProcessState> {
        self.state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    fn state_mut(&self) -> std::sync::MutexGuard<'_, FakeProcessState> {
        self.state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }
}

/// 假进程句柄：记录 stop/kill 调用，无真实进程树。
pub struct FakeProcess {
    pid: u32,
    stopped: bool,
    kills: Arc<AtomicU64>,
}

impl FakeProcess {
    pub fn new(pid: u32) -> Self {
        Self {
            pid,
            stopped: false,
            kills: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    pub fn stop(&mut self) {
        self.stopped = true;
    }

    pub fn kill(&mut self) {
        self.stopped = true;
        self.kills.fetch_add(1, Ordering::Relaxed);
    }

    pub fn is_stopped(&self) -> bool {
        self.stopped
    }

    pub fn kill_count(&self) -> u64 {
        self.kills.load(Ordering::Relaxed)
    }
}
