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
    EditorState, GutterDecoration, GutterDecorationCollection, InputEvent, Rope,
};
use gpui_kit::{App, AppContext as _, Context, Entity, Hsla, Subscription, Task, Window};
use keyide_platform::document::{
    DocumentEvent, DocumentEventKind, DocumentHandle, DocumentService, SavePolicy,
};
use keyide_platform::language::{
    Diagnostic as PlatformDiagnostic, DocumentSnapshot, LanguageService, SyntaxSnapshot, TextRange,
};
use keyide_platform::vfs::VfsService;

use crate::language;

/// 编辑输入到 LSP didChange 的节流窗口（实际同步进一步由 LSP 端协商的 full/incremental 决定）。
const LANGUAGE_SYNC_DEBOUNCE: Duration = Duration::from_millis(120);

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
    next_id: u64,
    tabs: Vec<EditorTab>,
    active: Option<usize>,
    recent_files: Vec<PathBuf>,
    restoring_session: bool,
    documents: Option<DocumentService>,
    _document_events_task: Option<Task<()>>,
}

impl EditorSession {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let documents = crate::kernel::project(cx).map(|project| project.documents().clone());
        let mut session = Self {
            next_id: 0,
            tabs: Vec::new(),
            active: None,
            recent_files: Vec::new(),
            restoring_session: false,
            documents,
            _document_events_task: None,
        };
        session.ensure_document_events(cx);
        session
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

    /// 后台解析 Tree-sitter 快照：大文件/长行跳过；任务可取消，结果按文档版本丢弃陈旧项。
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
            editor.update(cx, |state, cx| state.refresh(cx));
            cx.notify();
            return;
        }
        let language_for_task = language.clone();
        let task = cx.spawn(async move |weak, cx| {
            let parse = cx.background_executor().spawn(async move {
                keyide_platform::language::SyntaxEngine::parse(&language_for_task, &text)
            });
            let result = parse.await;
            let _ = weak.update(cx, |session, cx| {
                let Some(tab) = session.tabs.iter_mut().find(|tab| tab.id == tab_id) else {
                    return;
                };
                if tab.document.borrow().version() != version {
                    return;
                }
                match result {
                    Ok(snapshot) => {
                        *tab.syntax.borrow_mut() = snapshot;
                    }
                    Err(keyide_platform::language::SyntaxError::UnsupportedLanguage(_)) => {}
                    Err(err) => {
                        crate::debug_log::warn_with_fields(
                            "后台语法解析失败",
                            [("file", tab.name.as_str()), ("error", &err.to_string())],
                        );
                    }
                }
                let editor = tab.editor.clone();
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
        let (language_id, text, version, editor) = {
            let tab = &self.tabs[index];
            (
                tab.language_id.clone().unwrap_or_default(),
                tab.text(),
                i64::try_from(tab.document.borrow().version()).unwrap_or(i64::MAX),
                tab.editor.clone(),
            )
        };
        self.tabs[index].language_service = Some(service.clone());
        service.open_document(DocumentSnapshot::new(path, language_id, version, text));
        let weak = cx.weak_entity();
        language::providers::install(&editor, path, service, weak, cx);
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
        let Some(project) = crate::kernel::project(cx) else {
            return;
        };
        let tabs = self.session_tabs();
        if let Err(err) =
            crate::settings_schema::save_editor_session(project, &tabs, &self.recent_files)
        {
            crate::debug_log::error(format!("保存编辑器会话失败: {err}"));
        }
    }

    /// 从当前工程会话状态恢复打开标签与最近文件；缺失文件跳过并保留其它标签。
    pub fn restore_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = crate::kernel::project(cx).cloned() else {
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
            self.active = Some(index);
            self.remember_recent(path);
            if let Some(tab) = self.tabs.get(index) {
                let editor = tab.editor.clone();
                editor.update(cx, |state, cx| state.focus(window, cx));
            }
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
        let language_id = descriptor.as_ref().map(|descriptor| descriptor.id.clone());
        let syntax_language = descriptor
            .as_ref()
            .and_then(|descriptor| descriptor.syntax_language.clone());
        let language_service = if let Some(descriptor) = descriptor
            .as_ref()
            .filter(|descriptor| descriptor.has_servers())
        {
            match crate::workspace_session::language(cx) {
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
        if let Some(service) = language_service.clone() {
            let weak_session = cx.weak_entity();
            language::providers::install(&editor, path, service.clone(), weak_session, cx);
            service.open_document(DocumentSnapshot::new(
                path,
                language_id.clone().unwrap_or_default(),
                initial_version,
                initial_text,
            ));
        }
        let id = self.next_id;
        self.next_id += 1;
        let documents_for_change = documents.clone();
        let path_for_change = path.to_path_buf();
        let subscription = cx.subscribe(
            &editor,
            move |_session: &mut EditorSession,
                  source: Entity<EditorState>,
                  event: &InputEvent,
                  cx: &mut Context<EditorSession>| {
                if !matches!(event, InputEvent::Change) {
                    return;
                }
                let text = source.read(cx).value().to_string();
                // 编辑器只写共享 Document；后台语法解析与 LSP 同步由 Document 事件驱动。
                if documents_for_change
                    .set_text(&path_for_change, text)
                    .unwrap_or(false)
                {
                    cx.notify();
                }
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
            self.save_session(cx);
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
            if let Some(documents) = &self.documents
                && !released.contains(&tab.path)
            {
                documents.close(&tab.path);
                released.push(tab.path);
            }
        }
        self.active = None;
        cx.notify();
    }

    /// 把 LSP `publishDiagnostics` 的结果写进对应标签的 `EditorState` 诊断集。
    pub fn apply_diagnostics(
        &mut self,
        path: &Path,
        diagnostics: &[PlatformDiagnostic],
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.tabs.iter().find(|tab| tab.path == path) else {
            return;
        };
        let text = tab.text();
        let editor = tab.editor.clone();
        editor.update(cx, |state, cx| {
            let rope = Rope::from(text.as_str());
            let Some(set) = state.diagnostics_mut() else {
                return;
            };
            set.reset(&rope);
            set.extend(language::providers::editor_diagnostics(&text, diagnostics));
            cx.notify();
        });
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
}
