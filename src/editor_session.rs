//! 编辑器标签会话：打开多个真实文件，每个标签一份平台 `Document` + GPUI `EditorState`。
//!
//! `EditorPanel` 只负责画；文档读写、脏标记同步、切换/关闭/保存都在这里。每个标签的
//! `EditorState` 常驻（切换标签不丢内容/光标/撤销栈）；`InputEvent::Change` 在前台同步文本到
//! `Document`，内容变化时 `cx.notify()` 让标签条重画脏点。

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use std::ops::Range;

use gpui_kit::component::input::{
    EditorState, GutterDecoration, GutterDecorationCollection, InputEvent, InputState,
    RangeDecoration, RangeDecorationCollection, RangeDecorationStyle, Rope,
};
use gpui_kit::{App, AppContext as _, Context, Entity, Hsla, Subscription, Task, Window};
use keyide_platform::document::{
    DocumentEvent, DocumentEventKind, DocumentHandle, DocumentService, SavePolicy,
};
use keyide_platform::language::{
    Diagnostic as PlatformDiagnostic, DocumentHighlightKind, DocumentSnapshot, LanguageError,
    LanguageService, LineColumn, SignatureHelp, SyntaxSnapshot, TextEdit, TextRange, WorkspaceEdit,
};
use keyide_platform::tasks::CancelToken;
use keyide_platform::vfs::VfsService;

use crate::language;
use crate::language::router::{self, FeatureSource, LanguageFeature, LanguageFeatureRouter};

/// 编辑输入到 LSP didChange 的节流窗口（实际同步进一步由 LSP 端协商的 full/incremental 决定）。
const LANGUAGE_SYNC_DEBOUNCE: Duration = Duration::from_millis(120);
/// 光标/编辑变化后拉取文档高亮的防抖窗口。
const DOCUMENT_HIGHLIGHT_DEBOUNCE: Duration = Duration::from_millis(60);
/// 编辑变化后拉取参数信息的防抖窗口。
const SIGNATURE_HELP_DEBOUNCE: Duration = Duration::from_millis(90);

/// 参数信息弹层状态（当前激活标签的签名帮助）。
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
    _subscription: Subscription,
}

impl EditorTab {
    #[cfg(test)]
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
fn document_highlight_decorations(
    text: &str,
    highlights: &[keyide_platform::language::DocumentHighlight],
    fill: Hsla,
    frame: Hsla,
) -> Vec<RangeDecoration> {
    let mut decorations = Vec::new();
    for highlight in highlights {
        let start = language::line_column_to_byte_offset(text, highlight.range.start);
        let end = language::line_column_to_byte_offset(text, highlight.range.end);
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

pub struct EditorSession {
    handle: Option<crate::workspace_runtime::WorkspaceHandle>,
    language: Option<Entity<crate::language::runtime::LanguageRuntime>>,
    syntax_registry: keyide_platform::language::SyntaxRegistry,
    psi: Option<keyide_platform::language::PsiService>,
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
    #[cfg(test)]
    pub fn new(cx: &mut Context<Self>) -> Self {
        let handle = crate::workspace_runtime::current_handle(cx);
        Self::new_with_handle(handle, cx)
    }

    pub fn new_with_handle(
        handle: Option<crate::workspace_runtime::WorkspaceHandle>,
        cx: &mut Context<Self>,
    ) -> Self {
        let documents = handle
            .as_ref()
            .map(|handle| handle.project().documents().clone())
            .or_else(|| crate::kernel::project(cx).map(|project| project.documents().clone()));
        let syntax_registry = handle
            .as_ref()
            .map(|handle| handle.project().application().syntax_registry())
            .or_else(|| {
                crate::kernel::project(cx).map(|project| project.application().syntax_registry())
            })
            .unwrap_or_default();
        let psi = handle
            .as_ref()
            .map(|handle| handle.project().psi())
            .or_else(|| crate::kernel::project(cx).map(|project| project.psi()));
        let mut session = Self {
            handle,
            language: None,
            syntax_registry,
            psi,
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
        session
    }

    /// 绑定同窗口的语言运行时（每窗口独立工作区运行时内创建）。
    pub fn set_language(&mut self, language: Entity<crate::language::runtime::LanguageRuntime>) {
        self.language = Some(language);
    }

    fn project(&self, cx: &App) -> Option<keyide_platform::Project> {
        self.handle
            .as_ref()
            .map(crate::workspace_runtime::WorkspaceHandle::project)
            .or_else(|| crate::kernel::project(cx).cloned())
    }

    /// 窗口内切换工程时改绑新工程的 DocumentService 并重订阅文档事件。
    pub fn rebind_project(&mut self, project: &keyide_platform::Project, cx: &mut Context<Self>) {
        self.documents = Some(project.documents().clone());
        self.syntax_registry = project.application().syntax_registry();
        self.psi = Some(project.psi());
        self._document_events_task = None;
        self.ensure_document_events(cx);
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
        if !language::syntax_within_budget(&text) {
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
                        crate::debug_log::warn_with_fields(
                            "后台语法解析失败",
                            [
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
            let _ = weak.update(cx, |session, _cx| {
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
            });
        });
        self.tabs[index].language_sync_task = Some(task);
    }

    #[allow(dead_code)] // 会话级 DocumentService 查询（测试/后续多窗口共享）。
    pub fn documents(&self) -> Option<&DocumentService> {
        self.documents.as_ref()
    }

    #[cfg(test)]
    pub(crate) fn attach_language_service_for_test(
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
        language::providers::install(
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

    fn remember_recent(&mut self, path: &Path) {
        let path = path.to_path_buf();
        self.recent_files.retain(|existing| existing != &path);
        self.recent_files.insert(0, path);
        self.recent_files.truncate(20);
    }

    fn session_tabs(&self) -> crate::settings_schema::SessionTabs {
        crate::settings_schema::SessionTabs {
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
        if let Err(err) =
            crate::settings_schema::save_editor_session(&project, &tabs, &self.recent_files)
        {
            crate::debug_log::error(format!("保存编辑器会话失败: {err}"));
        }
    }

    /// 从当前工程会话状态恢复打开标签与最近文件；缺失文件跳过并保留其它标签。
    pub fn restore_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.project(cx) else {
            return;
        };
        let tabs = match crate::settings_schema::load_session_tabs(&project) {
            Ok(tabs) => tabs,
            Err(err) => {
                crate::debug_log::warn(format!("读取编辑器会话失败，使用空标签: {err}"));
                crate::settings_schema::SessionTabs::default()
            }
        };
        let recent = crate::settings_schema::load_recent_files(&project).unwrap_or_default();
        let vfs = project.vfs().clone();
        self.restoring_session = true;
        for path in &tabs.paths {
            if !path.is_file() {
                crate::debug_log::warn(format!("跳过已不存在的会话文件: {}", path.display()));
                continue;
            }
            if let Err(err) = self.open_file(path, &vfs, window, cx) {
                crate::debug_log::warn(format!("恢复会话标签失败 {}: {err}", path.display()));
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
    pub fn editor_area_state(&self) -> keyide_ui::editor::EditorAreaState {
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

    pub fn tabbed_container(&self) -> keyide_ui::editor::EditorTabbedContainer {
        keyide_ui::editor::EditorTabbedContainer::from_state(&self.editor_area_state())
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
            self.remember_recent(path);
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
        let descriptor = language::descriptor_for_path(cx, path);
        if let Some(descriptor) = &descriptor {
            crate::extension_host_runtime::activate_for_language(cx, &descriptor.id);
        }
        let language_id = descriptor.as_ref().map(|descriptor| descriptor.id.clone());
        let syntax_language = descriptor
            .as_ref()
            .and_then(|descriptor| descriptor.syntax_language.clone());
        let language_service = if let Some(descriptor) = descriptor
            .as_ref()
            .filter(|descriptor| descriptor.has_servers())
        {
            match self
                .language
                .clone()
                .or_else(|| crate::workspace_session::language(cx))
            {
                Some(runtime) => {
                    match runtime.update(cx, |runtime, cx| runtime.ensure_server(descriptor, cx)) {
                        Ok(service) => service,
                        Err(reason) => {
                            crate::notifications::warning_with_dedupe(
                                window,
                                cx,
                                keyide_platform::notifications::LANGUAGE_GROUP,
                                "language.server.start",
                                format!("语言服务未启动，已降级为仅语法高亮：{reason}"),
                            );
                            None
                        }
                    }
                }
                None => None,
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
        let editor = cx.new(|cx| {
            EditorState::new(window, cx)
                .default_value(initial_text.clone())
                .line_number(true)
                .gutter_decorations_width(gpui_kit::px(6.))
                .folding(folding)
                .soft_wrap(false)
        });
        if let Some(language_id) = syntax_language.as_deref() {
            language::highlighter::install(&editor, language_id, syntax.clone(), cx);
        }
        let psi_for_definition = self.psi.clone().filter(|psi| {
            syntax_language
                .as_deref()
                .is_some_and(|lang| psi.supports(lang))
        });
        if let Some(service) = language_service.clone() {
            let weak_session = cx.weak_entity();
            language::providers::install(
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
            language::providers::install_psi_definition(&editor, path, language, psi, cx);
        }
        let id = self.next_id;
        self.next_id += 1;
        let documents_for_change = documents.clone();
        let path_for_change = path.to_path_buf();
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
            _subscription: subscription,
        });
        self.active = Some(self.tabs.len() - 1);
        self.remember_recent(path);
        let pull_service = self
            .tabs
            .last()
            .and_then(|tab| tab.language_service.clone());
        if let Some(service) = pull_service
            && service.capabilities().pull_diagnostics
        {
            let pull_path = path.to_path_buf();
            let future = service.pull_diagnostics(&pull_path);
            let task = cx.spawn(async move |weak, cx| {
                if let Ok(diagnostics) = future.await {
                    let _ = weak.update(cx, |session, cx| {
                        session.apply_diagnostics(&pull_path, &diagnostics, cx);
                    });
                }
            });
            if let Some(tab) = self.tabs.last_mut() {
                tab.pull_diagnostics_task = Some(task);
            }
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

    /// 按调试断点刷新各标签的 gutter 标记（P6.3）；断点行按 1 基行号映射为行内字节范围。
    pub fn apply_breakpoint_marks(
        &mut self,
        marks: &[(PathBuf, Vec<u32>)],
        color: Hsla,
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
            if decorations.is_empty() {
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

    #[cfg(test)]
    pub(crate) fn breakpoint_mark_ranges(&self, path: &Path, cx: &App) -> Vec<Range<usize>> {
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

    pub(crate) fn refresh_diagnostics(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(index) else {
            return;
        };
        let merged = router::merge_diagnostics(&tab.lsp_diagnostics, &tab.psi_diagnostics);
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
            set.extend(language::providers::editor_diagnostics(&text, &merged));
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
        let settings = crate::theme::settings(cx);
        let fill = settings.row_selected_bg;
        let frame = settings.row_selected_border;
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
                crate::debug_log::warn_with_fields(
                    "文档高亮路由降级",
                    [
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

    #[cfg(test)]
    pub(crate) fn document_highlight_ranges(&self, path: &Path, cx: &App) -> Vec<Range<usize>> {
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
        let position = language::byte_offset_to_line_column(&text, cursor);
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
            crate::notifications::warning(
                window,
                cx,
                keyide_platform::notifications::LANGUAGE_GROUP,
                "没有打开的文件，无法重命名",
            );
            return false;
        };
        let Some(tab) = self.tabs.get(index) else {
            return false;
        };
        let text = tab.text();
        let cursor = tab.editor.read(cx).cursor().min(text.len());
        let Some(word_range) = identifier_range_at(&text, cursor) else {
            crate::notifications::warning(
                window,
                cx,
                keyide_platform::notifications::LANGUAGE_GROUP,
                "光标不在可重命名的符号上",
            );
            return false;
        };
        let target_offset = if word_range.contains(&cursor) {
            cursor
        } else {
            word_range.start
        };
        let position = language::byte_offset_to_line_column(&text, target_offset);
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
            crate::notifications::warning(
                window,
                cx,
                keyide_platform::notifications::LANGUAGE_GROUP,
                message,
            );
            return false;
        }
        let router_for_prepare = router.clone();
        let router_for_prompt = router;
        let path_for_prepare = path.clone();
        let text_for_prepare = text.clone();
        let timeout = router_for_prepare.timeout();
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
                crate::debug_log::warn_with_fields(
                    "重命名预备路由降级",
                    [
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
                    let _ = weak.update_in(cx, |_session, window, cx| {
                        crate::notifications::warning(
                            window,
                            cx,
                            keyide_platform::notifications::LANGUAGE_GROUP,
                            message,
                        );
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
        let start = language::line_column_to_byte_offset(&text, range.start);
        let end = language::line_column_to_byte_offset(&text, range.end).max(start);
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
        let task = cx.spawn_in(window, async move |weak, cx| {
            let offset = language::line_column_to_byte_offset(&source_text, position);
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
                crate::debug_log::warn_with_fields(
                    "重命名路由降级",
                    [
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
            .or_else(|| crate::kernel::project(cx).map(|project| project.vfs().clone()));
        let mut plans = Vec::new();
        for (path, edits) in grouped {
            if let Some(tab) = self.tabs.iter().find(|tab| tab.path == path) {
                let old_text = tab.text();
                let caret = tab.editor.read(cx).selected_range().start;
                let (new_text, caret) =
                    language::edits::apply_text_edits(&old_text, &edits, Some(caret))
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
                let (new_text, _) = language::edits::apply_text_edits(&old_text, &edits, None)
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
                let (new_text, _) = language::edits::apply_text_edits(&old_text, &edits, None)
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
            let start = language::line_column_to_byte_offset(&text, range.start);
            let end = language::line_column_to_byte_offset(&text, range.end).max(start);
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
            let start = language::line_column_to_byte_offset(&text, range.start);
            let end = language::line_column_to_byte_offset(&text, range.end).max(start);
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

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        AnyWindowHandle, Context, IntoElement, Render, Styled as _, TestAppContext, Window, div,
        px, size,
    };
    use keyide_platform::Application;

    fn temp_root(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "keyide-editor-session-{}-{tag}",
            std::process::id()
        ));
        if root.exists() {
            std::fs::remove_dir_all(&root).ok();
        }
        std::fs::create_dir_all(&root).expect("建测试目录");
        root
    }

    struct Host;
    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full()
        }
    }

    fn open_window(cx: &mut TestAppContext) -> AnyWindowHandle {
        cx.update(crate::app::init);
        cx.open_window(size(px(800.), px(600.)), |_, _| Host).into()
    }

    #[gpui_kit::test]
    fn opening_a_real_file_creates_a_clean_tab_and_saving_round_trips(cx: &mut TestAppContext) {
        let root = temp_root("open-save");
        let path = root.join("demo.txt");
        std::fs::write(&path, "first line\nsecond line\n").expect("写真实文件");
        let app = Application::new(root.join("config"));
        let project = app.open_folder(&root).expect("打开文件夹");
        let vfs = project.vfs().clone();

        let window = open_window(cx);
        let session = cx.update(|cx| cx.new(EditorSession::new));
        cx.update_window(window, |_, window, cx| {
            session.update(cx, |session, cx| {
                session
                    .open_file(&path, &vfs, window, cx)
                    .expect("打开文件");
            });
        })
        .expect("窗口更新");
        cx.read(|cx| {
            let session = session.read(cx);
            assert_eq!(session.tabs().len(), 1);
            assert_eq!(session.active_index(), Some(0));
            assert_eq!(session.tabs()[0].name(), "demo.txt");
            assert!(!session.tabs()[0].is_dirty());
            assert_eq!(
                session.tabs()[0].document().text(),
                "first line\nsecond line\n"
            );
        });

        let editor = cx.read(|cx| session.read(cx).tabs()[0].editor().clone());
        cx.update_window(window, |_, window, cx| {
            editor.update(cx, |state, cx| state.insert("third line\n", window, cx));
            window.render_frame(cx);
        })
        .expect("窗口更新");
        cx.read(|cx| {
            let session = session.read(cx);
            assert!(session.tabs()[0].is_dirty(), "编辑后 Document 必须变脏");
            assert_eq!(
                session.tabs()[0].document().text(),
                "third line\nfirst line\nsecond line\n"
            );
        });

        let results = cx.update(|cx| session.update(cx, |session, cx| session.save_all(&vfs, cx)));
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].as_ref().expect("保存成功"), &path);
        assert_eq!(
            std::fs::read_to_string(&path).expect("读回磁盘"),
            "third line\nfirst line\nsecond line\n"
        );
        cx.read(|cx| assert!(!session.read(cx).tabs()[0].is_dirty()));

        std::fs::remove_dir_all(&root).ok();
    }

    #[gpui_kit::test]
    fn editor_area_state_projects_tabs_into_generic_editor_container(cx: &mut TestAppContext) {
        let root = temp_root("editor-area-state");
        let first = root.join("first.txt");
        let second = root.join("second.txt");
        std::fs::write(&first, "first\n").expect("写第一个文件");
        std::fs::write(&second, "second\n").expect("写第二个文件");
        let app = Application::new(root.join("config"));
        let project = app.open_folder(&root).expect("打开文件夹");
        let vfs = project.vfs().clone();
        let window = open_window(cx);
        let session = cx.update(|cx| cx.new(EditorSession::new));
        cx.update_window(window, |_, window, cx| {
            session.update(cx, |session, cx| {
                session
                    .open_file(&first, &vfs, window, cx)
                    .expect("打开第一个");
                session
                    .open_file(&second, &vfs, window, cx)
                    .expect("打开第二个");
            });
        })
        .expect("窗口更新");
        cx.read(|cx| {
            let session = session.read(cx);
            let area = session.editor_area_state();
            assert_eq!(area.tabs.len(), 2);
            assert_eq!(area.tabs[1].title, "second.txt");
            assert!(area.tabs[1].active);
            assert!(!area.tabs[0].active);
            assert_eq!(area.windows.len(), 1);
            assert_eq!(area.windows[0].tabs.len(), 2);
            assert_eq!(
                area.active_tab().map(|tab| tab.title.as_str()),
                Some("second.txt")
            );
            let mut container = session.tabbed_container();
            assert_eq!(container.len(), 2);
            assert_eq!(
                container.active_tab().map(|tab| tab.title.as_str()),
                Some("second.txt")
            );
            let first_id = container.tabs[0].id.clone();
            assert!(container.select(&first_id));
            assert_eq!(
                container.active_tab().map(|tab| tab.title.as_str()),
                Some("first.txt")
            );
        });
        std::fs::remove_dir_all(&root).ok();
    }

    #[gpui_kit::test]
    fn editor_session_shares_project_document_service_and_publishes_unsaved_state(
        cx: &mut TestAppContext,
    ) {
        let root = temp_root("shared-doc");
        let path = root.join("shared.txt");
        std::fs::write(&path, "shared\n").expect("写文件");
        let config = root.join("config");
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入工程");
        });
        let project = cx.update(|cx| crate::kernel::project(cx).expect("工程").clone());
        let vfs = project.vfs().clone();
        let window: AnyWindowHandle = cx.open_window(size(px(800.), px(600.)), |_, _| Host).into();
        let session = cx.update(|cx| cx.new(EditorSession::new));
        cx.update_window(window, |_, window, cx| {
            session.update(cx, |session, cx| {
                session
                    .open_file(&path, &vfs, window, cx)
                    .expect("打开共享文档");
            });
        })
        .expect("窗口更新");

        let project_handle = project
            .documents()
            .get(&path)
            .expect("工程 DocumentService");
        cx.read(|cx| {
            let handle = session
                .read(cx)
                .documents()
                .and_then(|documents| documents.get(&path))
                .expect("会话 DocumentService");
            assert!(
                Rc::ptr_eq(&project_handle, &handle),
                "会话必须复用工程级共享文档"
            );
        });

        let editor = cx.read(|cx| session.read(cx).tabs()[0].editor().clone());
        cx.update_window(window, |_, window, cx| {
            editor.update(cx, |state, cx| state.insert("edit\n", window, cx));
            window.render_frame(cx);
        })
        .expect("编辑");
        assert_eq!(project.documents().unsaved_paths(), vec![path.clone()]);
        assert!(project.documents().has_unsaved_changes());
        let results = cx.update(|cx| session.update(cx, |session, cx| session.save_all(&vfs, cx)));
        assert_eq!(results[0].as_ref().expect("保存成功"), &path);
        assert!(!project.documents().has_unsaved_changes());
        assert_eq!(
            std::fs::read_to_string(&path).expect("磁盘内容"),
            "edit\nshared\n"
        );
        std::fs::remove_dir_all(&root).ok();
    }

    #[gpui_kit::test]
    fn multiple_tabs_keep_independent_documents_and_close_adjusts_active(cx: &mut TestAppContext) {
        let root = temp_root("multi-tabs");
        let a = root.join("a.txt");
        let b = root.join("b.txt");
        std::fs::write(&a, "alpha\n").expect("写 a");
        std::fs::write(&b, "beta\n").expect("写 b");
        let app = Application::new(root.join("config"));
        let project = app.open_folder(&root).expect("打开文件夹");
        let vfs = project.vfs().clone();

        let window = open_window(cx);
        let session = cx.update(|cx| cx.new(EditorSession::new));
        cx.update_window(window, |_, window, cx| {
            session.update(cx, |session, cx| {
                session.open_file(&a, &vfs, window, cx).expect("打开 a");
                session.open_file(&b, &vfs, window, cx).expect("打开 b");
                assert_eq!(session.tabs().len(), 2);
                assert_eq!(session.active_index(), Some(1));
                session.open_file(&a, &vfs, window, cx).expect("切回 a");
                assert_eq!(session.tabs().len(), 2);
                assert_eq!(session.active_index(), Some(0));
                session.set_active(1, cx);
                session.close_tab(1, cx);
                assert_eq!(session.tabs().len(), 1);
                assert_eq!(session.active_index(), Some(0));
                session.close_tab(0, cx);
                assert_eq!(session.tabs().len(), 0);
                assert_eq!(session.active_index(), None);
            });
        })
        .expect("窗口更新");
        std::fs::remove_dir_all(&root).ok();
    }

    #[gpui_kit::test]
    fn diagnostics_land_on_the_editor_and_jump_to_location_opens_the_target_tab(
        cx: &mut TestAppContext,
    ) {
        let root = temp_root("diagnostics-jump");
        let first = root.join("first.rs");
        let second = root.join("second.rs");
        std::fs::write(&first, "fn first() {}\n").expect("写 first");
        std::fs::write(&second, "fn helper() {\n    let x = 1;\n}\n").expect("写 second");
        let app = Application::new(root.join("config"));
        let project = app.open_folder(&root).expect("打开文件夹");
        let vfs = project.vfs().clone();

        let window = open_window(cx);
        let session = cx.update(|cx| cx.new(EditorSession::new));
        cx.update_window(window, |_, window, cx| {
            session.update(cx, |session, cx| {
                session
                    .open_file(&first, &vfs, window, cx)
                    .expect("打开 first");
                session.apply_diagnostics(
                    &first,
                    &[keyide_platform::language::Diagnostic {
                        range: keyide_platform::language::TextRange::new(
                            keyide_platform::language::LineColumn::new(0, 3),
                            keyide_platform::language::LineColumn::new(0, 8),
                        ),
                        severity: keyide_platform::language::DiagnosticSeverity::Warning,
                        message: "unused function".into(),
                        source: Some("fake-lsp".into()),
                        code: Some("dead_code".into()),
                    }],
                    cx,
                );
                let target = keyide_platform::language::TextRange::new(
                    keyide_platform::language::LineColumn::new(0, 3),
                    keyide_platform::language::LineColumn::new(0, 9),
                );
                session
                    .jump_to_location(&second, Some(target), &vfs, window, cx)
                    .expect("跳转并打开 second");
            });
        })
        .expect("窗口更新");

        cx.read(|cx| {
            let session = session.read(cx);
            assert_eq!(session.tabs().len(), 2);
            assert_eq!(session.active_index(), Some(1));
            assert_eq!(session.active_tab().expect("活动标签").name(), "second.rs");
            let selected = session.tabs()[1].editor().read(cx).selected_range();
            let second_text = std::fs::read_to_string(&second).expect("读 second");
            assert_eq!(
                &second_text[selected.start..selected.end],
                "helper",
                "选区应落在目标符号上"
            );
            let diagnostics = session.tabs()[0]
                .editor()
                .read(cx)
                .diagnostics()
                .expect("诊断集存在");
            assert_eq!(
                diagnostics.len(),
                1,
                "诊断应写进 first.rs 标签的 EditorState"
            );
        });
        std::fs::remove_dir_all(root).ok();
    }

    #[gpui_kit::test]
    fn valid_edits_schedule_background_syntax_refresh(cx: &mut TestAppContext) {
        let root = temp_root("async-syntax");
        let path = root.join("main.rs");
        std::fs::write(&path, "fn main() {}\n").expect("写 Rust 文件");
        let config = root.join("config");
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入工程");
        });
        let project = cx.update(|cx| crate::kernel::project(cx).expect("工程").clone());
        let vfs = project.vfs().clone();
        let window: AnyWindowHandle = cx.open_window(size(px(800.), px(600.)), |_, _| Host).into();
        let session = cx.update(|cx| cx.new(EditorSession::new));
        cx.update_window(window, |_, window, cx| {
            session.update(cx, |session, cx| {
                session
                    .open_file(&path, &vfs, window, cx)
                    .expect("打开 main.rs");
            });
        })
        .expect("窗口更新");
        cx.run_until_parked();
        assert!(
            cx.read(|cx| session.read(cx).tabs()[0]
                .syntax_snapshot()
                .outline
                .iter()
                .any(|symbol| symbol.name == "main")),
            "初始快照应由后台解析填充"
        );
        let editor = cx.read(|cx| session.read(cx).tabs()[0].editor().clone());
        cx.update_window(window, |_, window, cx| {
            editor.update(cx, |state, cx| {
                state.insert("fn extra() {}\n", window, cx);
                // 连续输入多次：旧版本解析任务应被取消/丢弃，只保留最终版本。
                state.insert("\nfn later() {}\n", window, cx);
            });
        })
        .expect("编辑");
        cx.run_until_parked();
        cx.read(|cx| {
            let snapshot = session.read(cx).tabs()[0].syntax_snapshot();
            assert!(snapshot.outline.iter().any(|symbol| symbol.name == "extra"));
            assert!(snapshot.outline.iter().any(|symbol| symbol.name == "later"));
            assert!(
                session.read(cx).tabs()[0].document().version() >= 2,
                "编辑应推进文档版本"
            );
        });
        std::fs::remove_dir_all(&root).ok();
    }

    #[gpui_kit::test]
    fn document_events_drive_throttled_language_sync(cx: &mut TestAppContext) {
        use std::sync::Mutex;

        struct RecordingLanguage {
            changes: Arc<Mutex<Vec<DocumentSnapshot>>>,
        }
        impl LanguageService for RecordingLanguage {
            fn change_document(&self, document: DocumentSnapshot) {
                self.changes.lock().expect("changes lock").push(document);
            }
        }

        let root = temp_root("language-sync");
        let path = root.join("note.txt");
        std::fs::write(&path, "one\n").expect("写文件");
        let config = root.join("config");
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入工程");
        });
        let project = cx.update(|cx| crate::kernel::project(cx).expect("工程").clone());
        let vfs = project.vfs().clone();
        let window: AnyWindowHandle = cx.open_window(size(px(800.), px(600.)), |_, _| Host).into();
        let session = cx.update(|cx| cx.new(EditorSession::new));
        cx.update_window(window, |_, window, cx| {
            session.update(cx, |session, cx| {
                session
                    .open_file(&path, &vfs, window, cx)
                    .expect("打开文件");
            });
        })
        .expect("窗口更新");
        cx.run_until_parked();

        let changes = Arc::new(Mutex::new(Vec::new()));
        let service: Arc<dyn LanguageService> = Arc::new(RecordingLanguage {
            changes: Arc::clone(&changes),
        });
        cx.update(|cx| {
            session.update(cx, |session, _cx| {
                assert!(session.attach_language_service_for_test(&path, "fake-lang", service,));
            });
        });
        let editor = cx.read(|cx| session.read(cx).tabs()[0].editor().clone());
        cx.update_window(window, |_, window, cx| {
            editor.update(cx, |state, cx| {
                state.insert("a", window, cx);
                state.insert("b", window, cx);
                state.insert("c", window, cx);
            });
        })
        .expect("连续编辑");
        // 先让 Document 事件到达并挂起节流定时器，再推进测试时钟触发最后一次同步。
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(200));
        cx.run_until_parked();

        let recorded = changes.lock().expect("changes lock").clone();
        assert_eq!(recorded.len(), 1, "节流窗口内多次编辑只应同步一次");
        assert_eq!(recorded[0].language_id, "fake-lang");
        assert_eq!(recorded[0].text, "abcone\n");
        assert!(recorded[0].version >= 2);

        // 外部 DocumentService 变更同样通过统一 Document 事件触发 LSP 同步。
        project
            .documents()
            .set_text(&path, "external\n")
            .expect("外部改写");
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(200));
        cx.run_until_parked();
        let recorded = changes.lock().expect("changes lock").clone();
        assert_eq!(recorded.len(), 2, "外部文档变更也应触发同步");
        assert_eq!(recorded[1].text, "external\n");
        assert!(recorded[1].version > recorded[0].version);
        std::fs::remove_dir_all(&root).ok();
    }

    #[gpui_kit::test]
    fn pull_diagnostics_fill_open_editor_when_server_supports_pull(cx: &mut TestAppContext) {
        use std::sync::Mutex;

        struct PullService {
            calls: Arc<Mutex<Vec<PathBuf>>>,
        }
        impl LanguageService for PullService {
            fn capabilities(&self) -> keyide_platform::language::LanguageCapabilities {
                keyide_platform::language::LanguageCapabilities {
                    pull_diagnostics: true,
                    ..Default::default()
                }
            }

            fn pull_diagnostics(
                &self,
                path: &Path,
            ) -> keyide_platform::language::LanguageFuture<Vec<PlatformDiagnostic>> {
                self.calls.lock().unwrap().push(path.to_path_buf());
                let name = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                Box::pin(async move {
                    Ok(vec![PlatformDiagnostic {
                        range: TextRange::new(
                            keyide_platform::language::LineColumn::new(0, 3),
                            keyide_platform::language::LineColumn::new(0, 8),
                        ),
                        severity: keyide_platform::language::DiagnosticSeverity::Warning,
                        message: format!("pulled from {name}"),
                        source: Some("pull-lsp".into()),
                        code: None,
                    }])
                })
            }
        }

        let root = temp_root("pull-diagnostics");
        let path = root.join("main.rs");
        std::fs::write(&path, "fn main() {}\n").expect("写 main.rs");
        let config = root.join("config");
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入工程");
        });
        cx.run_until_parked();
        let project = cx.update(|cx| crate::kernel::project(cx).expect("工程").clone());
        let vfs = project.vfs().clone();
        let calls = Arc::new(Mutex::new(Vec::new()));
        cx.update(|cx| {
            let runtime = crate::workspace_session::language(cx).expect("语言运行时");
            runtime.update(cx, |runtime, _| {
                runtime.install_test_server(
                    "rust",
                    Arc::new(PullService {
                        calls: Arc::clone(&calls),
                    }),
                );
            });
        });
        let window: AnyWindowHandle = cx.open_window(size(px(800.), px(600.)), |_, _| Host).into();
        let session = cx.update(|cx| cx.new(EditorSession::new));
        cx.update_window(window, |_, window, cx| {
            session.update(cx, |session, cx| {
                session
                    .open_file(&path, &vfs, window, cx)
                    .expect("打开 main.rs");
            });
        })
        .expect("窗口更新");
        cx.run_until_parked();
        cx.read(|cx| {
            let diagnostics = session.read(cx).tabs()[0]
                .editor()
                .read(cx)
                .diagnostics()
                .expect("诊断集存在");
            assert_eq!(diagnostics.len(), 1);
            let first = diagnostics.range(0..usize::MAX).next().expect("第一条诊断");
            assert_eq!(first.message.as_ref(), "pulled from main.rs");
        });
        assert_eq!(calls.lock().unwrap().as_slice(), &[path]);
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn document_highlight_decorations_match_read_fill_and_write_frame_tokens() {
        use keyide_platform::language::DocumentHighlight;
        let fill = gpui_kit::hsla(0.6, 0.7, 0.5, 0.4);
        let frame = gpui_kit::hsla(0.6, 0.9, 0.6, 1.0);
        let text = "foo foo\n";
        let highlights = vec![
            DocumentHighlight {
                range: TextRange::new(LineColumn::new(0, 0), LineColumn::new(0, 3)),
                kind: DocumentHighlightKind::Read,
            },
            DocumentHighlight {
                range: TextRange::new(LineColumn::new(0, 4), LineColumn::new(0, 7)),
                kind: DocumentHighlightKind::Write,
            },
            DocumentHighlight {
                range: TextRange::new(LineColumn::new(0, 2), LineColumn::new(0, 2)),
                kind: DocumentHighlightKind::Read,
            },
            DocumentHighlight {
                range: TextRange::new(LineColumn::new(0, 99), LineColumn::new(0, 99)),
                kind: DocumentHighlightKind::Write,
            },
        ];
        let decorations = document_highlight_decorations(text, &highlights, fill, frame);
        assert_eq!(decorations.len(), 3, "空范围应被跳过");
        assert_eq!(decorations[0].range(), &(0..3));
        assert_eq!(decorations[0].style(), RangeDecorationStyle::Fill);
        assert_eq!(decorations[0].color(), Some(fill));
        assert_eq!(decorations[1].range(), &(4..7));
        assert_eq!(decorations[1].style(), RangeDecorationStyle::Fill);
        assert_eq!(decorations[1].color(), Some(fill));
        assert_eq!(decorations[2].range(), &(4..7));
        assert_eq!(decorations[2].style(), RangeDecorationStyle::Frame);
        assert_eq!(decorations[2].color(), Some(frame));
    }

    #[gpui_kit::test]
    fn document_highlights_request_on_demand_and_after_edits(cx: &mut TestAppContext) {
        use keyide_platform::language::{DocumentHighlight, LanguageCapabilities, LanguageFuture};
        use std::sync::Mutex;

        struct HighlightService {
            highlights: Arc<Mutex<Vec<DocumentHighlight>>>,
            calls: Arc<Mutex<Vec<LineColumn>>>,
        }
        impl LanguageService for HighlightService {
            fn capabilities(&self) -> LanguageCapabilities {
                LanguageCapabilities {
                    document_highlights: true,
                    ..Default::default()
                }
            }
            fn document_highlights(
                &self,
                _path: &Path,
                position: LineColumn,
            ) -> LanguageFuture<Vec<DocumentHighlight>> {
                self.calls.lock().unwrap().push(position);
                let highlights = self.highlights.lock().unwrap().clone();
                Box::pin(async move { Ok(highlights) })
            }
        }

        let root = temp_root("highlights");
        let path = root.join("main.rs");
        std::fs::write(&path, "fn foo() {}\n").expect("写 main.rs");
        let config = root.join("config");
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入工程");
        });
        cx.run_until_parked();
        let project = cx.update(|cx| crate::kernel::project(cx).expect("工程").clone());
        let vfs = project.vfs().clone();
        let window = open_window(cx);
        let session = cx.update(|cx| cx.new(EditorSession::new));
        let highlights = Arc::new(Mutex::new(vec![
            DocumentHighlight {
                range: TextRange::new(LineColumn::new(0, 3), LineColumn::new(0, 6)),
                kind: DocumentHighlightKind::Write,
            },
            DocumentHighlight {
                range: TextRange::new(LineColumn::new(0, 0), LineColumn::new(0, 2)),
                kind: DocumentHighlightKind::Read,
            },
        ]));
        let calls = Arc::new(Mutex::new(Vec::new()));
        let service: Arc<dyn LanguageService> = Arc::new(HighlightService {
            highlights: Arc::clone(&highlights),
            calls: Arc::clone(&calls),
        });
        cx.update_window(window, |_, window, cx| {
            session.update(cx, |session, cx| {
                session
                    .open_file(&path, &vfs, window, cx)
                    .expect("打开 main.rs");
                assert!(session.attach_language_service_for_test(&path, "rust", service));
                let editor = session.active_tab().unwrap().editor().clone();
                editor.update(cx, |state, cx| state.set_selected_range(3..3, cx));
                session.request_document_highlights(cx);
            });
        })
        .expect("窗口更新");
        cx.run_until_parked();
        let ranges = cx.read(|cx| session.read(cx).document_highlight_ranges(&path, cx));
        assert_eq!(
            ranges.iter().filter(|range| **range == (3..6)).count(),
            2,
            "Write 高亮同时有填充与描边两层装饰"
        );
        assert!(ranges.contains(&(0..2)));
        assert_eq!(calls.lock().unwrap()[0], LineColumn::new(0, 3));

        // 编辑触发自动刷新（防抖后），空结果清空已有装饰。
        highlights.lock().unwrap().clear();
        cx.update_window(window, |_, window, cx| {
            let editor = session.read(cx).active_tab().unwrap().editor().clone();
            editor.update(cx, |state, cx| state.insert("x", window, cx));
        })
        .expect("编辑");
        cx.executor().advance_clock(Duration::from_millis(150));
        cx.run_until_parked();
        let ranges = cx.read(|cx| session.read(cx).document_highlight_ranges(&path, cx));
        assert!(ranges.is_empty());
        assert!(calls.lock().unwrap().len() >= 2, "编辑后应再次请求高亮");
        std::fs::remove_dir_all(&root).ok();
    }

    #[gpui_kit::test]
    fn signature_help_requests_on_demand_and_after_edit_debounce(cx: &mut TestAppContext) {
        use keyide_platform::language::{
            LanguageCapabilities, LanguageFuture, ParameterInformation, SignatureHelp,
            SignatureInformation,
        };
        use std::sync::Mutex;

        struct SignatureService {
            help: Arc<Mutex<Option<SignatureHelp>>>,
            calls: Arc<Mutex<usize>>,
        }
        impl LanguageService for SignatureService {
            fn capabilities(&self) -> LanguageCapabilities {
                LanguageCapabilities {
                    signature_help: true,
                    ..Default::default()
                }
            }
            fn signature_help(
                &self,
                _path: &Path,
                _position: LineColumn,
            ) -> LanguageFuture<Option<SignatureHelp>> {
                *self.calls.lock().unwrap() += 1;
                let help = self.help.lock().unwrap().clone();
                Box::pin(async move { Ok(help) })
            }
        }

        let root = temp_root("signature-help");
        let path = root.join("main.rs");
        std::fs::write(&path, "fn main() { add(1, 2); }\n").expect("写 main.rs");
        let config = root.join("config");
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入工程");
        });
        cx.run_until_parked();
        let project = cx.update(|cx| crate::kernel::project(cx).expect("工程").clone());
        let vfs = project.vfs().clone();
        let window = open_window(cx);
        let session = cx.update(|cx| cx.new(EditorSession::new));
        let help = SignatureHelp {
            signatures: vec![SignatureInformation {
                label: "fn add(left: i32, right: i32) -> i32".into(),
                documentation: Some("两数相加".into()),
                parameters: vec![
                    ParameterInformation {
                        label: "left: i32".into(),
                        documentation: None,
                    },
                    ParameterInformation {
                        label: "right: i32".into(),
                        documentation: None,
                    },
                ],
            }],
            active_signature: Some(0),
            active_parameter: Some(1),
        };
        let shared = Arc::new(Mutex::new(Some(help.clone())));
        let calls = Arc::new(Mutex::new(0usize));
        let service: Arc<dyn LanguageService> = Arc::new(SignatureService {
            help: Arc::clone(&shared),
            calls: Arc::clone(&calls),
        });
        cx.update_window(window, |_, window, cx| {
            session.update(cx, |session, cx| {
                session
                    .open_file(&path, &vfs, window, cx)
                    .expect("打开 main.rs");
                assert!(session.attach_language_service_for_test(&path, "rust", service));
                let editor = session.active_tab().unwrap().editor().clone();
                let offset = "fn main() { add(1, ".len();
                editor.update(cx, |state, cx| state.set_selected_range(offset..offset, cx));
                session.request_signature_help(cx);
            });
        })
        .expect("窗口更新");
        cx.run_until_parked();
        cx.read(|cx| {
            let view = session.read(cx).signature_help_view().expect("签名帮助");
            assert_eq!(view.help, help);
            assert_eq!(*calls.lock().unwrap(), 1);
        });

        // 输入变化经过防抖后再请求；服务器返回 None 时收起。
        *shared.lock().unwrap() = None;
        cx.update_window(window, |_, window, cx| {
            let editor = session.read(cx).active_tab().unwrap().editor().clone();
            editor.update(cx, |state, cx| state.insert("3", window, cx));
        })
        .expect("编辑");
        cx.executor().advance_clock(Duration::from_millis(120));
        cx.run_until_parked();
        cx.read(|cx| {
            assert!(
                session.read(cx).signature_help_view().is_none(),
                "返回 None 后参数弹层应收起"
            );
            assert!(*calls.lock().unwrap() >= 2);
        });

        // 再次返回签名后编辑触发弹层重新出现，hide 显式收起。
        *shared.lock().unwrap() = Some(help);
        cx.update_window(window, |_, window, cx| {
            let editor = session.read(cx).active_tab().unwrap().editor().clone();
            editor.update(cx, |state, cx| state.insert("4", window, cx));
        })
        .expect("编辑");
        cx.executor().advance_clock(Duration::from_millis(120));
        cx.run_until_parked();
        cx.update(|cx| {
            session.update(cx, |session, cx| {
                assert!(session.signature_help_view().is_some());
                session.hide_signature_help(cx);
                assert!(session.signature_help_view().is_none());
            });
        });
        std::fs::remove_dir_all(&root).ok();
    }

    #[gpui_kit::test]
    fn rename_prompt_validates_and_applies_cross_file_workspace_edit(cx: &mut TestAppContext) {
        use keyide_platform::language::{
            FileEdit, LanguageCapabilities, LanguageFuture, TextEdit, WorkspaceEdit,
        };
        use std::sync::Mutex;

        struct RenameService {
            prepare_range: TextRange,
            edit: WorkspaceEdit,
            prepare_calls: Arc<Mutex<Vec<(PathBuf, LineColumn)>>>,
            rename_calls: Arc<Mutex<Vec<(PathBuf, LineColumn, String)>>>,
            changes: Arc<Mutex<Vec<DocumentSnapshot>>>,
        }
        impl LanguageService for RenameService {
            fn capabilities(&self) -> LanguageCapabilities {
                LanguageCapabilities {
                    rename: true,
                    rename_prepare: true,
                    ..Default::default()
                }
            }
            fn change_document(&self, document: DocumentSnapshot) {
                self.changes.lock().unwrap().push(document);
            }
            fn prepare_rename(
                &self,
                path: &Path,
                position: LineColumn,
            ) -> LanguageFuture<Option<TextRange>> {
                self.prepare_calls
                    .lock()
                    .unwrap()
                    .push((path.to_path_buf(), position));
                let range = self.prepare_range;
                Box::pin(async move { Ok(Some(range)) })
            }
            fn rename(
                &self,
                path: &Path,
                position: LineColumn,
                new_name: &str,
            ) -> LanguageFuture<WorkspaceEdit> {
                self.rename_calls.lock().unwrap().push((
                    path.to_path_buf(),
                    position,
                    new_name.to_string(),
                ));
                let edit = self.edit.clone();
                Box::pin(async move { Ok(edit) })
            }
        }

        let root = temp_root("rename");
        let a = root.join("a.rs");
        let b = root.join("b.rs");
        let c = root.join("c.rs");
        let a_text = "fn old_name() {}\nfn main() { old_name(); }\n";
        let b_text = "fn old_name() {}\n";
        let c_text = "fn old_name() {}\n";
        std::fs::write(&a, a_text).expect("写 a");
        std::fs::write(&b, b_text).expect("写 b");
        std::fs::write(&c, c_text).expect("写 c");
        let config = root.join("config");
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入工程");
        });
        cx.run_until_parked();
        let project = cx.update(|cx| crate::kernel::project(cx).expect("工程").clone());
        let vfs = project.vfs().clone();
        let window = open_window(cx);
        let session = cx
            .update_window(window, |_, _, cx| cx.new(EditorSession::new))
            .expect("在窗口中创建会话");
        let old_first = a_text.find("old_name").unwrap();
        let old_second = a_text.rfind("old_name").unwrap();
        let b_old = b_text.find("old_name").unwrap();
        let c_old = c_text.find("old_name").unwrap();
        let edit = WorkspaceEdit {
            changes: vec![
                FileEdit {
                    path: a.clone(),
                    edits: vec![
                        TextEdit {
                            range: TextRange::new(
                                language::byte_offset_to_line_column(a_text, old_first),
                                language::byte_offset_to_line_column(a_text, old_first + 8),
                            ),
                            new_text: "renamed".into(),
                        },
                        TextEdit {
                            range: TextRange::new(
                                language::byte_offset_to_line_column(a_text, old_second),
                                language::byte_offset_to_line_column(a_text, old_second + 8),
                            ),
                            new_text: "renamed".into(),
                        },
                    ],
                },
                FileEdit {
                    path: b.clone(),
                    edits: vec![TextEdit {
                        range: TextRange::new(
                            language::byte_offset_to_line_column(b_text, b_old),
                            language::byte_offset_to_line_column(b_text, b_old + 8),
                        ),
                        new_text: "renamed".into(),
                    }],
                },
                FileEdit {
                    path: c.clone(),
                    edits: vec![TextEdit {
                        range: TextRange::new(
                            language::byte_offset_to_line_column(c_text, c_old),
                            language::byte_offset_to_line_column(c_text, c_old + 8),
                        ),
                        new_text: "renamed".into(),
                    }],
                },
            ],
        };
        let prepare_calls = Arc::new(Mutex::new(Vec::new()));
        let rename_calls = Arc::new(Mutex::new(Vec::new()));
        let changes = Arc::new(Mutex::new(Vec::new()));
        let service: Arc<dyn LanguageService> = Arc::new(RenameService {
            prepare_range: TextRange::new(
                language::byte_offset_to_line_column(a_text, old_first),
                language::byte_offset_to_line_column(a_text, old_first + 8),
            ),
            edit,
            prepare_calls: Arc::clone(&prepare_calls),
            rename_calls: Arc::clone(&rename_calls),
            changes: Arc::clone(&changes),
        });
        cx.update_window(window, |_, window, cx| {
            session.update(cx, |session, cx| {
                session.open_file(&a, &vfs, window, cx).expect("打开 a");
                session.open_file(&b, &vfs, window, cx).expect("打开 b");
                // 回到 a 并在符号上放置光标。
                let a_index = session.open_index(&a).expect("a 标签");
                session.set_active(a_index, cx);
                let editor = session.active_tab().unwrap().editor().clone();
                editor.update(cx, |state, cx| {
                    state.set_selected_range(old_first..old_first, cx)
                });
                assert!(session.attach_language_service_for_test(&a, "rust", service.clone()));
                assert!(session.attach_language_service_for_test(&b, "rust", service.clone()));
                assert!(session.begin_rename(window, cx));
            });
        })
        .expect("开始重命名");
        cx.run_until_parked();
        cx.update_window(window, |_, window, cx| window.render_frame(cx))
            .expect("刷新窗口任务");
        let prompt = cx.read(|cx| {
            let prompt = session.read(cx).rename_prompt_view().expect("重命名弹层");
            assert_eq!(prompt.original_name, "old_name");
            assert_eq!(prompt.input.read(cx).value().as_ref(), "old_name");
            assert_eq!(prompt.source, FeatureSource::Lsp);
            prompt
        });
        assert_eq!(prepare_calls.lock().unwrap().len(), 1);

        // 空名称校验保留弹层并显示错误。
        cx.update_window(window, |_, window, cx| {
            prompt
                .input
                .update(cx, |input, cx| input.set_value("   ", window, cx));
            session.update(cx, |session, cx| session.confirm_rename(window, cx));
        })
        .expect("空名校验");
        cx.read(|cx| {
            let prompt = session.read(cx).rename_prompt_view().expect("弹层仍在");
            assert_eq!(prompt.error.as_deref(), Some("新名称不能为空"));
        });

        // 填写新名称并确认跨文件应用。
        cx.update_window(window, |_, window, cx| {
            prompt
                .input
                .update(cx, |input, cx| input.set_value("renamed", window, cx));
            session.update(cx, |session, cx| session.confirm_rename(window, cx));
        })
        .expect("确认重命名");
        cx.run_until_parked();
        cx.update_window(window, |_, window, cx| window.render_frame(cx))
            .expect("刷新窗口任务");
        // 文档变更触发 120ms 节流后的增量 didChange 同步。
        cx.executor().advance_clock(Duration::from_millis(180));
        cx.run_until_parked();
        cx.read(|cx| {
            let session = session.read(cx);
            assert!(session.rename_prompt_view().is_none());
            assert_eq!(
                session
                    .tabs()
                    .iter()
                    .find(|tab| tab.path() == a)
                    .unwrap()
                    .text(),
                "fn renamed() {}\nfn main() { renamed(); }\n"
            );
            assert_eq!(
                session
                    .tabs()
                    .iter()
                    .find(|tab| tab.path() == b)
                    .unwrap()
                    .text(),
                "fn renamed() {}\n"
            );
            assert!(
                session.tabs().iter().all(|tab| tab.path() != c),
                "未打开的 c.rs 不应被自动加标签"
            );
            let calls = rename_calls.lock().unwrap();
            assert_eq!(calls.len(), 1);
            assert_eq!(calls[0].0, a);
            assert_eq!(calls[0].2, "renamed");
        });
        assert_eq!(
            std::fs::read_to_string(&c).expect("读回未打开的 c.rs"),
            "fn renamed() {}\n",
            "未打开文件应直接经 VFS 落盘"
        );
        assert!(
            changes
                .lock()
                .unwrap()
                .iter()
                .any(|snapshot| snapshot.path == a && snapshot.text.contains("renamed")),
            "跨文件编辑后 Document 变更应触发 LSP change_document 同步"
        );
        // 光标应映射到重命名后的标识符末尾附近，而不是被重置到 0。
        cx.update_window(window, |_, _, cx| {
            let editor = session.read(cx).active_tab().unwrap().editor().clone();
            let caret = editor.read(cx).selected_range().start;
            assert!(caret > 0, "重命名后光标应保留在符号位置");
        })
        .expect("读取光标");
        std::fs::remove_dir_all(&root).ok();
    }

    #[gpui_kit::test]
    fn opening_a_non_text_or_missing_file_reports_an_error_and_adds_no_tab(
        cx: &mut TestAppContext,
    ) {
        let root = temp_root("errors");
        let binary = root.join("data.bin");
        std::fs::write(&binary, [0u8, 1, 2, 0]).expect("写二进制");
        let app = Application::new(root.join("config"));
        let project = app.open_folder(&root).expect("打开文件夹");
        let vfs = project.vfs().clone();

        let window = open_window(cx);
        let session = cx.update(|cx| cx.new(EditorSession::new));
        cx.update_window(window, |_, window, cx| {
            session.update(cx, |session, cx| {
                assert!(session.open_file(&binary, &vfs, window, cx).is_err());
                assert!(
                    session
                        .open_file(&root.join("missing.txt"), &vfs, window, cx)
                        .is_err()
                );
                assert!(session.tabs().is_empty());
            });
        })
        .expect("窗口更新");
        std::fs::remove_dir_all(&root).ok();
    }

    #[gpui_kit::test]
    fn psi_rename_fallback_edits_open_and_workspace_files_without_lsp(cx: &mut TestAppContext) {
        let root = temp_root("psi-rename");
        let src = root.join("src");
        std::fs::create_dir_all(&src).expect("建 src");
        let lib = src.join("lib.rs");
        let main = src.join("main.rs");
        let lib_src = "pub fn helper(x: i32) -> i32 {\n    x + 1\n}\n";
        let main_src = "fn main() {\n    let value = helper(1);\n}\n";
        std::fs::write(&lib, lib_src).expect("写 lib.rs");
        std::fs::write(&main, main_src).expect("写 main.rs");
        let config = root.join("config");
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入工程");
        });
        cx.run_until_parked();
        let project = cx.update(|cx| crate::kernel::project(cx).expect("工程").clone());
        assert!(project.index().update_file_text(&lib, lib_src));
        assert!(project.index().update_file_text(&main, main_src));
        assert_eq!(
            project.psi().lookup_stubs("helper", "rust").len(),
            1,
            "索引构建应填充 PSI stub 索引"
        );
        let helper_probe = main_src.find("helper").expect("helper probe");
        assert!(
            project
                .psi()
                .prepare_rename_at(&main, "rust", main_src, helper_probe, &CancelToken::new())
                .expect("prepare_rename_at 应成功")
                .is_some(),
            "PSI 应能在 helper 处预备重命名"
        );
        let vfs = project.vfs().clone();
        let window: AnyWindowHandle = cx.open_window(size(px(800.), px(600.)), |_, _| Host).into();
        let session = cx
            .update_window(window, |_, _, cx| cx.new(EditorSession::new))
            .expect("在窗口中创建会话");
        let helper_offset = main_src.find("helper").expect("helper 偏移");

        cx.update_window(window, |_, window, cx| {
            session.update(cx, |session, cx| {
                assert_eq!(
                    session
                        .psi
                        .as_ref()
                        .map(|psi| psi.lookup_stubs("helper", "rust").len()),
                    Some(1),
                    "会话 PSI 服务应与工程共享 Stub 索引"
                );
                session
                    .open_file(&main, &vfs, window, cx)
                    .expect("打开 main.rs");
                let editor = session.active_tab().expect("活动标签").editor().clone();
                assert!(
                    editor.read(cx).lsp().definition_provider.is_some(),
                    "无 LSP 时也应安装 PSI 定义跳转 provider"
                );
                editor.update(cx, |state, cx| {
                    state.set_selected_range(helper_offset..helper_offset + 6, cx);
                });
                assert!(session.begin_rename(window, cx));
            });
        })
        .expect("窗口更新");
        cx.run_until_parked();
        cx.update_window(window, |_, window, cx| window.render_frame(cx))
            .expect("刷新窗口");
        cx.run_until_parked();
        cx.update_window(window, |_, window, cx| {
            let view = session
                .read(cx)
                .rename_prompt_view()
                .expect("PSI 重命名弹层");
            assert_eq!(view.original_name, "helper");
            assert_eq!(view.source, FeatureSource::Psi);
            let input = view.input.clone();
            input.update(cx, |input, cx| input.set_value("renamed", window, cx));
            session.update(cx, |session, cx| session.confirm_rename(window, cx));
        })
        .expect("确认重命名");
        cx.run_until_parked();

        cx.read(|cx| {
            assert!(
                session.read(cx).rename_prompt_view().is_none(),
                "PSI 重命名后弹层应关闭"
            );
            let tab = session.read(cx).active_tab().expect("活动标签");
            assert!(tab.text().contains("renamed(1)"), "{}", tab.text());
            assert!(!tab.text().contains("helper"));
            assert!(tab.is_dirty());
        });
        let disk_lib = std::fs::read_to_string(&lib).expect("读回 lib.rs");
        assert!(disk_lib.contains("pub fn renamed("), "{disk_lib}");
        assert!(!disk_lib.contains("helper"));
        std::fs::remove_dir_all(&root).ok();
    }

    #[gpui_kit::test]
    fn psi_highlight_usages_fallback_when_lsp_unavailable(cx: &mut TestAppContext) {
        let root = temp_root("psi-highlight");
        let path = root.join("main.rs");
        let source = "fn helper() {}\nfn main() {\n    helper();\n}\n";
        std::fs::write(&path, source).expect("写 main.rs");
        let config = root.join("config");
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入工程");
        });
        cx.run_until_parked();
        let project = cx.update(|cx| crate::kernel::project(cx).expect("工程").clone());
        let vfs = project.vfs().clone();
        let window = open_window(cx);
        let session = cx.update(|cx| cx.new(EditorSession::new));
        let declaration_offset = source.find("helper").expect("声明偏移");
        let call_offset = source.rfind("helper").expect("调用偏移");
        cx.update_window(window, |_, window, cx| {
            session.update(cx, |session, cx| {
                session
                    .open_file(&path, &vfs, window, cx)
                    .expect("打开 main.rs");
                let editor = session.active_tab().expect("活动标签").editor().clone();
                editor.update(cx, |state, cx| {
                    state.set_selected_range(call_offset..call_offset + 6, cx);
                });
                session.request_document_highlights(cx);
            });
        })
        .expect("窗口更新");
        cx.run_until_parked();
        let ranges = cx.read(|cx| session.read(cx).document_highlight_ranges(&path, cx));
        assert!(
            ranges
                .iter()
                .any(|range| range.start == declaration_offset
                    && range.end == declaration_offset + 6),
            "PSI 引用回退应包含声明高亮: {ranges:?}"
        );
        assert!(
            ranges
                .iter()
                .any(|range| range.start == call_offset && range.end == call_offset + 6),
            "PSI 引用回退应包含调用高亮: {ranges:?}"
        );
        std::fs::remove_dir_all(&root).ok();
    }

    #[gpui_kit::test]
    fn psi_syntax_diagnostics_merge_with_lsp_and_survive_lsp_clear(cx: &mut TestAppContext) {
        use keyide_platform::language::{Diagnostic as PlatformDiagnostic, DiagnosticSeverity};

        let root = temp_root("psi-diagnostics-merge");
        let path = root.join("main.rs");
        let source = "fn main( {\n    let x = 1;\n}\n// line four\n// line five\n// line six\n";
        std::fs::write(&path, source).expect("写 broken Rust");
        let config = root.join("config");
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入工程");
        });
        cx.run_until_parked();
        let project = cx.update(|cx| crate::kernel::project(cx).expect("工程").clone());
        let vfs = project.vfs().clone();
        let window: AnyWindowHandle = cx.open_window(size(px(800.), px(600.)), |_, _| Host).into();
        let session = cx
            .update_window(window, |_, window, cx| {
                let session = cx.new(EditorSession::new);
                session.update(cx, |session, cx| {
                    session
                        .open_file(&path, &vfs, window, cx)
                        .expect("打开 broken main.rs");
                });
                session
            })
            .expect("窗口更新");
        cx.run_until_parked();

        let psi_diags = cx.read(|cx| session.read(cx).diagnostics_for_path(&path));
        assert!(!psi_diags.is_empty(), "PSI 语法错误应即时可见");
        assert!(
            psi_diags
                .iter()
                .all(|diagnostic| diagnostic.source.as_deref() == Some("keyide.psi"))
        );
        cx.read(|cx| {
            let editor_diags = session.read(cx).tabs()[0]
                .editor()
                .read(cx)
                .diagnostics()
                .expect("编辑器诊断集");
            assert_eq!(editor_diags.len(), psi_diags.len());
        });

        let colliding_range = psi_diags[0].range;
        let mut extra_range =
            keyide_platform::language::TextRange::new(LineColumn::new(1, 0), LineColumn::new(1, 1));
        for line in (1..source.lines().count() as u32).rev() {
            let candidate = keyide_platform::language::TextRange::new(
                LineColumn::new(line, 0),
                LineColumn::new(line, 1),
            );
            if !psi_diags
                .iter()
                .any(|diagnostic| diagnostic.range == candidate)
            {
                extra_range = candidate;
                break;
            }
        }
        let lsp = vec![
            PlatformDiagnostic {
                range: colliding_range,
                severity: DiagnosticSeverity::Error,
                message: "lsp duplicate".into(),
                source: Some("rust-analyzer".into()),
                code: Some("E0001".into()),
            },
            PlatformDiagnostic {
                range: extra_range,
                severity: DiagnosticSeverity::Warning,
                message: "lsp extra".into(),
                source: Some("rust-analyzer".into()),
                code: None,
            },
        ];
        cx.update(|cx| {
            session.update(cx, |session, cx| {
                session.apply_diagnostics(&path, &lsp, cx);
            });
        });
        cx.run_until_parked();
        let merged = cx.read(|cx| session.read(cx).diagnostics_for_path(&path));
        assert_eq!(
            merged.len(),
            psi_diags.len() + 1,
            "同范围 PSI 诊断被 LSP 覆盖且保留 LSP 额外诊断: {merged:?}"
        );
        assert!(
            !merged
                .iter()
                .any(|diagnostic| diagnostic.range == colliding_range
                    && diagnostic.source.as_deref() == Some("keyide.psi"))
        );
        assert!(merged.iter().any(|diagnostic| {
            diagnostic.message == "lsp duplicate"
                && diagnostic.source.as_deref() == Some("rust-analyzer")
        }));
        assert!(merged.iter().any(|diagnostic| {
            diagnostic.message == "lsp extra"
                && diagnostic.source.as_deref() == Some("rust-analyzer")
        }));
        cx.read(|cx| {
            assert_eq!(session.read(cx).all_diagnostics().len(), merged.len());
            let editor_diags = session.read(cx).tabs()[0]
                .editor()
                .read(cx)
                .diagnostics()
                .expect("编辑器诊断集");
            assert_eq!(editor_diags.len(), merged.len());
        });

        // LSP 清空诊断后，PSI 语法诊断立即恢复可见。
        cx.update(|cx| {
            session.update(cx, |session, cx| {
                session.apply_diagnostics(&path, &[], cx);
            });
        });
        cx.run_until_parked();
        let restored = cx.read(|cx| session.read(cx).diagnostics_for_path(&path));
        assert_eq!(restored, psi_diags, "LSP 清空不应丢失 PSI 诊断");
        std::fs::remove_dir_all(&root).ok();
    }
}
