use super::*;
use keyide_platform::document::WorkspaceEditGuard;
use keyide_platform::language::{DocumentSnapshot, WorkspaceEdit};

const STALE_RENAME: &str = "文件内容已更改，请重新发起重命名";

fn rope_matches(rope: &Rope, text: &str) -> bool {
    if rope.len() != text.len() {
        return false;
    }
    let mut rest = text.as_bytes();
    rope.chunks().all(|chunk| {
        if let Some(next) = rest.strip_prefix(chunk.as_bytes()) {
            rest = next;
            true
        } else {
            false
        }
    })
}

fn caret_location(text: &Rope, offset: usize) -> (usize, usize) {
    let point = text.offset_to_point(offset);
    (point.row, point.column)
}

fn caret_offset(text: &Rope, (line, column): (usize, usize)) -> usize {
    let line = line.min(text.lines_len().saturating_sub(1));
    let offset = text.line_start_offset(line) + column.min(text.line_len(line));
    text.char_to_byte_idx(text.byte_to_char_idx(offset))
}

pub(super) struct LanguageBinding {
    pub(super) service: Arc<dyn LanguageService>,
    language_id: String,
    version: Cell<Option<u64>>,
}

impl LanguageBinding {
    pub(super) fn for_document(
        document: &DocumentHandle,
        language_id: &str,
        service: Arc<dyn LanguageService>,
    ) -> Rc<Self> {
        DOCUMENT_VIEWS.with_borrow_mut(|views| {
            let views = views.entry(Rc::as_ptr(document)).or_default();
            views
                .language_bindings
                .retain(|binding| binding.strong_count() != 0);
            if let Some(binding) = views
                .language_bindings
                .iter()
                .filter_map(Weak::upgrade)
                .find(|binding| Arc::ptr_eq(&binding.service, &service))
            {
                return binding;
            }
            let binding = Rc::new(Self {
                service,
                language_id: language_id.to_owned(),
                version: Cell::new(None),
            });
            views.language_bindings.push(Rc::downgrade(&binding));
            binding
        })
    }

    fn snapshot(&self, handle: &DocumentHandle) -> Option<DocumentSnapshot> {
        let document = handle.borrow();
        let version = document.version();
        if self.version.get().is_some_and(|sent| sent >= version) {
            return None;
        }
        self.version.set(Some(version));
        Some(language_snapshot(&document, &self.language_id))
    }

    pub(super) fn open(&self, handle: &DocumentHandle) {
        if self.version.get().is_some() {
            self.sync(handle);
        } else if let Some(snapshot) = self.snapshot(handle) {
            self.service.open_document(snapshot);
        }
    }

    pub(super) fn sync(&self, handle: &DocumentHandle) {
        if let Some(snapshot) = self.snapshot(handle) {
            self.service.change_document(snapshot);
        }
    }
}

fn language_snapshot(document: &Document, language_id: &str) -> DocumentSnapshot {
    DocumentSnapshot::new(
        document.path(),
        language_id,
        i64::try_from(document.version()).unwrap_or(i64::MAX),
        document.text().to_owned(),
    )
}

impl EditorSession {
    /// Flush the actual shared buffers, not a possibly stale editor view, before a request.
    pub fn sync_language_documents(
        &self,
        source: &Path,
        service: &Arc<dyn LanguageService>,
    ) -> Result<(), String> {
        let documents = self.documents.as_ref().ok_or("没有可用的文档服务")?;
        let source = documents
            .get(source)
            .ok_or("源文件已关闭，请重新发起操作")?;
        let mut source_synced = false;
        for document in documents.documents() {
            DOCUMENT_VIEWS.with_borrow(|views| {
                let Some(views) = views.get(&Rc::as_ptr(&document)) else {
                    return;
                };
                for binding in views.language_bindings.iter().filter_map(Weak::upgrade) {
                    binding.sync(&document);
                    if Rc::ptr_eq(&document, &source) && Arc::ptr_eq(&binding.service, service) {
                        source_synced = true;
                    }
                }
            });
        }
        if !source_synced {
            let snapshot = {
                let source = source.borrow();
                let language_id = self
                    .open_index(source.path())
                    .and_then(|index| self.tabs[index].language_id())
                    .unwrap_or_default();
                language_snapshot(&source, language_id)
            };
            service.change_document(snapshot);
        }
        Ok(())
    }

    pub fn begin_workspace_edit(
        &self,
        source: &Path,
        _cx: &App,
    ) -> Result<WorkspaceEditGuard, String> {
        let documents = self.documents.as_ref().ok_or("没有可用的文档服务")?;
        if let Some(index) = self.open_index(source)
            && !documents
                .get(source)
                .is_some_and(|handle| Rc::ptr_eq(&handle, &self.tabs[index].document))
        {
            return Err("源文件不属于当前文档服务，请重新打开文件".into());
        }
        documents
            .begin_workspace_edit(self.project.as_ref().and_then(Project::root), source)
            .map_err(|error| error.to_string())
    }

    /// Commit through the shared document service. Other windows project its events independently.
    pub fn apply_workspace_edit(
        &mut self,
        guard: &WorkspaceEditGuard,
        edit: &WorkspaceEdit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<usize, String> {
        let documents = self.documents.as_ref().ok_or("没有可用的文档服务")?;
        let count = documents
            .apply_workspace_edit(guard, edit)
            .map_err(|error| error.to_string())?;
        if count != 0 {
            self.project_window_documents(window, cx);
        }
        Ok(count)
    }

    pub fn undo_workspace_edit(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<usize, String> {
        let documents = self.documents.as_ref().ok_or("没有可用的文档服务")?;
        let count = documents
            .undo_workspace_edit()
            .map_err(|error| error.to_string())?;
        if count != 0 {
            self.project_window_documents(window, cx);
        }
        Ok(count)
    }

    fn project_window_documents(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let window_id = window.window_handle().window_id();
        for index in 0..self.tabs.len() {
            if self.tabs[index].window.window_id() == window_id {
                self.project_tab_document(index, window, cx);
            }
        }
        cx.notify();
    }

    pub(super) fn project_tab_document(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tab = &mut self.tabs[index];
        let document = tab.document.borrow();
        let version = document.version();
        if tab.projected_version == version {
            return;
        }
        let editor_text = tab.editor.read(cx).text();
        if rope_matches(editor_text, document.text()) {
            tab.projected_text = editor_text.clone();
            tab.projected_version = version;
            drop(document);
            self.clear_stale_push_diagnostics(index, cx);
            return;
        }
        let text = document.text().to_owned();
        drop(document);
        if let Some(collection) = tab.highlight_collection.take() {
            collection.dispose(cx);
        }
        tab.highlight_task = None;
        tab.highlight_generation = tab.highlight_generation.wrapping_add(1);
        tab.projected_text = tab.editor.update(cx, |state, cx| {
            let range = state.selected_range();
            let start = caret_location(state.text(), range.start);
            let end = caret_location(state.text(), range.end);
            // Old local undo ranges no longer refer to this snapshot. The project owns
            // the undo step for this change; subsequent typing starts a fresh local history.
            state.set_value(text, window, cx);
            let start = caret_offset(state.text(), start);
            let end = caret_offset(state.text(), end);
            state.set_selected_range(start..end, cx);
            state.refresh(cx);
            state.text().clone()
        });
        tab.projected_version = version;
        let had_diagnostics = !tab.merged_diagnostics.is_empty();
        if !self.clear_stale_push_diagnostics(index, cx) && had_diagnostics {
            self.refresh_diagnostics(index, cx);
        }
        if self.active == Some(index) {
            self.hide_signature_help(cx);
            self.schedule_document_highlights(index, Duration::ZERO, cx);
        }
    }

    pub(super) fn write_editor_change(
        &mut self,
        tab_id: u64,
        source: &Entity<EditorState>,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self.tabs.iter().position(|tab| tab.id == tab_id) else {
            return;
        };
        let tab = &mut self.tabs[index];
        let document = tab.document.borrow();
        // A delayed input event from a stale sibling view must not undo a committed edit.
        // A save can change the version without changing the text on which the input was based.
        if document.version() != tab.projected_version
            && !rope_matches(&tab.projected_text, document.text())
        {
            return;
        }
        let editor_text = source.read(cx).text();
        if rope_matches(editor_text, document.text()) {
            return;
        }
        drop(document);
        if !matches!(
            tab.documents.set_text(&tab.path, editor_text.to_string()),
            Ok(true)
        ) {
            return;
        }
        tab.projected_version = tab.document.borrow().version();
        tab.projected_text = editor_text.clone();
        let path = tab.path.clone();
        self.clear_stale_push_diagnostics(index, cx);
        cx.notify();
        self.on_editor_content_changed(&path, cx);
    }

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

    fn rename_router(&self, tab: &EditorTab) -> LanguageFeatureRouter {
        let syntax_language = tab.syntax_language.clone().unwrap_or_default();
        let psi = self
            .psi
            .clone()
            .filter(|psi| psi.supports(&syntax_language));
        LanguageFeatureRouter::new(tab.language_service().cloned(), psi, syntax_language)
    }

    fn rename_tab(&self, tab_id: u64, version: u64) -> Option<&EditorTab> {
        self.active_tab()
            .filter(|tab| tab.id == tab_id && tab.document.borrow().version() == version)
    }

    /// `Shift+F6`: prepare a symbol rename against the current source snapshot.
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
        self.project_tab_document(index, window, cx);
        let tab = &self.tabs[index];
        let document = tab.document.borrow();
        let text = document.text();
        let cursor = tab.editor.read(cx).cursor().min(text.len());
        let Some(range) = identifier_range_at(text, cursor) else {
            self.host
                .notify_warning(window, cx, LANGUAGE_GROUP, "光标不在可重命名的符号上", None);
            return false;
        };
        let offset = if range.contains(&cursor) {
            cursor
        } else {
            range.start
        };
        let version = document.version();
        drop(document);
        let tab_id = tab.id;
        let router = self.rename_router(tab);
        if router.decision(LanguageFeature::Rename).primary.is_none() {
            let message = if tab.language_service().is_some() {
                "当前语言服务器不支持重命名"
            } else {
                "当前文件没有可用的语言服务器，无法重命名"
            };
            self.host
                .notify_warning(window, cx, LANGUAGE_GROUP, message, None);
            return false;
        }
        if let Some(service) = tab.language_service()
            && let Err(error) = self.sync_language_documents(&tab.path, service)
        {
            self.host
                .notify_warning(window, cx, LANGUAGE_GROUP, &error, None);
            return false;
        }
        let path = tab.path.clone();
        let text = tab.text();
        if self.rename.take().is_some() {
            self.focus_editor_tab(tab_id, window, cx);
            cx.notify();
        }
        let host = self.host.clone();
        self.rename_prepare_task = Some(cx.spawn_in(window, async move |weak, cx| {
            let timer = cx.background_executor().timer(router.timeout());
            let routed = router
                .prepare_rename(&path, &text, offset, version, timer, &CancelToken::new())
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
            let _ = weak.update_in(cx, |session, window, cx| {
                if session.active_tab_id() != Some(tab_id) {
                    return;
                }
                if session.rename_tab(tab_id, version).is_none() {
                    host.notify_warning(window, cx, LANGUAGE_GROUP, STALE_RENAME, None);
                    return;
                }
                if let Some(range) = routed.value {
                    let start = line_column_to_byte_offset(&text, range.start);
                    let end = line_column_to_byte_offset(&text, range.end).max(start);
                    let name = text.get(start..end).unwrap_or("").trim();
                    if name.is_empty() {
                        host.notify_warning(
                            window,
                            cx,
                            LANGUAGE_GROUP,
                            "重命名返回了无效符号范围",
                            None,
                        );
                        return;
                    }
                    session.open_rename_prompt(
                        RenamePromptTarget {
                            tab_id,
                            path,
                            offset,
                            version,
                            source: routed.meta.source,
                            name,
                        },
                        window,
                        cx,
                    );
                } else {
                    let message = match (routed.meta.source, routed.meta.degraded_reason) {
                        (FeatureSource::Lsp, Some(reason)) => format!("重命名准备失败：{reason}"),
                        _ => "当前位置没有可重命名的符号".to_string(),
                    };
                    host.notify_warning(window, cx, LANGUAGE_GROUP, &message, None);
                }
            });
        }));
        true
    }

    fn open_rename_prompt(
        &mut self,
        target: RenamePromptTarget<'_>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.hide_signature_help(cx);
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(target.name)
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
            tab_id: target.tab_id,
            path: target.path,
            offset: target.offset,
            original_name: target.name.to_string(),
            source: target.source,
            document_version: target.version,
            input,
            pending: false,
            error: None,
            _subscription: subscription,
            _task: None,
        });
        cx.notify();
    }

    pub fn confirm_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(prompt) = self.rename.as_ref() else {
            return;
        };
        if prompt.pending {
            return;
        }
        let new_name = prompt.input.read(cx).value().trim().to_string();
        if new_name.is_empty() {
            self.reject_rename("新名称不能为空".into(), cx);
            return;
        }
        if new_name == prompt.original_name {
            self.cancel_rename(window, cx);
            return;
        }
        let (tab_id, version) = (prompt.tab_id, prompt.document_version);
        let offset = prompt.offset;
        let path = prompt.path.clone();
        let request = (|| {
            let tab = self.rename_tab(tab_id, version).ok_or(STALE_RENAME)?;
            if let Some(service) = tab.language_service() {
                self.sync_language_documents(&path, service)?;
            }
            let guard = self.begin_workspace_edit(&path, cx)?;
            Ok::<_, String>((self.rename_router(tab), tab.text(), guard))
        })();
        let (router, text, guard) = match request {
            Ok(request) => request,
            Err(error) => {
                self.reject_rename(error, cx);
                return;
            }
        };
        let host = self.host.clone();
        let task = cx.spawn_in(window, async move |weak, cx| {
            let timer = cx.background_executor().timer(router.timeout());
            let routed = router
                .rename(
                    &path,
                    &text,
                    offset,
                    &new_name,
                    version,
                    timer,
                    &CancelToken::new(),
                )
                .await;
            if let Some(reason) = routed.meta.failure_reason() {
                host.log_warn(
                    "重命名路由降级",
                    &[
                        ("feature", routed.meta.feature.as_str()),
                        ("source", routed.source().as_str()),
                        ("reason", reason),
                    ],
                );
            }
            let _ = weak.update_in(cx, |session, window, cx| {
                if session.rename.as_ref().map(|prompt| prompt.tab_id) != Some(tab_id) {
                    return;
                }
                if session.rename_tab(tab_id, version).is_none() {
                    session.reject_rename(STALE_RENAME.into(), cx);
                    return;
                }
                let result = routed
                    .value
                    .ok_or_else(|| {
                        let reason = routed
                            .meta
                            .degraded_reason
                            .as_deref()
                            .unwrap_or("未找到可重命名的符号");
                        format!("重命名失败：{reason}")
                    })
                    .and_then(|edit| session.apply_workspace_edit(&guard, &edit, window, cx));
                match result {
                    Ok(_) => {
                        session.rename = None;
                        session.focus_editor_tab(tab_id, window, cx);
                        cx.notify();
                    }
                    Err(error) => session.reject_rename(error, cx),
                }
            });
        });
        if let Some(prompt) = self.rename.as_mut() {
            prompt.pending = true;
            prompt.error = None;
            prompt._task = Some(task);
        }
        cx.notify();
    }

    fn reject_rename(&mut self, error: String, cx: &mut Context<Self>) {
        if let Some(prompt) = self.rename.as_mut() {
            prompt.pending = false;
            prompt.error = Some(error);
            cx.notify();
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
            tab.editor.update(cx, |state, cx| state.focus(window, cx));
        }
    }
}

struct RenamePromptTarget<'a> {
    tab_id: u64,
    path: PathBuf,
    offset: usize,
    version: u64,
    source: FeatureSource,
    name: &'a str,
}
