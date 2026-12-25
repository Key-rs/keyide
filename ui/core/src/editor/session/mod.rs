//! 编辑器标签会话：打开多个真实文件，每个标签一份平台 `Document` + GPUI `EditorState`。
//!
//! `EditorPanel` 只负责画；文档读写、脏标记同步、切换/关闭/保存都在这里。每个标签的
//! `EditorState` 常驻（切换标签不丢内容/光标/撤销栈）；`InputEvent::Change` 在前台同步文本到
//! `Document`，内容变化时 `cx.notify()` 让标签条重画脏点。

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use std::ops::Range;

use gpui_kit::component::input::{
    EditorState, GutterDecoration, GutterDecorationCollection, InputEvent, InputState,
    RangeDecoration, RangeDecorationCollection, RangeDecorationStyle, Rope,
};
use gpui_kit::{
    App, AppContext as _, Context, Entity, Global, Hsla, Subscription, Task, WeakEntity, Window,
};
use keyide_platform::application::Project;
use keyide_platform::document::{
    DocumentEvent, DocumentEventKind, DocumentHandle, DocumentService, SavePolicy,
};
use keyide_platform::index::IndexEvent;
use keyide_platform::language::analysis_exclusions::AnalysisExclusions;
use keyide_platform::language::inspections::{self, InspectionProfile};
use keyide_platform::language::{
    Diagnostic as PlatformDiagnostic, DocumentHighlightKind, DocumentSnapshot, LanguageDescriptor,
    LanguageError, LanguageService, LineColumn, PsiService, SignatureHelp, SyntaxSnapshot,
    TextEdit, TextRange, WorkspaceEdit, byte_offset_to_line_column, line_column_to_byte_offset,
};
use keyide_platform::settings::SettingsSubscription;
use keyide_platform::tasks::CancelToken;
use keyide_platform::vfs::VfsService;

use keyide_platform::language::router::{
    self, FeatureSource, LanguageFeature, LanguageFeatureRouter,
};
use keyide_platform::notifications::LANGUAGE_GROUP;

/// 编辑输入到 LSP didChange 的节流窗口（实际同步进一步由 LSP 端协商的 full/incremental 决定）。
const LANGUAGE_SYNC_DEBOUNCE: Duration = Duration::from_millis(120);
/// 光标/编辑变化后拉取文档高亮的防抖窗口。
const DOCUMENT_HIGHLIGHT_DEBOUNCE: Duration = Duration::from_millis(60);
/// 编辑变化后拉取参数信息的防抖窗口。
const SIGNATURE_HELP_DEBOUNCE: Duration = Duration::from_millis(90);

/// 参数信息弹层状态（当前激活标签的签名帮助）。
/// 按应用注册表解析路径语言描述符（通用层不内置语言/生态映射）。
fn descriptor_for_path(cx: &App, path: &Path) -> Option<LanguageDescriptor> {
    let application = crate::host::host_application(cx)?;
    let registry = application
        .services()
        .get::<keyide_platform::language::LanguageRegistry>()
        .map(|registry| (*registry).clone())
        .unwrap_or_default();
    let file_types = application
        .services()
        .get::<keyide_platform::file_types::FileTypeRegistry>()
        .map(|registry| (*registry).clone())
        .unwrap_or_default();
    registry.descriptor_for_path_with_file_types(path, &file_types)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignatureHelpView {
    pub tab_id: u64,
    pub path: PathBuf,
    pub help: SignatureHelp,
}

/// 重命名弹层的渲染快照（输入框实体 + 状态文案）。
#[derive(Clone)]
pub struct RenamePromptView {
    pub original_name: String,
    pub input: Entity<InputState>,
    pub pending: bool,
    pub error: Option<String>,
    /// 当前重命名后端来源（LSP 优先 / PSI 回退），供测试与诊断展示。
    #[allow(dead_code)]
    pub source: FeatureSource,
}

struct RenamePrompt {
    tab_id: u64,
    path: PathBuf,
    position: LineColumn,
    original_name: String,
    router: LanguageFeatureRouter,
    source: FeatureSource,
    document_version: u64,
    input: Entity<InputState>,
    pending: bool,
    error: Option<String>,
    _subscription: Subscription,
    _task: Option<Task<()>>,
}

pub struct EditorTab {
    id: u64,
    path: PathBuf,
    name: String,
    document: DocumentHandle,
    editor: Entity<EditorState>,
    /// 语言描述符 id（LSP `languageId`）；无语言映射时为 `None`。
    language_id: Option<String>,
    syntax_language: Option<String>,
    language_service: Option<Arc<dyn LanguageService>>,
    /// 平台语法快照：后台解析完成后按文档版本写回，高亮器动态读取，Structure 面板读取。
    syntax: Rc<RefCell<SyntaxSnapshot>>,
    /// 后台语法解析任务；新编辑到来时替换并取消旧任务。
    syntax_task: Option<Task<()>>,
    /// 节流后的 LSP 文档同步任务。
    language_sync_task: Option<Task<()>>,
    /// pull diagnostics 请求任务（服务器声明 diagnosticProvider 时使用）。
    pull_diagnostics_task: Option<Task<()>>,
    /// 文档高亮（documentHighlight）装饰集合与请求任务。
    highlight_collection: Option<RangeDecorationCollection>,
    highlight_task: Option<Task<()>>,
    highlight_generation: u64,
    /// LSP 诊断快照（由 LanguageRuntime/拉取诊断写入）。
    lsp_diagnostics: Vec<PlatformDiagnostic>,
    /// PSI 语法诊断快照（后台解析即时写入）。
    psi_diagnostics: Vec<PlatformDiagnostic>,
    /// 合并去重后的诊断（LSP 优先，PSI 语法诊断保留独立条目），供编辑器与 Problems 面板消费。
    merged_diagnostics: Vec<PlatformDiagnostic>,
    /// 编辑器 gutter 断点标记集合（P6.3）；drop 前必须 `dispose`/`clear`，否则标记残留。
    gutter_marks: Option<GutterDecorationCollection>,
    /// 标签固定态（IDEA-SHELL-08）：固定标签显示 pin 指示并拒绝被预览替换。
    pinned: bool,
    /// 标签预览态（IDEA-SHELL-08）：预览标签显示斜体标题与预览标记。
    preview: bool,
    _subscription: Subscription,
    /// 编辑器状态变化（光标移动/滚动）时通知会话观察者，状态栏行:列等实时刷新。
    _cursor_subscription: Subscription,
}

impl EditorTab {
    pub fn document(&self) -> std::cell::Ref<'_, keyide_platform::document::Document> {
        self.document.borrow()
    }

    pub fn editor(&self) -> &Entity<EditorState> {
        &self.editor
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn is_dirty(&self) -> bool {
        self.document.borrow().is_dirty()
    }

    pub fn text(&self) -> String {
        self.document.borrow().text().to_owned()
    }

    pub fn syntax_snapshot(&self) -> SyntaxSnapshot {
        self.syntax.borrow().clone()
    }
}

/// 把中性 `DocumentHighlight` 范围换算为编辑器装饰：Read 用 `row_selected_bg` 填充，
/// Write 再叠加 `row_selected_border` 描边；越界/空范围跳过。
pub fn document_highlight_decorations(
    text: &str,
    highlights: &[keyide_platform::language::DocumentHighlight],
    fill: Hsla,
    frame: Hsla,
) -> Vec<RangeDecoration> {
    let mut decorations = Vec::new();
    for highlight in highlights {
        let start = line_column_to_byte_offset(text, highlight.range.start);
        let end = line_column_to_byte_offset(text, highlight.range.end);
        if start >= end || end > text.len() {
            continue;
        }
        let range = start..end;
        decorations.push(
            RangeDecoration::new(range.clone())
                .with_style(RangeDecorationStyle::Fill)
                .with_color(fill),
        );
        if highlight.kind == DocumentHighlightKind::Write {
            decorations.push(
                RangeDecoration::new(range)
                    .with_style(RangeDecorationStyle::Frame)
                    .with_color(frame),
            );
        }
    }
    decorations
}

/// 光标所在标识符的 UTF-8 字节范围；光标在标识符边界时向所在词内取词。
fn identifier_range_at(text: &str, offset: usize) -> Option<Range<usize>> {
    if text.is_empty() {
        return None;
    }
    let is_ident = |ch: char| ch.is_alphanumeric() || ch == '_';
    let mut offset = offset.min(text.len());
    while offset > 0 && !text.is_char_boundary(offset) {
        offset -= 1;
    }
    let mut start = offset;
    while start > 0 {
        let (prev_index, prev_char) = text[..start].char_indices().next_back()?;
        if is_ident(prev_char) {
            start = prev_index;
        } else {
            break;
        }
    }
    let mut end = offset;
    while end < text.len() {
        let ch = text[end..].chars().next()?;
        if is_ident(ch) {
            end += ch.len_utf8();
        } else {
            break;
        }
    }
    if start == end {
        // 光标落在两个词之间的标点处：优先向右侧词取一个字符范围。
        let ch = text[offset..].chars().next()?;
        if is_ident(ch) {
            return Some(offset..offset + ch.len_utf8());
        }
        return None;
    }
    Some(start..end)
}

/// 把 1 基行号换算成该行内容的 UTF-8 字节范围；空行/文末空行返回边界范围。
fn line_byte_range(text: &str, line: u32) -> Option<Range<usize>> {
    if line == 0 {
        return None;
    }
    let target = line as usize;
    if text.is_empty() {
        return (target == 1).then_some(0..0);
    }
    let mut offset = 0usize;
    let mut current = 1usize;
    for segment in text.split_inclusive('\n') {
        if current == target {
            let end = offset + segment.strip_suffix('\n').map_or(segment.len(), str::len);
            return Some(offset..end.max(offset));
        }
        offset += segment.len();
        current += 1;
    }
    if target == current && text.ends_with('\n') {
        Some(text.len()..text.len())
    } else {
        None
    }
}

/// 语言 provider 安装钩子（由语言包在装配阶段注入；缺失时显式 no-op）。
pub type LanguageProviderInstaller = fn(
    &Entity<EditorState>,
    &Path,
    Option<&str>,
    Arc<dyn LanguageService>,
    Option<PsiService>,
    WeakEntity<EditorSession>,
    &mut App,
);
/// 无 LSP 时的 PSI 定义提供者安装钩子。
pub type PsiDefinitionInstaller = fn(&Entity<EditorState>, &Path, &str, PsiService, &mut App);

struct LanguageProviderHooks {
    install: LanguageProviderInstaller,
    install_psi_definition: PsiDefinitionInstaller,
}

struct LanguageProviderHookState(Option<LanguageProviderHooks>);

impl Global for LanguageProviderHookState {}

/// 安装语言 provider 钩子（语言包装配阶段调用；覆盖已有实现）。
pub fn install_language_provider_hooks(
    cx: &mut App,
    install: LanguageProviderInstaller,
    install_psi_definition: PsiDefinitionInstaller,
) {
    cx.set_global(LanguageProviderHookState(Some(LanguageProviderHooks {
        install,
        install_psi_definition,
    })));
}

/// 编辑器宿主：工程/语言运行时/通知/日志注入点（组合根实现；缺失时显式中性降级）。
pub trait EditorHost: 'static {
    fn initial_project(&self, cx: &App) -> Option<Project>;
    fn activate_language(&self, cx: &mut App, language_id: &str);
    fn ensure_language_service(
        &self,
        window: &mut Window,
        cx: &mut App,
        descriptor: &LanguageDescriptor,
    ) -> Result<Option<Arc<dyn LanguageService>>, String>;
    #[allow(clippy::too_many_arguments)]
    fn install_language_providers(
        &self,
        editor: &Entity<EditorState>,
        path: &Path,
        language_id: Option<&str>,
        service: Arc<dyn LanguageService>,
        psi: Option<PsiService>,
        session: WeakEntity<EditorSession>,
        cx: &mut App,
    );
    fn install_psi_definition(
        &self,
        editor: &Entity<EditorState>,
        path: &Path,
        language_id: &str,
        psi: PsiService,
        cx: &mut App,
    );
    fn notify_warning(
        &self,
        window: &mut Window,
        cx: &mut App,
        group: &str,
        message: &str,
        dedupe_key: Option<&str>,
    );
    fn log_warn(&self, message: &str, fields: &[(&str, &str)]);
    fn log_error(&self, message: &str);
}

struct EditorHostState(Option<Rc<dyn EditorHost>>);

impl Global for EditorHostState {}

/// 安装编辑器宿主（组合根 bootstrap 阶段调用；覆盖已有实现）。
pub fn install_editor_host(cx: &mut App, host: Rc<dyn EditorHost>) {
    cx.set_global(EditorHostState(Some(host)));
}

/// 当前编辑器宿主；未安装时返回中性默认实现。
pub fn editor_host(cx: &App) -> Rc<dyn EditorHost> {
    cx.try_global::<EditorHostState>()
        .and_then(|state| state.0.clone())
        .unwrap_or_else(|| Rc::new(DefaultEditorHost))
}

struct DefaultEditorHost;

impl EditorHost for DefaultEditorHost {
    fn initial_project(&self, cx: &App) -> Option<Project> {
        crate::host::host_project(cx)
    }

    fn activate_language(&self, cx: &mut App, language_id: &str) {
        crate::runtime::extension_host::activate_for_language(cx, language_id);
    }

    fn ensure_language_service(
        &self,
        window: &mut Window,
        cx: &mut App,
        descriptor: &LanguageDescriptor,
    ) -> Result<Option<Arc<dyn LanguageService>>, String> {
        let Some(runtime) =
            crate::runtime::workspace::runtime_for_handle(window.window_handle(), cx)
        else {
            return Ok(None);
        };
        let language = runtime.read(cx).session.language().clone();
        language.update(cx, |runtime, cx| runtime.ensure_server(descriptor, cx))
    }

    fn install_language_providers(
        &self,
        editor: &Entity<EditorState>,
        path: &Path,
        language_id: Option<&str>,
        service: Arc<dyn LanguageService>,
        psi: Option<PsiService>,
        session: WeakEntity<EditorSession>,
        cx: &mut App,
    ) {
        if let Some(hooks) = cx
            .try_global::<LanguageProviderHookState>()
            .and_then(|state| {
                state
                    .0
                    .as_ref()
                    .map(|hooks| (hooks.install, hooks.install_psi_definition))
            })
        {
            (hooks.0)(editor, path, language_id, service, psi, session, cx);
        }
    }

    fn install_psi_definition(
        &self,
        editor: &Entity<EditorState>,
        path: &Path,
        language_id: &str,
        psi: PsiService,
        cx: &mut App,
    ) {
        if let Some(hooks) = cx
            .try_global::<LanguageProviderHookState>()
            .and_then(|state| state.0.as_ref().map(|hooks| hooks.install_psi_definition))
        {
            hooks(editor, path, language_id, psi, cx);
        }
    }

    fn notify_warning(
        &self,
        window: &mut Window,
        cx: &mut App,
        group: &str,
        message: &str,
        dedupe_key: Option<&str>,
    ) {
        if let Some(key) = dedupe_key {
            crate::notifications::warning_with_dedupe(window, cx, group, key, message.to_string());
        } else {
            crate::notifications::warning(window, cx, group, message.to_string());
        }
    }

    fn log_warn(&self, message: &str, fields: &[(&str, &str)]) {
        if fields.is_empty() {
            keyide_platform::debug_log::warn(message.to_string());
        } else {
            keyide_platform::debug_log::warn_with_fields(
                message.to_string(),
                fields
                    .iter()
                    .map(|(key, value)| ((*key).to_string(), (*value).to_string())),
            );
        }
    }

    fn log_error(&self, message: &str) {
        keyide_platform::debug_log::error(message.to_string());
    }
}

pub struct EditorSession {
    host: Rc<dyn EditorHost>,
    project: Option<Project>,
    syntax_registry: keyide_platform::language::SyntaxRegistry,
    psi: Option<keyide_platform::language::PsiService>,
    inspection_profile: InspectionProfile,
    analysis_exclusions: std::sync::Arc<AnalysisExclusions>,
    inspection_subscription: Option<SettingsSubscription>,
    analysis_index_task: Option<Task<()>>,
    next_id: u64,
    tabs: Vec<EditorTab>,
    active: Option<usize>,
    recent_files: Vec<PathBuf>,
    restoring_session: bool,
    documents: Option<DocumentService>,
    signature_help: Option<SignatureHelpView>,
    signature_task: Option<Task<()>>,
    signature_generation: u64,
    rename: Option<RenamePrompt>,
    rename_prepare_task: Option<Task<()>>,
    _document_events_task: Option<Task<()>>,
}

impl EditorSession {
    /// 编辑器会话：使用组合根安装的初始工程（无宿主时中性空工程降级）。
    pub fn new(cx: &mut Context<Self>) -> Self {
        let host = editor_host(cx);
        let project = host.initial_project(cx);
        Self::with_host_project(host, project, cx)
    }

    /// 显式绑定工程创建会话（每窗口独立工作区运行时使用，避免“当前工程”镜像）。
    pub fn new_with_project(project: &Project, cx: &mut Context<Self>) -> Self {
        let host = editor_host(cx);
        Self::with_host_project(host, Some(project.clone()), cx)
    }

    fn with_host_project(
        host: Rc<dyn EditorHost>,
        project: Option<Project>,
        cx: &mut Context<Self>,
    ) -> Self {
        let documents = project.as_ref().map(|project| project.documents().clone());
        let syntax_registry = project
            .as_ref()
            .map(|project| project.application().syntax_registry())
            .unwrap_or_default();
        let psi = project.as_ref().map(|project| project.psi());
        let mut session = Self {
            host,
            project,
            syntax_registry,
            psi,
            inspection_profile: InspectionProfile::default(),
            analysis_exclusions: std::sync::Arc::default(),
            inspection_subscription: None,
            analysis_index_task: None,
            next_id: 0,
            tabs: Vec::new(),
            active: None,
            recent_files: Vec::new(),
            restoring_session: false,
            documents,
            signature_help: None,
            signature_task: None,
            signature_generation: 0,
            rename: None,
            rename_prepare_task: None,
            _document_events_task: None,
        };
        session.ensure_document_events(cx);
        session.bind_analysis_settings(cx);
        session
    }

    /// 诊断/测试查询：当前绑定的 PSI 服务句柄。
    pub fn psi_service(&self) -> Option<&keyide_platform::language::PsiService> {
        self.psi.as_ref()
    }

    fn project(&self, cx: &App) -> Option<Project> {
        self.project
            .clone()
            .or_else(|| self.host.initial_project(cx))
    }

    /// 窗口内切换工程时改绑新工程的 DocumentService 并重订阅文档事件。
    pub fn rebind_project(&mut self, project: &Project, cx: &mut Context<Self>) {
        self.project = Some(project.clone());
        self.documents = Some(project.documents().clone());
        self.syntax_registry = project.application().syntax_registry();
        self.psi = Some(project.psi());
        self._document_events_task = None;
        self.ensure_document_events(cx);
        self.bind_analysis_settings(cx);
    }

    fn bind_analysis_settings(&mut self, cx: &mut Context<Self>) {
        let Some(project) = self.project.as_ref() else {
            return;
        };
        let service = project.settings_service();
        self.inspection_profile = inspections::active_profile(service);
        let index = project.index();
        self.analysis_exclusions = index.analysis_exclusions();
        let mut index_events = index.event_stream();
        self.analysis_index_task = Some(cx.spawn(async move |weak, cx| {
            while let Some(event) = index_events.next().await {
                if !matches!(event, IndexEvent::Invalidated { full: true, .. }) {
                    continue;
                }
                if weak
                    .update(cx, |session, cx| {
                        let Some(project) = &session.project else {
                            return;
                        };
                        let next = project.index().analysis_exclusions();
                        if !std::sync::Arc::ptr_eq(&session.analysis_exclusions, &next) {
                            session.analysis_exclusions = next;
                            session.refresh_open_diagnostics(cx);
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        }));
        let id = project.id();
        let weak = cx.weak_entity();
        let asynchronous = cx.to_async();
        let foreground = cx.foreground_executor().clone();
        let queued = Rc::new(Cell::new(false));
        self.inspection_subscription = Some(service.subscribe(move |event| {
            if !inspections::affects_inspection_rules(&event.key) || queued.replace(true) {
                return;
            }
            let (weak, mut asynchronous, queued) =
                (weak.clone(), asynchronous.clone(), Rc::clone(&queued));
            foreground
                .spawn(async move {
                    queued.set(false);
                    let _ = weak.update(&mut asynchronous, |session, cx| {
                        // Project stores share the application change bus. Read the bound
                        // store rather than installing another project's event payload.
                        let Some(project) = session.project.as_ref().filter(|p| p.id() == id)
                        else {
                            return;
                        };
                        let profile = inspections::active_profile(project.settings_service());
                        if session.inspection_profile != profile {
                            session.inspection_profile = profile;
                            session.refresh_open_diagnostics(cx);
                        }
                    });
                })
                .detach();
        }));
    }

    /// 当前编辑器绑定的 VFS（优先共享 DocumentService 的 VFS）。
    pub fn vfs(&self, cx: &App) -> Option<VfsService> {
        self.documents
            .as_ref()
            .map(|documents| documents.vfs().clone())
            .or_else(|| self.project(cx).map(|project| project.vfs().clone()))
    }

    /// 订阅 DocumentService 异步事件流：编辑器只把文本写入 Document，语法/LSP 由事件驱动。
    fn ensure_document_events(&mut self, cx: &mut Context<Self>) {
        if self._document_events_task.is_some() {
            return;
        }
        let Some(documents) = self.documents.clone() else {
            return;
        };
        let mut events = documents.event_stream();
        self._document_events_task = Some(cx.spawn(async move |weak, cx| {
            while let Some(event) = events.next().await {
                if weak
                    .update(cx, |session, cx| session.on_document_event(event, cx))
                    .is_err()
                {
                    break;
                }
            }
        }));
    }

    fn on_document_event(&mut self, event: DocumentEvent, cx: &mut Context<Self>) {
        if !matches!(
            event.kind,
            DocumentEventKind::Changed | DocumentEventKind::Reloaded
        ) {
            return;
        }
        let Some(index) = self.tabs.iter().position(|tab| tab.path == event.path) else {
            return;
        };
        self.schedule_syntax_parse(index, cx);
        self.schedule_language_sync(index, cx);
    }

    /// 后台解析 Tree-sitter 快照与 PSI 语法诊断：大文件/长行跳过；任务可取消，结果按文档版本丢弃陈旧项。
    fn schedule_syntax_parse(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(index) else {
            return;
        };
        let Some(language) = tab.syntax_language.clone() else {
            return;
        };
        let tab_id = tab.id;
        let text = tab.text();
        let version = tab.document.borrow().version();
        let syntax = tab.syntax.clone();
        let editor = tab.editor.clone();
        if !keyide_platform::language::syntax_within_budget(&text) {
            *syntax.borrow_mut() = SyntaxSnapshot::empty(&language);
            self.tabs[index].syntax_task = None;
            self.tabs[index].psi_diagnostics.clear();
            self.refresh_diagnostics(index, cx);
            editor.update(cx, |state, cx| state.refresh(cx));
            cx.notify();
            return;
        }
        let language_for_task = language.clone();
        let syntax_registry = self.syntax_registry.clone();
        let psi = self.psi.clone();
        let path_for_task = self.tabs[index].path.clone();
        let task = cx.spawn(async move |weak, cx| {
            let parse = cx.background_executor().spawn(async move {
                if let Some(psi) = psi
                    && psi.supports(&language_for_task)
                {
                    let cancel = keyide_platform::tasks::CancelToken::new();
                    if let Ok(document) =
                        psi.parse(&path_for_task, &language_for_task, version, &text, &cancel)
                        && let Some(snapshot) = document.syntax.clone()
                    {
                        let diagnostics = router::psi_view_diagnostics(&document.view, &text);
                        return Ok((snapshot, diagnostics));
                    }
                }
                syntax_registry
                    .parse(&language_for_task, &text)
                    .map(|snapshot| (snapshot, Vec::new()))
            });
            let result = parse.await;
            let _ = weak.update(cx, |session, cx| {
                let Some(index) = session.tabs.iter().position(|tab| tab.id == tab_id) else {
                    return;
                };
                if session.tabs[index].document.borrow().version() != version {
                    return;
                }
                match result {
                    Ok((snapshot, diagnostics)) => {
                        let tab = &mut session.tabs[index];
                        *tab.syntax.borrow_mut() = snapshot;
                        tab.psi_diagnostics = diagnostics;
                    }
                    Err(keyide_platform::language::SyntaxError::UnsupportedLanguage(_)) => {}
                    Err(err) => {
                        session.host.log_warn(
                            "后台语法解析失败",
                            &[
                                ("file", session.tabs[index].name.as_str()),
                                ("error", &err.to_string()),
                            ],
                        );
                    }
                }
                session.refresh_diagnostics(index, cx);
                let editor = session.tabs[index].editor.clone();
                editor.update(cx, |state, cx| state.refresh(cx));
                cx.notify();
            });
        });
        self.tabs[index].syntax_task = Some(task);
    }

    /// 节流同步文档到 LSP：窗口期内多次编辑只发最后一次，任务替换即取消旧定时器。
    fn schedule_language_sync(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(index) else {
            return;
        };
        let Some(service) = tab.language_service.clone() else {
            return;
        };
        let tab_id = tab.id;
        let path = tab.path.clone();
        let language_id = tab.language_id.clone().unwrap_or_default();
        let task = cx.spawn(async move |weak, cx| {
            cx.background_executor().timer(LANGUAGE_SYNC_DEBOUNCE).await;
            let _ = weak.update(cx, |session, cx| {
                let Some(tab) = session.tabs.iter().find(|tab| tab.id == tab_id) else {
                    return;
                };
                let snapshot = {
                    let document = tab.document.borrow();
                    DocumentSnapshot::new(
                        path.clone(),
                        language_id.clone(),
                        i64::try_from(document.version()).unwrap_or(i64::MAX),
                        document.text().to_owned(),
                    )
                };
                service.change_document(snapshot);
                let index = session.tabs.iter().position(|tab| tab.id == tab_id);
                if let Some(index) = index {
                    session.schedule_pull_diagnostics(index, cx);
                }
            });
        });
        self.tabs[index].language_sync_task = Some(task);
    }

    /// 为支持 pull diagnostics 的服务异步刷新当前标签诊断（打开文档与节流同步后）。
    fn schedule_pull_diagnostics(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(index) else {
            return;
        };
        let Some(service) = tab.language_service.clone() else {
            return;
        };
        if !service.capabilities().pull_diagnostics {
            return;
        }
        let tab_id = tab.id;
        let path = tab.path.clone();
        let task = cx.spawn(async move |weak, cx| {
            let path_for_pull = path.clone();
            let result = cx
                .background_executor()
                .spawn(async move { service.pull_diagnostics(&path_for_pull).await })
                .await;
            if let Ok(diagnostics) = result {
                let _ = weak.update(cx, |session, cx| {
                    if session.tabs.iter().any(|tab| tab.id == tab_id) {
                        session.apply_diagnostics(&path, &diagnostics, cx);
                    }
                });
            }
        });
        if let Some(tab) = self.tabs.get_mut(index) {
            tab.pull_diagnostics_task = Some(task);
        }
    }

    #[allow(dead_code)] // 会话级 DocumentService 查询（测试/后续多窗口共享）。
    pub fn documents(&self) -> Option<&DocumentService> {
        self.documents.as_ref()
    }

    #[allow(dead_code)]
    pub fn attach_language_service_for_test(
        &mut self,
        path: &Path,
        language_id: &str,
        service: Arc<dyn LanguageService>,
    ) -> bool {
        let Some(tab) = self.tabs.iter_mut().find(|tab| tab.path == path) else {
            return false;
        };
        tab.language_id = Some(language_id.to_owned());
        tab.language_service = Some(service);
        true
    }

    /// 服务器启动/重启后重绑某标签的语言服务 provider，并用当前文档快照重新 didOpen。
    pub fn rebind_language_service(
        &mut self,
        path: &Path,
        service: Arc<dyn LanguageService>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(index) = self.open_index(path) else {
            return false;
        };
        let (language_id, syntax_language, text, version, editor) = {
            let tab = &self.tabs[index];
            (
                tab.language_id.clone().unwrap_or_default(),
                tab.syntax_language.clone(),
                tab.text(),
                i64::try_from(tab.document.borrow().version()).unwrap_or(i64::MAX),
                tab.editor.clone(),
            )
        };
        let psi = self.psi.clone().filter(|psi| {
            syntax_language
                .as_deref()
                .is_some_and(|lang| psi.supports(lang))
        });
        self.tabs[index].language_service = Some(service.clone());
        service.open_document(DocumentSnapshot::new(path, language_id, version, text));
        let weak = cx.weak_entity();
        self.host.install_language_providers(
            &editor,
            path,
            syntax_language.as_deref(),
            service,
            psi,
            weak,
            cx,
        );
        if self
            .signature_help
            .as_ref()
            .is_some_and(|view| view.path == path)
        {
            self.hide_signature_help(cx);
        }
        if self.active == Some(index) {
            self.schedule_document_highlights(index, Duration::ZERO, cx);
        }
        true
    }

    /// 服务端索引/进度结束后刷新该语言所有打开标签的派生编辑特性
    /// （inlay hints / 语义 token / 文档颜色 / 诊断）。返回刷新标签数。
    pub fn refresh_language_features_for_language(
        &mut self,
        language_id: &str,
        cx: &mut Context<Self>,
    ) -> usize {
        let editors: Vec<Entity<EditorState>> = self
            .tabs
            .iter()
            .filter(|tab| tab.language_id.as_deref() == Some(language_id))
            .map(|tab| tab.editor.clone())
            .collect();
        let refreshed = editors.len();
        for editor in editors {
            editor.update(cx, |state, cx| state.refresh(cx));
        }
        if refreshed > 0 {
            cx.notify();
        }
        refreshed
    }

    /// 服务器就绪/恢复后重绑该语言的所有打开标签（多服务器组合服务也会重新安装）。
    pub fn rebind_language_service_for_language(
        &mut self,
        language_id: &str,
        service: Arc<dyn LanguageService>,
        cx: &mut Context<Self>,
    ) -> usize {
        let paths: Vec<PathBuf> = self
            .tabs
            .iter()
            .filter(|tab| tab.language_id.as_deref() == Some(language_id))
            .map(|tab| tab.path.clone())
            .collect();
        let mut rebound = 0;
        for path in paths {
            if self.rebind_language_service(&path, service.clone(), cx) {
                rebound += 1;
            }
        }
        rebound
    }

    #[allow(dead_code)] // 最近文件查询入口（测试/后续 Recent Files UI）。
    pub fn recent_files(&self) -> &[PathBuf] {
        &self.recent_files
    }

    fn recent_files_limit(project: Option<&Project>) -> usize {
        use crate::settings::schema::{DEFAULT_RECENT_FILES_LIMIT, recent_files_limit_key};
        project
            .and_then(|project| {
                project
                    .application()
                    .settings_service()
                    .get(&recent_files_limit_key())
                    .ok()
            })
            .unwrap_or(DEFAULT_RECENT_FILES_LIMIT) as usize
    }

    fn remember_recent(&mut self, path: &Path, cx: &App) {
        let limit = Self::recent_files_limit(self.project(cx).as_ref());
        if limit == 0 {
            self.recent_files.clear();
            return;
        }
        self.recent_files.retain(|existing| existing != path);
        self.recent_files.insert(0, path.to_path_buf());
        self.recent_files.truncate(limit);
    }

    fn session_tabs(&self) -> crate::settings::schema::SessionTabs {
        crate::settings::schema::SessionTabs {
            paths: self.tabs.iter().map(|tab| tab.path.clone()).collect(),
            active: self.active_tab().map(|tab| tab.path.clone()),
        }
    }

    /// 把打开标签、活动标签与最近文件写入工程会话状态。
    pub fn save_session(&self, cx: &App) {
        if self.restoring_session {
            return;
        }
        let Some(project) = self.project(cx) else {
            return;
        };
        let tabs = self.session_tabs();
        let limit = Self::recent_files_limit(Some(&project));
        let recent = &self.recent_files[..self.recent_files.len().min(limit)];
        if let Err(err) = crate::settings::schema::save_editor_session(&project, &tabs, recent) {
            self.host.log_error(&format!("保存编辑器会话失败: {err}"));
        }
    }

    /// 从当前工程会话状态恢复打开标签与最近文件；缺失文件跳过并保留其它标签。
    pub fn restore_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.project(cx) else {
            return;
        };
        let tabs = match crate::settings::schema::load_session_tabs(&project) {
            Ok(tabs) => tabs,
            Err(err) => {
                self.host
                    .log_warn(&format!("读取编辑器会话失败，使用空标签: {err}"), &[]);
                crate::settings::schema::SessionTabs::default()
            }
        };
        let mut recent = crate::settings::schema::load_recent_files(&project).unwrap_or_default();
        recent.truncate(Self::recent_files_limit(Some(&project)));
        let vfs = project.vfs().clone();
        self.restoring_session = true;
        for path in &tabs.paths {
            if !path.is_file() {
                self.host
                    .log_warn(&format!("跳过已不存在的会话文件: {}", path.display()), &[]);
                continue;
            }
            if let Err(err) = self.open_file(path, &vfs, window, cx) {
                self.host
                    .log_warn(&format!("恢复会话标签失败 {}: {err}", path.display()), &[]);
            }
        }
        if let Some(active_path) = tabs.active.as_deref()
            && let Some(index) = self.tabs.iter().position(|tab| tab.path == active_path)
        {
            self.active = Some(index);
        }
        self.restoring_session = false;
        self.recent_files = recent;
        if self.tabs.is_empty() {
            self.active = None;
        }
        self.save_session(cx);
        cx.notify();
    }

    pub fn tabs(&self) -> &[EditorTab] {
        &self.tabs
    }

    pub fn active_index(&self) -> Option<usize> {
        self.active
    }

    pub fn active_tab(&self) -> Option<&EditorTab> {
        self.active.and_then(|index| self.tabs.get(index))
    }

    pub fn has_dirty(&self) -> bool {
        self.tabs.iter().any(EditorTab::is_dirty)
    }

    /// UIF-4：把当前会话标签/活动项/最近导航投影为通用 `EditorAreaState`（供 keyide-ui 编辑区框架消费）。
    pub fn editor_area_state(&self) -> crate::editor::EditorAreaState {
        let tabs: Vec<keyide_platform::ui::editor::EditorTabState> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| {
                keyide_platform::ui::editor::EditorTabState::new(
                    format!("tab-{}", tab.id),
                    tab.path.clone(),
                    tab.name().to_owned(),
                )
                .modified(tab.is_dirty())
                .pinned(tab.pinned)
                .preview(tab.preview)
                .active(self.active_index() == Some(index))
            })
            .collect();
        let window_tabs: Vec<String> = tabs.iter().map(|tab| tab.id.clone()).collect();
        let active_tab = self
            .active_index()
            .and_then(|index| self.tabs.get(index))
            .map(|tab| format!("tab-{}", tab.id));
        let navigation_index = self.recent_files.len().saturating_sub(1);
        keyide_platform::ui::editor::EditorAreaState {
            version: 1,
            windows: vec![keyide_platform::ui::editor::EditorWindowState {
                id: "main".to_string(),
                tabs: window_tabs,
                active_tab,
            }],
            tabs,
            active_window: Some("main".to_string()),
            navigation_history: self.recent_files.clone(),
            navigation_index,
        }
    }

    pub fn tabbed_container(&self) -> crate::editor::EditorTabbedContainer {
        crate::editor::EditorTabbedContainer::from_state(&self.editor_area_state())
    }

    /// 活动标签光标所在文件与 1 基行号（断点切换用）。
    pub fn active_cursor_location(&self, cx: &App) -> Option<(PathBuf, u32)> {
        let tab = self.active_tab()?;
        let text = tab.text();
        let offset = tab.editor().read(cx).selected_range().start.min(text.len());
        let line = text[..offset].bytes().filter(|byte| *byte == b'\n').count() as u32 + 1;
        Some((tab.path.clone(), line))
    }

    pub fn open_index(&self, path: &Path) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.path == path)
    }

    fn active_tab_index_for_path(&self, path: &Path) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.path == path)
    }

    /// 打开真实文本文件为活动标签；已打开则切回该标签。
    pub fn open_file(
        &mut self,
        path: &Path,
        vfs: &VfsService,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if let Some(index) = self.open_index(path) {
            if self
                .signature_help
                .as_ref()
                .is_some_and(|view| view.path != path)
            {
                self.hide_signature_help(cx);
            }
            let tab_id = self.tabs.get(index).map(|tab| tab.id);
            if self
                .rename
                .as_ref()
                .is_some_and(|prompt| Some(prompt.tab_id) != tab_id)
            {
                self.rename = None;
            }
            self.active = Some(index);
            self.remember_recent(path, cx);
            if let Some(tab) = self.tabs.get(index) {
                let editor = tab.editor.clone();
                editor.update(cx, |state, cx| state.focus(window, cx));
            }
            self.schedule_document_highlights(index, Duration::ZERO, cx);
            self.save_session(cx);
            cx.notify();
            return Ok(());
        }
        let documents = self
            .documents
            .get_or_insert_with(|| DocumentService::new(vfs.clone()))
            .clone();
        self.ensure_document_events(cx);
        let document = documents.open(path).map_err(|err| err.to_string())?;
        let initial_text = document.borrow().text().to_owned();
        let initial_version = i64::try_from(document.borrow().version()).unwrap_or(i64::MAX);
        let descriptor = descriptor_for_path(cx, path);
        if let Some(descriptor) = &descriptor {
            self.host.activate_language(cx, &descriptor.id);
        }
        let language_id = descriptor.as_ref().map(|descriptor| descriptor.id.clone());
        let syntax_language = descriptor
            .as_ref()
            .and_then(|descriptor| descriptor.syntax_language.clone());
        let language_service = if let Some(descriptor) = descriptor.as_ref() {
            match self.host.ensure_language_service(window, cx, descriptor) {
                Ok(service) => service,
                Err(reason) => {
                    self.host.notify_warning(
                        window,
                        cx,
                        LANGUAGE_GROUP,
                        &format!("语言服务未启动，已降级为仅语法高亮：{reason}"),
                        Some("language.server.start"),
                    );
                    None
                }
            }
        } else {
            None
        };
        let initial_snapshot = match syntax_language.as_deref() {
            Some(language) => SyntaxSnapshot::empty(language),
            None => SyntaxSnapshot::empty(""),
        };
        let syntax = Rc::new(RefCell::new(initial_snapshot));
        let folding = syntax_language.is_some();
        let preferences = crate::editor::preferences::current(cx);
        let editor = cx.new(|cx| {
            EditorState::new(window, cx)
                .default_value(initial_text.clone())
                .line_number(preferences.line_numbers)
                .show_whitespaces(preferences.whitespace)
                .gutter_decorations_width(gpui_kit::px(6.))
                .folding(folding)
                .soft_wrap(false)
                // 查找/替换浮条由 EditorPanel 自绘（IDEA FindReplaceComponent 对齐），
                // 关闭 gpui-kit 内置搜索面板，让 Ctrl+F / Ctrl+H 冒泡到面板动作。
                .searchable(false)
        });
        if let Some(language_id) = syntax_language.as_deref() {
            crate::editor::highlighter::install(&editor, language_id, syntax.clone(), cx);
        }
        let psi_for_definition = self.psi.clone().filter(|psi| {
            syntax_language
                .as_deref()
                .is_some_and(|lang| psi.supports(lang))
        });
        if let Some(service) = language_service.clone() {
            let weak_session = cx.weak_entity();
            self.host.install_language_providers(
                &editor,
                path,
                syntax_language.as_deref(),
                service.clone(),
                psi_for_definition,
                weak_session,
                cx,
            );
            service.open_document(DocumentSnapshot::new(
                path,
                language_id.clone().unwrap_or_default(),
                initial_version,
                initial_text,
            ));
        } else if let (Some(psi), Some(language)) = (psi_for_definition, syntax_language.as_deref())
        {
            self.host
                .install_psi_definition(&editor, path, language, psi, cx);
        }
        let id = self.next_id;
        self.next_id += 1;
        let documents_for_change = documents.clone();
        let path_for_change = path.to_path_buf();
        let cursor_subscription =
            cx.observe(&editor, |_session: &mut EditorSession, _editor, cx| {
                cx.notify();
            });
        let subscription = cx.subscribe(
            &editor,
            move |session: &mut EditorSession,
                  source: Entity<EditorState>,
                  event: &InputEvent,
                  cx: &mut Context<EditorSession>| match event {
                InputEvent::Change => {
                    let text = source.read(cx).value().to_string();
                    // 编辑器只写共享 Document；后台语法解析与 LSP 同步由 Document 事件驱动。
                    if documents_for_change
                        .set_text(&path_for_change, text)
                        .unwrap_or(false)
                    {
                        cx.notify();
                    }
                    session.on_editor_content_changed(&path_for_change, cx);
                }
                InputEvent::Blur => {
                    session.on_editor_blur(&path_for_change, cx);
                }
                _ => {}
            },
        );
        let tab_path = path.to_path_buf();
        let tab_name = document.borrow().name().to_owned();
        self.tabs.push(EditorTab {
            id,
            path: tab_path,
            name: tab_name,
            document,
            editor,
            language_id,
            syntax_language: syntax_language.clone(),
            language_service,
            syntax,
            syntax_task: None,
            language_sync_task: None,
            pull_diagnostics_task: None,
            highlight_collection: None,
            highlight_task: None,
            highlight_generation: 0,
            lsp_diagnostics: Vec::new(),
            psi_diagnostics: Vec::new(),
            merged_diagnostics: Vec::new(),
            gutter_marks: None,
            pinned: false,
            preview: false,
            _subscription: subscription,
            _cursor_subscription: cursor_subscription,
        });
        self.active = Some(self.tabs.len() - 1);
        self.remember_recent(path, cx);
        if let Some(index) = self.tabs.len().checked_sub(1) {
            self.schedule_pull_diagnostics(index, cx);
        }
        if let Some(tab) = self.tabs.last() {
            let editor = tab.editor.clone();
            editor.update(cx, |state, cx| state.focus(window, cx));
        }
        if let Some(index) = self.active_tab_index_for_path(path) {
            self.schedule_syntax_parse(index, cx);
        }
        self.save_session(cx);
        cx.notify();
        Ok(())
    }

    fn on_editor_content_changed(&mut self, path: &Path, cx: &mut Context<Self>) {
        let Some(index) = self.open_index(path) else {
            return;
        };
        self.schedule_document_highlights(index, DOCUMENT_HIGHLIGHT_DEBOUNCE, cx);
        self.schedule_signature_help(index, SIGNATURE_HELP_DEBOUNCE, cx);
    }

    fn on_editor_blur(&mut self, path: &Path, cx: &mut Context<Self>) {
        if self
            .signature_help
            .as_ref()
            .is_some_and(|view| view.path == path)
        {
            self.hide_signature_help(cx);
        }
    }

    /// 光标经鼠标点击/键盘导航移动后刷新高亮（并收起不属于当前编辑动作的参数弹层）。
    pub fn on_editor_caret_navigated(&mut self, hide_signature: bool, cx: &mut Context<Self>) {
        if hide_signature {
            self.hide_signature_help(cx);
        }
        let Some(index) = self.active else {
            return;
        };
        self.schedule_document_highlights(index, DOCUMENT_HIGHLIGHT_DEBOUNCE, cx);
    }

    pub fn active_tab_id(&self) -> Option<u64> {
        self.active_tab().map(|tab| tab.id)
    }

    pub fn tab_pinned(&self, index: usize) -> bool {
        self.tabs.get(index).is_some_and(|tab| tab.pinned)
    }

    pub fn tab_preview(&self, index: usize) -> bool {
        self.tabs.get(index).is_some_and(|tab| tab.preview)
    }

    /// 设置标签固定态（固定标签显示 pin 指示；预览切换不会替换固定标签）。
    pub fn set_tab_pinned(&mut self, index: usize, pinned: bool, cx: &mut Context<Self>) {
        if let Some(tab) = self.tabs.get_mut(index)
            && tab.pinned != pinned
        {
            tab.pinned = pinned;
            cx.notify();
        }
    }

    /// 设置标签预览态（IDEA 预览标签：斜体标题；再次打开保持单标签预览语义由 UI 控制）。
    pub fn set_tab_preview(&mut self, index: usize, preview: bool, cx: &mut Context<Self>) {
        if let Some(tab) = self.tabs.get_mut(index)
            && tab.preview != preview
        {
            tab.preview = preview;
            cx.notify();
        }
    }

    pub fn toggle_tab_pinned(&mut self, index: usize, cx: &mut Context<Self>) {
        let next = !self.tab_pinned(index);
        self.set_tab_pinned(index, next, cx);
    }

    pub fn toggle_tab_preview(&mut self, index: usize, cx: &mut Context<Self>) {
        let next = !self.tab_preview(index);
        self.set_tab_preview(index, next, cx);
    }

    /// 按调试断点刷新各标签的 gutter 标记（P6.3）；断点行按 1 基行号映射为行内字节范围。
    pub fn apply_breakpoint_marks(
        &mut self,
        marks: &[(PathBuf, Vec<u32>)],
        color: Hsla,
        reserve_column: bool,
        cx: &mut Context<Self>,
    ) {
        for tab in &mut self.tabs {
            let lines = marks
                .iter()
                .find(|(path, _)| path == &tab.path)
                .map(|(_, lines)| lines.as_slice())
                .unwrap_or(&[]);
            let decorations: Vec<GutterDecoration> = {
                let document = tab.document.borrow();
                let text = document.text();
                lines
                    .iter()
                    .filter_map(|line| line_byte_range(text, *line))
                    .map(|range| GutterDecoration::new(range).with_color(color))
                    .collect()
            };
            if decorations.is_empty() && !reserve_column {
                if let Some(collection) = tab.gutter_marks.take() {
                    collection.dispose(cx);
                }
            } else if let Some(collection) = &tab.gutter_marks {
                collection.set(decorations, cx);
            } else {
                let editor = tab.editor.clone();
                let collection = editor.update(cx, |state, cx| {
                    state.create_gutter_decorations_collection(decorations, cx)
                });
                tab.gutter_marks = Some(collection);
            }
        }
    }

    #[allow(dead_code)]
    pub fn breakpoint_mark_ranges(&self, path: &Path, cx: &App) -> Vec<Range<usize>> {
        self.tabs
            .iter()
            .find(|tab| tab.path == path)
            .and_then(|tab| tab.gutter_marks.as_ref())
            .map(|collection| collection.get_ranges(cx))
            .unwrap_or_default()
    }

    pub fn set_active(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.tabs.len() && self.active != Some(index) {
            self.active = Some(index);
            self.hide_signature_help(cx);
            if let Some(prompt) = &self.rename
                && Some(prompt.tab_id) != self.tabs.get(index).map(|tab| tab.id)
            {
                self.rename = None;
            }
            self.save_session(cx);
            self.schedule_document_highlights(index, Duration::ZERO, cx);
            cx.notify();
        }
    }

    /// 把所有脏文档写回磁盘；每个脏文件返回一条结果（成功路径/失败原因）。
    pub fn save_all(
        &mut self,
        _vfs: &VfsService,
        cx: &mut Context<Self>,
    ) -> Vec<Result<PathBuf, String>> {
        let documents = self.documents.clone();
        let mut results = Vec::new();
        let mut changed = false;
        for tab in &mut self.tabs {
            if !tab.is_dirty() {
                continue;
            }
            let result = match &documents {
                Some(documents) => documents
                    .save_with_policy(&tab.path, SavePolicy::FailOnConflict)
                    .map_err(|error| error.to_string()),
                None => match tab.document.borrow_mut().save(_vfs) {
                    Ok(()) => Ok(()),
                    Err(error) => Err(error.to_string()),
                },
            };
            match result {
                Ok(()) => {
                    changed = true;
                    results.push(Ok(tab.path.clone()));
                }
                Err(err) => results.push(Err(format!("{}: {err}", tab.name))),
            }
        }
        if changed {
            cx.notify();
        }
        results
    }

    fn release_document(&self, path: &Path) {
        if self.tabs.iter().any(|tab| tab.path == path) {
            return;
        }
        if let Some(documents) = &self.documents {
            documents.close(path);
        }
    }

    pub fn close_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.tabs.len() {
            return;
        }
        let removed = self.tabs.remove(index);
        if let Some(service) = &removed.language_service {
            service.close_document(&removed.path);
        }
        if let Some(collection) = removed.highlight_collection {
            collection.dispose(cx);
        }
        if self
            .rename
            .as_ref()
            .is_some_and(|prompt| prompt.tab_id == removed.id)
        {
            self.rename = None;
        }
        if self
            .signature_help
            .as_ref()
            .is_some_and(|view| view.tab_id == removed.id)
        {
            self.signature_help = None;
            self.signature_generation = self.signature_generation.wrapping_add(1);
            self.signature_task = None;
        }
        self.release_document(&removed.path);
        self.active = match self.active {
            None => None,
            Some(_) if self.tabs.is_empty() => None,
            Some(active) if active == index => Some(index.min(self.tabs.len() - 1)),
            Some(active) if active > index => Some(active - 1),
            Some(active) => Some(active),
        };
        self.save_session(cx);
        cx.notify();
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        if self.tabs.is_empty() && self.active.is_none() {
            return;
        }
        let removed = std::mem::take(&mut self.tabs);
        let mut released = Vec::new();
        for tab in removed {
            if let Some(service) = &tab.language_service {
                service.close_document(&tab.path);
            }
            if let Some(collection) = tab.highlight_collection {
                collection.dispose(cx);
            }
            if let Some(documents) = &self.documents
                && !released.contains(&tab.path)
            {
                documents.close(&tab.path);
                released.push(tab.path);
            }
        }
        self.active = None;
        self.rename = None;
        self.signature_help = None;
        self.signature_generation = self.signature_generation.wrapping_add(1);
        self.signature_task = None;
        self.rename_prepare_task = None;
        cx.notify();
    }

    /// 写入 LSP 诊断快照（publish/pull 均走此入口），与已有 PSI 语法诊断合并去重后刷新编辑器。
    pub fn apply_diagnostics(
        &mut self,
        path: &Path,
        diagnostics: &[PlatformDiagnostic],
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self.tabs.iter().position(|tab| tab.path == path) else {
            return;
        };
        self.tabs[index].lsp_diagnostics = diagnostics.to_vec();
        self.refresh_diagnostics(index, cx);
    }

    /// 由编辑器 provider（如快速修复）触发重新拉取指定文档的诊断。
    pub fn refresh_pulled_diagnostics(&mut self, path: &Path, cx: &mut Context<Self>) {
        if let Some(index) = self.open_index(path) {
            self.schedule_pull_diagnostics(index, cx);
        }
    }

    /// 当前标签的合并诊断快照（LSP 优先 + PSI 语法诊断）。
    #[allow(dead_code)] // 测试/诊断查询入口（Problems 面板走 all_diagnostics）
    pub fn diagnostics_for_path(&self, path: &Path) -> Vec<PlatformDiagnostic> {
        self.tabs
            .iter()
            .find(|tab| tab.path == path)
            .map(|tab| tab.merged_diagnostics.clone())
            .unwrap_or_default()
    }

    /// 全标签合并诊断（Problems 面板与诊断导出消费），保持标签打开顺序。
    pub fn all_diagnostics(&self) -> Vec<(PathBuf, PlatformDiagnostic)> {
        let mut out = Vec::new();
        for tab in &self.tabs {
            for diagnostic in &tab.merged_diagnostics {
                out.push((tab.path.clone(), diagnostic.clone()));
            }
        }
        out
    }

    fn refresh_open_diagnostics(&mut self, cx: &mut Context<Self>) {
        for index in 0..self.tabs.len() {
            let tab = &self.tabs[index];
            if !(tab.psi_diagnostics.is_empty() && tab.lsp_diagnostics.is_empty()) {
                self.refresh_diagnostics(index, cx);
            }
        }
    }

    pub(crate) fn refresh_diagnostics(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(index) else {
            return;
        };
        let excluded = self
            .project
            .as_ref()
            .and_then(Project::root)
            .is_some_and(|root| self.analysis_exclusions.contains(root, &tab.path));
        let mut merged = if excluded {
            Vec::new()
        } else {
            router::merge_diagnostics(&tab.lsp_diagnostics, &tab.psi_diagnostics)
        };
        if !excluded
            && !tab.psi_diagnostics.is_empty()
            && let Some(language) = tab.language_id.as_deref()
            && let Some(project) = self.project.as_ref()
            && let Some(provider) = project.application().psi_registry().provider_for(language)
        {
            let rules = provider.inspection_rules();
            if !rules.is_empty() {
                merged.retain_mut(|diagnostic| self.inspection_profile.apply(diagnostic, rules));
            }
        }
        let changed = merged != tab.merged_diagnostics;
        self.tabs[index].merged_diagnostics = merged.clone();
        let text = self.tabs[index].text();
        let editor = self.tabs[index].editor.clone();
        editor.update(cx, |state, cx| {
            let rope = Rope::from(text.as_str());
            let Some(set) = state.diagnostics_mut() else {
                return;
            };
            set.reset(&rope);
            set.extend(crate::editor::highlighter::editor_diagnostics(
                &text, &merged,
            ));
            cx.notify();
        });
        if changed {
            cx.notify();
        }
    }

    // ---------------------------------------------------------------------
    // Document highlights
    // ---------------------------------------------------------------------

    fn schedule_document_highlights(
        &mut self,
        index: usize,
        delay: Duration,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.tabs.get_mut(index) else {
            return;
        };
        tab.highlight_generation = tab.highlight_generation.wrapping_add(1);
        let generation = tab.highlight_generation;
        if let Some(existing) = tab.highlight_task.take() {
            drop(existing);
        }
        let service = tab.language_service.clone();
        let psi = self.psi.clone().filter(|psi| {
            tab.syntax_language
                .as_deref()
                .is_some_and(|language| psi.supports(language))
        });
        let language_id = tab.syntax_language.clone().unwrap_or_default();
        let router = LanguageFeatureRouter::new(service, psi, language_id);
        if router
            .decision(LanguageFeature::DocumentHighlights)
            .primary
            .is_none()
        {
            if let Some(collection) = tab.highlight_collection.take() {
                collection.dispose(cx);
            }
            return;
        }
        let tab_id = tab.id;
        let path = tab.path.clone();
        let version = tab.document.borrow().version();
        let text = tab.text();
        let cursor = tab.editor.read(cx).cursor().min(text.len());
        let Some(settings) = crate::design::current_settings(cx) else {
            return;
        };
        let fill = settings.row_selected_bg;
        let frame = settings.row_selected_border;
        let host = self.host.clone();
        let task = cx.spawn(async move |weak, cx| {
            if !delay.is_zero() {
                cx.background_executor().timer(delay).await;
            }
            let timeout = cx.background_executor().timer(router.timeout());
            let spawned_router = router.clone();
            let path_task = path.clone();
            let text_task = text.clone();
            let routed = cx
                .background_executor()
                .spawn(async move {
                    spawned_router
                        .document_highlights(
                            &path_task,
                            &text_task,
                            cursor,
                            version,
                            timeout,
                            &CancelToken::new(),
                        )
                        .await
                })
                .await;
            if let Some(reason) = routed.meta.failure_reason() {
                host.log_warn(
                    "文档高亮路由降级",
                    &[
                        ("feature", routed.meta.feature.as_str()),
                        ("source", routed.source().as_str()),
                        ("reason", reason),
                    ],
                );
            }
            let result: Result<Vec<keyide_platform::language::DocumentHighlight>, LanguageError> =
                Ok(routed.value);
            let _ = weak.update(cx, |session, cx| {
                session.apply_document_highlights(
                    tab_id, generation, version, result, fill, frame, cx,
                );
            });
        });
        if let Some(tab) = self.tabs.get_mut(index) {
            tab.highlight_task = Some(task);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_document_highlights(
        &mut self,
        tab_id: u64,
        generation: u64,
        version: u64,
        result: Result<Vec<keyide_platform::language::DocumentHighlight>, LanguageError>,
        fill: Hsla,
        frame: Hsla,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self.tabs.iter().position(|tab| tab.id == tab_id) else {
            return;
        };
        let (text, editor, existing_collection) = {
            let tab = &self.tabs[index];
            if tab.highlight_generation != generation || tab.document.borrow().version() != version
            {
                return;
            }
            (
                tab.text(),
                tab.editor.clone(),
                tab.highlight_collection.clone(),
            )
        };
        let highlights = result.unwrap_or_default();
        if highlights.is_empty() {
            if let Some(collection) = existing_collection {
                collection.clear(cx);
            } else {
                let collection = editor.update(cx, |state, cx| {
                    state.create_range_decorations_collection(Vec::new(), cx)
                });
                self.tabs[index].highlight_collection = Some(collection);
            }
            return;
        }
        let decorations = document_highlight_decorations(&text, &highlights, fill, frame);
        if let Some(collection) = existing_collection {
            collection.set(decorations, cx);
        } else {
            let collection = editor.update(cx, |state, cx| {
                state.create_range_decorations_collection(decorations, cx)
            });
            self.tabs[index].highlight_collection = Some(collection);
        }
    }

    /// 显式刷新当前标签的文档高亮（`Ctrl+Shift+F7` / 测试入口）。
    pub fn request_document_highlights(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self.active else {
            return;
        };
        self.schedule_document_highlights(index, Duration::ZERO, cx);
    }

    #[allow(dead_code)]
    pub fn document_highlight_ranges(&self, path: &Path, cx: &App) -> Vec<Range<usize>> {
        self.tabs
            .iter()
            .find(|tab| tab.path == path)
            .and_then(|tab| tab.highlight_collection.as_ref())
            .map(|collection| collection.get_ranges(cx))
            .unwrap_or_default()
    }

    // ---------------------------------------------------------------------
    // Signature help
    // ---------------------------------------------------------------------

    pub fn signature_help_view(&self) -> Option<SignatureHelpView> {
        self.signature_help.clone()
    }

    pub fn has_signature_help(&self) -> bool {
        self.signature_help.is_some()
    }

    fn schedule_signature_help(&mut self, index: usize, delay: Duration, cx: &mut Context<Self>) {
        let Some(tab_id) = self.tabs.get(index).map(|tab| tab.id) else {
            return;
        };
        if self
            .signature_help
            .as_ref()
            .is_some_and(|view| view.tab_id != tab_id)
        {
            self.hide_signature_help(cx);
        }
        let Some(tab) = self.tabs.get(index) else {
            return;
        };
        let Some(service) = tab.language_service.clone() else {
            self.clear_signature_for_tab(tab_id, cx);
            return;
        };
        if !service.capabilities().signature_help {
            self.clear_signature_for_tab(tab_id, cx);
            return;
        }
        let path = tab.path.clone();
        let version = tab.document.borrow().version();
        let text = tab.text();
        let cursor = tab.editor.read(cx).cursor().min(text.len());
        let position = byte_offset_to_line_column(&text, cursor);
        self.signature_generation = self.signature_generation.wrapping_add(1);
        let generation = self.signature_generation;
        let task = cx.spawn(async move |weak, cx| {
            if !delay.is_zero() {
                cx.background_executor().timer(delay).await;
            }
            let result = service.signature_help(&path, position).await;
            let _ = weak.update(cx, |session, cx| {
                session.apply_signature_help(tab_id, generation, version, result, cx);
            });
        });
        self.signature_task = Some(task);
    }

    fn clear_signature_for_tab(&mut self, tab_id: u64, cx: &mut Context<Self>) {
        if self
            .signature_help
            .as_ref()
            .is_some_and(|view| view.tab_id == tab_id)
        {
            self.signature_help = None;
            self.signature_generation = self.signature_generation.wrapping_add(1);
            self.signature_task = None;
            cx.notify();
        }
    }

    fn apply_signature_help(
        &mut self,
        tab_id: u64,
        generation: u64,
        version: u64,
        result: Result<Option<SignatureHelp>, LanguageError>,
        cx: &mut Context<Self>,
    ) {
        if generation != self.signature_generation {
            return;
        }
        let Some(tab) = self.tabs.iter().find(|tab| tab.id == tab_id) else {
            return;
        };
        if tab.document.borrow().version() != version {
            return;
        }
        let path = tab.path.clone();
        let next = match result {
            Ok(Some(help)) if !help.signatures.is_empty() => {
                Some(SignatureHelpView { tab_id, path, help })
            }
            _ => None,
        };
        if next == self.signature_help {
            return;
        }
        self.signature_help = next;
        cx.notify();
    }

    /// `Ctrl+P` 参数信息入口：立即请求当前光标处的签名帮助。
    pub fn request_signature_help(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self.active else {
            return;
        };
        self.schedule_signature_help(index, Duration::ZERO, cx);
    }

    pub fn hide_signature_help(&mut self, cx: &mut Context<Self>) {
        let had = self.signature_help.take().is_some();
        self.signature_generation = self.signature_generation.wrapping_add(1);
        self.signature_task = None;
        if had {
            cx.notify();
        }
    }

    // ---------------------------------------------------------------------
    // Rename
    // ---------------------------------------------------------------------

    pub fn has_rename_prompt(&self) -> bool {
        self.rename.is_some()
    }

    pub fn rename_prompt_view(&self) -> Option<RenamePromptView> {
        self.rename.as_ref().map(|prompt| RenamePromptView {
            original_name: prompt.original_name.clone(),
            input: prompt.input.clone(),
            pending: prompt.pending,
            error: prompt.error.clone(),
            source: prompt.source,
        })
    }

    /// `Shift+F6`：对光标处符号发起重命名。经统一 `LanguageFeatureRouter`：LSP 优先，
    /// 未运行/不支持/失败/超时回退 PSI 本地/Stub 解析（Rust/C/C++ 基线）。
    pub fn begin_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(index) = self.active else {
            self.host.notify_warning(
                window,
                cx,
                LANGUAGE_GROUP,
                "没有打开的文件，无法重命名",
                None,
            );
            return false;
        };
        let Some(tab) = self.tabs.get(index) else {
            return false;
        };
        let text = tab.text();
        let cursor = tab.editor.read(cx).cursor().min(text.len());
        let Some(word_range) = identifier_range_at(&text, cursor) else {
            self.host
                .notify_warning(window, cx, LANGUAGE_GROUP, "光标不在可重命名的符号上", None);
            return false;
        };
        let target_offset = if word_range.contains(&cursor) {
            cursor
        } else {
            word_range.start
        };
        let position = byte_offset_to_line_column(&text, target_offset);
        let document_version = tab.document.borrow().version();
        let tab_id = tab.id;
        let path = tab.path.clone();
        let syntax_language = tab.syntax_language.clone().unwrap_or_default();
        let service = tab.language_service.clone();
        let psi = self
            .psi
            .clone()
            .filter(|psi| psi.supports(&syntax_language));
        let router = LanguageFeatureRouter::new(service.clone(), psi, syntax_language);
        if router.decision(LanguageFeature::Rename).primary.is_none() {
            let message = if service.is_some() {
                "当前语言服务器不支持重命名"
            } else {
                "当前文件没有可用的语言服务器，无法重命名"
            };
            self.host
                .notify_warning(window, cx, LANGUAGE_GROUP, message, None);
            return false;
        }
        let router_for_prepare = router.clone();
        let router_for_prompt = router;
        let path_for_prepare = path.clone();
        let text_for_prepare = text.clone();
        let timeout = router_for_prepare.timeout();
        let host = self.host.clone();
        let task = cx.spawn_in(window, async move |weak, cx| {
            let timer = cx.background_executor().timer(timeout);
            let routed = router_for_prepare
                .prepare_rename(
                    &path_for_prepare,
                    &text_for_prepare,
                    target_offset,
                    document_version,
                    timer,
                    &CancelToken::new(),
                )
                .await;
            if let Some(reason) = routed.meta.failure_reason() {
                host.log_warn(
                    "重命名预备路由降级",
                    &[
                        ("feature", routed.meta.feature.as_str()),
                        ("source", routed.source().as_str()),
                        ("reason", reason),
                    ],
                );
            }
            match routed.value {
                Some(range) => {
                    let source = routed.meta.source;
                    let _ = weak.update_in(cx, |session, window, cx| {
                        session.open_rename_prompt(
                            tab_id,
                            path,
                            position,
                            range,
                            router_for_prompt,
                            source,
                            document_version,
                            window,
                            cx,
                        );
                    });
                }
                None => {
                    let message = match (routed.meta.source, routed.meta.degraded_reason) {
                        (FeatureSource::Lsp, Some(reason)) => format!("重命名准备失败：{reason}"),
                        _ => "当前位置没有可重命名的符号".to_string(),
                    };
                    let _ = weak.update_in(cx, |session, window, cx| {
                        session
                            .host
                            .notify_warning(window, cx, LANGUAGE_GROUP, &message, None);
                    });
                }
            }
        });
        self.rename_prepare_task = Some(task);
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn open_rename_prompt(
        &mut self,
        tab_id: u64,
        path: PathBuf,
        position: LineColumn,
        range: TextRange,
        router: LanguageFeatureRouter,
        source: FeatureSource,
        document_version: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self.tabs.iter().position(|tab| tab.id == tab_id) else {
            return;
        };
        if self.active != Some(index) {
            return;
        }
        let tab = &self.tabs[index];
        if tab.path != path {
            return;
        }
        let text = tab.text();
        let start = line_column_to_byte_offset(&text, range.start);
        let end = line_column_to_byte_offset(&text, range.end).max(start);
        let original_name = text.get(start..end).unwrap_or("").trim().to_string();
        if original_name.is_empty() {
            return;
        }
        self.rename = None;
        self.hide_signature_help(cx);
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(original_name.clone())
                .placeholder("输入新名称")
        });
        input.update(cx, |input, cx| {
            input.select_all(window, cx);
            input.focus(window, cx);
        });
        let subscription = cx.subscribe_in(
            &input,
            window,
            |session: &mut EditorSession, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    session.confirm_rename(window, cx);
                }
            },
        );
        self.rename = Some(RenamePrompt {
            tab_id,
            path,
            position,
            original_name,
            router,
            source,
            document_version,
            input,
            pending: false,
            error: None,
            _subscription: subscription,
            _task: None,
        });
        cx.notify();
    }

    /// 确认重命名：经统一路由先尝试 LSP，失败/超时回退 PSI 计划并转跨文件 `WorkspaceEdit`。
    pub fn confirm_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(prompt) = self.rename.as_ref() else {
            return;
        };
        if prompt.pending {
            return;
        }
        let new_name = prompt.input.read(cx).value().trim().to_string();
        if new_name.is_empty() {
            if let Some(prompt) = self.rename.as_mut() {
                prompt.error = Some("新名称不能为空".to_string());
            }
            cx.notify();
            return;
        }
        if new_name == prompt.original_name {
            self.cancel_rename(window, cx);
            return;
        }
        let tab_id = prompt.tab_id;
        let path = prompt.path.clone();
        let position = prompt.position;
        let router = prompt.router.clone();
        let document_version = prompt.document_version;
        let source_text = self
            .tabs
            .iter()
            .find(|tab| tab.id == tab_id)
            .map(EditorTab::text)
            .unwrap_or_default();
        if let Some(prompt) = self.rename.as_mut() {
            prompt.pending = true;
            prompt.error = None;
        }
        cx.notify();
        let timeout = router.timeout();
        let session_host = self.host.clone();
        let task = cx.spawn_in(window, async move |weak, cx| {
            let offset = line_column_to_byte_offset(&source_text, position);
            let timer = cx.background_executor().timer(timeout);
            let routed = router
                .rename(
                    &path,
                    &source_text,
                    offset,
                    &new_name,
                    document_version,
                    timer,
                    &CancelToken::new(),
                )
                .await;
            if let Some(reason) = routed.meta.failure_reason() {
                session_host.log_warn(
                    "重命名路由降级",
                    &[
                        ("feature", routed.meta.feature.as_str()),
                        ("source", routed.source().as_str()),
                        ("reason", reason),
                    ],
                );
            }
            let result: Result<WorkspaceEdit, LanguageError> = match routed.value {
                Some(edit) => Ok(edit),
                None => Err(LanguageError::Unavailable {
                    language: router.language_id().to_string(),
                    reason: routed
                        .meta
                        .degraded_reason
                        .unwrap_or_else(|| "未找到可重命名的符号".to_string()),
                }),
            };
            let _ = weak.update_in(cx, |session, window, cx| {
                session.finish_rename(tab_id, result, window, cx);
            });
        });
        if let Some(prompt) = self.rename.as_mut() {
            prompt._task = Some(task);
        }
    }

    fn finish_rename(
        &mut self,
        tab_id: u64,
        result: Result<WorkspaceEdit, LanguageError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.rename.as_ref().map(|prompt| prompt.tab_id) != Some(tab_id) {
            return;
        }
        match result {
            Ok(edit) if edit.is_empty() => {
                self.rename = None;
                self.focus_editor_tab(tab_id, window, cx);
                cx.notify();
            }
            Ok(edit) => match self.apply_workspace_edit(&edit, window, cx) {
                Ok(_) => {
                    self.rename = None;
                    self.focus_editor_tab(tab_id, window, cx);
                    cx.notify();
                }
                Err(error) => {
                    if let Some(prompt) = self.rename.as_mut() {
                        prompt.pending = false;
                        prompt.error = Some(error);
                    }
                    cx.notify();
                }
            },
            Err(error) => {
                if let Some(prompt) = self.rename.as_mut() {
                    prompt.pending = false;
                    prompt.error = Some(format!("重命名失败：{error}"));
                }
                cx.notify();
            }
        }
    }

    pub fn cancel_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(prompt) = self.rename.take() else {
            return;
        };
        self.focus_editor_tab(prompt.tab_id, window, cx);
        cx.notify();
    }

    fn focus_editor_tab(&self, tab_id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.tabs.iter().find(|tab| tab.id == tab_id) {
            let editor = tab.editor.clone();
            editor.update(cx, |state, cx| state.focus(window, cx));
        }
    }

    /// 应用跨文件 `WorkspaceEdit`：打开标签更新编辑器与共享 Document（触发增量同步），
    /// 未打开文件经 VFS 读写；预校验所有文件/范围，失败不留半成品。
    pub fn apply_workspace_edit(
        &mut self,
        edit: &WorkspaceEdit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<usize, String> {
        use std::collections::BTreeMap;

        struct FilePlan {
            path: PathBuf,
            old_text: String,
            new_text: String,
            tab_id: Option<u64>,
            caret: Option<usize>,
            document_open: bool,
            disk_only: bool,
        }

        let mut grouped: BTreeMap<PathBuf, Vec<TextEdit>> = BTreeMap::new();
        for change in &edit.changes {
            if change.edits.is_empty() {
                continue;
            }
            grouped
                .entry(change.path.clone())
                .or_default()
                .extend(change.edits.iter().cloned());
        }
        if grouped.is_empty() {
            return Ok(0);
        }
        let vfs = self
            .vfs(cx)
            .or_else(|| self.project(cx).map(|project| project.vfs().clone()));
        let mut plans = Vec::new();
        for (path, edits) in grouped {
            if let Some(tab) = self.tabs.iter().find(|tab| tab.path == path) {
                let old_text = tab.text();
                let caret = tab.editor.read(cx).selected_range().start;
                let (new_text, caret) =
                    keyide_platform::language::apply_text_edits(&old_text, &edits, Some(caret))
                        .map_err(|error| format!("{}: {error}", path.display()))?;
                plans.push(FilePlan {
                    path,
                    old_text,
                    new_text,
                    tab_id: Some(tab.id),
                    caret,
                    document_open: true,
                    disk_only: false,
                });
            } else if let Some(documents) = &self.documents
                && let Some(handle) = documents.get(&path)
            {
                let old_text = handle.borrow().text().to_owned();
                let (new_text, _) =
                    keyide_platform::language::apply_text_edits(&old_text, &edits, None)
                        .map_err(|error| format!("{}: {error}", path.display()))?;
                plans.push(FilePlan {
                    path,
                    old_text,
                    new_text,
                    tab_id: None,
                    caret: None,
                    document_open: true,
                    disk_only: false,
                });
            } else {
                let Some(vfs) = &vfs else {
                    return Err(format!("无法读写文件：{}", path.display()));
                };
                let old_text = vfs
                    .read_text(&path)
                    .map_err(|error| format!("{}: {error}", path.display()))?;
                let (new_text, _) =
                    keyide_platform::language::apply_text_edits(&old_text, &edits, None)
                        .map_err(|error| format!("{}: {error}", path.display()))?;
                plans.push(FilePlan {
                    path,
                    old_text,
                    new_text,
                    tab_id: None,
                    caret: None,
                    document_open: false,
                    disk_only: true,
                });
            }
        }

        let mut written_disk: Vec<(PathBuf, String)> = Vec::new();
        for plan in plans.iter().filter(|plan| plan.disk_only) {
            let Some(vfs) = &vfs else {
                return Err(format!("无法写入文件：{}", plan.path.display()));
            };
            if let Err(error) = vfs.write_text(&plan.path, &plan.new_text) {
                for (written_path, old_text) in written_disk.iter().rev() {
                    let _ = vfs.write_text(written_path, old_text);
                }
                return Err(format!("{}: {error}", plan.path.display()));
            }
            written_disk.push((plan.path.clone(), plan.old_text.clone()));
        }

        let mut applied = 0;
        let mut modified_tabs = Vec::new();
        for plan in plans {
            if let Some(tab_id) = plan.tab_id {
                let Some(index) = self.tabs.iter().position(|tab| tab.id == tab_id) else {
                    continue;
                };
                if let Some(collection) = self.tabs[index].highlight_collection.take() {
                    collection.dispose(cx);
                }
                self.tabs[index].highlight_generation =
                    self.tabs[index].highlight_generation.wrapping_add(1);
                let editor = self.tabs[index].editor.clone();
                let new_text = plan.new_text.clone();
                editor.update(cx, |state, cx| {
                    state.set_value(new_text, window, cx);
                    if let Some(caret) = plan.caret {
                        state.set_selected_range(caret..caret, cx);
                    }
                    state.refresh(cx);
                });
                if let Some(documents) = &self.documents {
                    if let Err(error) = documents.set_text(&plan.path, plan.new_text.clone()) {
                        for (written_path, old_text) in written_disk.iter().rev() {
                            if let Some(vfs) = &vfs {
                                let _ = vfs.write_text(written_path, old_text);
                            }
                        }
                        return Err(format!("{}: {error}", plan.path.display()));
                    }
                } else {
                    self.tabs[index]
                        .document
                        .borrow_mut()
                        .set_text(plan.new_text.clone());
                }
                modified_tabs.push(index);
                applied += 1;
            } else if plan.document_open {
                if let Some(documents) = &self.documents
                    && let Err(error) = documents.set_text(&plan.path, plan.new_text.clone())
                {
                    for (written_path, old_text) in written_disk.iter().rev() {
                        if let Some(vfs) = &vfs {
                            let _ = vfs.write_text(written_path, old_text);
                        }
                    }
                    return Err(format!("{}: {error}", plan.path.display()));
                }
                applied += 1;
            } else {
                applied += 1;
            }
        }
        self.hide_signature_help(cx);
        if let Some(active) = self.active
            && modified_tabs.contains(&active)
        {
            self.schedule_document_highlights(active, Duration::ZERO, cx);
        }
        cx.notify();
        Ok(applied)
    }

    /// 跳转到指定文件的字符范围：已打开标签直接定位，否则经 VFS 打开后定位（Problems 面板消费）。
    pub fn jump_to_text_range(
        &mut self,
        path: &Path,
        range: TextRange,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if let Some(index) = self.open_index(path) {
            let text = self.tabs[index].text();
            let start = line_column_to_byte_offset(&text, range.start);
            let end = line_column_to_byte_offset(&text, range.end).max(start);
            self.active = Some(index);
            let editor = self.tabs[index].editor.clone();
            editor.update(cx, |state, cx| {
                state.set_selected_range(start..end, cx);
                state.focus(window, cx);
            });
            cx.notify();
            return Ok(());
        }
        let Some(vfs) = self.vfs(cx) else {
            return Err("当前工程没有可用的文件系统".to_string());
        };
        self.jump_to_location(path, Some(range), &vfs, window, cx)
    }

    /// 打开另一个文件并把光标/选区定位到 `range`（跨文件 go-to-definition 落地）。
    pub fn jump_to_location(
        &mut self,
        path: &Path,
        range: Option<TextRange>,
        vfs: &VfsService,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.open_file(path, vfs, window, cx)?;
        if let Some(range) = range
            && let Some(tab) = self.active_tab()
        {
            let text = tab.text().to_string();
            let start = line_column_to_byte_offset(&text, range.start);
            let end = line_column_to_byte_offset(&text, range.end).max(start);
            let editor = tab.editor().clone();
            editor.update(cx, |state, cx| {
                state.set_selected_range(start..end, cx);
                state.focus(window, cx);
            });
        }
        cx.notify();
        Ok(())
    }
}
