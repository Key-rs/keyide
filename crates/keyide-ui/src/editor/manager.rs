//! 文件编辑器管理器（UIF-4）：`FileEditorManagerImpl` / `FileEditor` / `TextEditor` /
//! `FileEditorProvider` / `EditorNotificationProvider`。

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::{AnyElement, App, IntoElement as _, Window};

use keyide_platform::tasks::CancelToken;
use keyide_platform::ui::editor::{
    EditorAreaState, EditorKind, EditorNotificationProviderDescriptor, EditorTabState,
    EditorWindowState, FileEditorProviderDescriptor, FileEditorState, OpenFileDescriptor,
};

use crate::components::UiTone;

/// 编辑器通知（对应 `EditorNotificationProvider` 产出的 Banner）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorNotification {
    pub id: String,
    pub title: String,
    pub message: String,
    pub tone: UiTone,
    pub actions: Vec<String>,
}

impl EditorNotification {
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        message: impl Into<String>,
        tone: UiTone,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            message: message.into(),
            tone,
            actions: Vec::new(),
        }
    }

    pub fn action(mut self, label: impl Into<String>) -> Self {
        self.actions.push(label.into());
        self
    }
}

/// 通知收集上下文。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorNotificationContext {
    pub path: PathBuf,
    pub kind: EditorKind,
}

/// 编辑器通知提供者（对应 `EditorNotificationProvider`）。
pub trait EditorNotificationProvider {
    fn collect(&self, context: &EditorNotificationContext) -> Vec<EditorNotification>;
}

/// 文件编辑器（对应 `FileEditor`/`TextEditor` 的公共生命周期契约）。
pub trait FileEditor {
    fn id(&self) -> &str;
    fn name(&self) -> &str;
    fn path(&self) -> &Path;
    fn kind(&self) -> EditorKind;
    fn is_modified(&self) -> bool;
    fn set_modified(&mut self, _modified: bool) {}
    fn is_valid(&self) -> bool {
        true
    }
    fn get_state(&self) -> FileEditorState;
    fn set_state(&mut self, state: &FileEditorState) -> Result<(), String>;
    fn select_notify(&mut self) {}
    fn deselect_notify(&mut self) {}
    fn actions(&self) -> Vec<String> {
        Vec::new()
    }
    fn render(&self, _window: &mut Window, _cx: &mut App) -> AnyElement {
        gpui_kit::div().into_any_element()
    }
    fn dispose(&mut self) {}
}

/// 文本编辑器扩展（`TextEditor`）。
pub trait TextEditor: FileEditor {
    fn text(&self) -> String;
    fn set_text(&mut self, text: &str);
    fn caret(&self) -> usize;
    fn set_caret(&mut self, offset: usize);
}

/// 文件编辑器提供者（可信编译期插件/产品包实现）。
pub trait FileEditorProvider {
    fn id(&self) -> &str;
    fn kind(&self) -> EditorKind;
    fn priority(&self) -> i32 {
        0
    }
    fn accepts(&self, path: &Path) -> bool;
    fn create_editor(&self, descriptor: &OpenFileDescriptor) -> Rc<RefCell<dyn FileEditor>>;
}

/// 简单文本编辑器实现（占位/测试/产品可复用）。
pub struct SimpleTextEditor {
    id: String,
    name: String,
    path: PathBuf,
    kind: EditorKind,
    text: String,
    modified: bool,
    caret: usize,
    valid: bool,
}

impl SimpleTextEditor {
    pub fn new(id: impl Into<String>, path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("untitled")
            .to_string();
        Self {
            id: id.into(),
            name,
            path,
            kind: EditorKind::Text,
            text: String::new(),
            modified: false,
            caret: 0,
            valid: true,
        }
    }

    pub fn with_text(mut self, text: impl Into<String>) -> Self {
        self.text = text.into();
        self
    }

    pub fn with_kind(mut self, kind: EditorKind) -> Self {
        self.kind = kind;
        self
    }
}

impl FileEditor for SimpleTextEditor {
    fn id(&self) -> &str {
        &self.id
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn kind(&self) -> EditorKind {
        self.kind.clone()
    }

    fn is_modified(&self) -> bool {
        self.modified
    }

    fn set_modified(&mut self, modified: bool) {
        self.modified = modified;
    }

    fn is_valid(&self) -> bool {
        self.valid
    }

    fn get_state(&self) -> FileEditorState {
        FileEditorState::new(
            self.id.clone(),
            self.kind.clone(),
            format!("{}:{}", self.caret, self.text),
        )
    }

    fn set_state(&mut self, state: &FileEditorState) -> Result<(), String> {
        if state.tab_id != self.id {
            return Err(format!("编辑器状态 tab_id 不匹配: {}", state.tab_id));
        }
        if let Some((caret, text)) = state.data.split_once(':') {
            if let Ok(caret) = caret.parse::<usize>() {
                self.caret = caret;
            }
            self.text = text.to_string();
        }
        Ok(())
    }

    fn actions(&self) -> Vec<String> {
        vec!["EditorCopy".to_string(), "EditorPaste".to_string()]
    }

    fn dispose(&mut self) {
        self.valid = false;
    }
}

impl TextEditor for SimpleTextEditor {
    fn text(&self) -> String {
        self.text.clone()
    }

    fn set_text(&mut self, text: &str) {
        self.text = text.to_string();
        self.modified = true;
    }

    fn caret(&self) -> usize {
        self.caret
    }

    fn set_caret(&mut self, offset: usize) {
        self.caret = offset;
    }
}

/// 通用文本提供者（接受所有文件，优先级 0；产品可注册更高优先级提供者）。
pub struct SimpleTextEditorProvider {
    id: String,
}

impl Default for SimpleTextEditorProvider {
    fn default() -> Self {
        Self {
            id: "text".to_string(),
        }
    }
}

impl SimpleTextEditorProvider {
    pub fn new(id: impl Into<String>) -> Self {
        Self { id: id.into() }
    }
}

impl FileEditorProvider for SimpleTextEditorProvider {
    fn id(&self) -> &str {
        &self.id
    }

    fn kind(&self) -> EditorKind {
        EditorKind::Text
    }

    fn accepts(&self, _path: &Path) -> bool {
        true
    }

    fn create_editor(&self, descriptor: &OpenFileDescriptor) -> Rc<RefCell<dyn FileEditor>> {
        Rc::new(RefCell::new(SimpleTextEditor::new(
            "editor",
            descriptor.path.clone(),
        )))
    }
}

/// 文件编辑器事件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileEditorEvent {
    Opened(String),
    Closed(String),
    Selected(String),
    SplitChanged(String),
}

pub type FileEditorManagerListener = Rc<dyn Fn(&FileEditorEvent)>;

/// 监听订阅句柄；drop 时退订。
pub struct FileEditorSubscription {
    inner: Rc<RefCell<ManagerInner>>,
    id: u64,
}

impl Drop for FileEditorSubscription {
    fn drop(&mut self) {
        if let Ok(mut inner) = self.inner.try_borrow_mut() {
            inner.listeners.retain(|(id, _)| *id != self.id);
        }
    }
}

struct ProviderEntry {
    descriptor: FileEditorProviderDescriptor,
    provider: Rc<dyn FileEditorProvider>,
}

struct NotificationEntry {
    descriptor: EditorNotificationProviderDescriptor,
    provider: Rc<dyn EditorNotificationProvider>,
}

struct TabEntry {
    id: String,
    window_id: String,
    path: PathBuf,
    title: String,
    icon: Option<String>,
    editor: Rc<RefCell<dyn FileEditor>>,
    pinned: bool,
    preview: bool,
    closable: bool,
}

struct WindowEntry {
    id: String,
    tabs: Vec<String>,
    active: Option<String>,
}

struct ManagerInner {
    providers: Vec<ProviderEntry>,
    notifications: Vec<NotificationEntry>,
    tabs: Vec<TabEntry>,
    windows: Vec<WindowEntry>,
    active_window: String,
    active_tab: Option<String>,
    navigation_history: Vec<PathBuf>,
    navigation_index: usize,
    next_tab: u64,
    next_window: u64,
    generation: u64,
    listeners: Vec<(u64, FileEditorManagerListener)>,
    next_listener: u64,
    revision: u64,
}

/// 文件编辑器管理器实现（按窗口/工程持有；可克隆共享）。
#[derive(Clone)]
pub struct FileEditorManagerImpl {
    inner: Rc<RefCell<ManagerInner>>,
}

impl Default for FileEditorManagerImpl {
    fn default() -> Self {
        Self::new()
    }
}

impl FileEditorManagerImpl {
    pub fn new() -> Self {
        Self {
            inner: Rc::new(RefCell::new(ManagerInner {
                providers: Vec::new(),
                notifications: Vec::new(),
                tabs: Vec::new(),
                windows: vec![WindowEntry {
                    id: "main".to_string(),
                    tabs: Vec::new(),
                    active: None,
                }],
                active_window: "main".to_string(),
                active_tab: None,
                navigation_history: Vec::new(),
                navigation_index: 0,
                next_tab: 1,
                next_window: 1,
                generation: 0,
                listeners: Vec::new(),
                next_listener: 1,
                revision: 0,
            })),
        }
    }

    pub fn revision(&self) -> u64 {
        self.inner.borrow().revision
    }

    pub fn register_provider(
        &self,
        descriptor: FileEditorProviderDescriptor,
        provider: Rc<dyn FileEditorProvider>,
    ) -> Result<(), String> {
        descriptor.validate()?;
        if descriptor.id != provider.id() {
            return Err(format!(
                "文件编辑器 provider id 不一致: {} vs {}",
                descriptor.id,
                provider.id()
            ));
        }
        let mut inner = self.inner.borrow_mut();
        if inner
            .providers
            .iter()
            .any(|entry| entry.descriptor.id == descriptor.id)
        {
            return Err(format!("文件编辑器 provider 重复: {}", descriptor.id));
        }
        inner.providers.push(ProviderEntry {
            descriptor,
            provider,
        });
        inner.revision = inner.revision.saturating_add(1);
        Ok(())
    }

    pub fn unregister_provider(&self, id: &str) -> bool {
        let mut inner = self.inner.borrow_mut();
        let before = inner.providers.len();
        inner.providers.retain(|entry| entry.descriptor.id != id);
        let removed = inner.providers.len() != before;
        if removed {
            inner.revision = inner.revision.saturating_add(1);
        }
        removed
    }

    pub fn register_notification_provider(
        &self,
        descriptor: EditorNotificationProviderDescriptor,
        provider: Rc<dyn EditorNotificationProvider>,
    ) -> Result<(), String> {
        descriptor.validate()?;
        let mut inner = self.inner.borrow_mut();
        if inner
            .notifications
            .iter()
            .any(|entry| entry.descriptor.id == descriptor.id)
        {
            return Err(format!("编辑器通知 provider 重复: {}", descriptor.id));
        }
        inner.notifications.push(NotificationEntry {
            descriptor,
            provider,
        });
        inner.revision = inner.revision.saturating_add(1);
        Ok(())
    }

    pub fn unregister_notification_provider(&self, id: &str) -> bool {
        let mut inner = self.inner.borrow_mut();
        let before = inner.notifications.len();
        inner
            .notifications
            .retain(|entry| entry.descriptor.id != id);
        let removed = inner.notifications.len() != before;
        if removed {
            inner.revision = inner.revision.saturating_add(1);
        }
        removed
    }

    pub fn generation(&self) -> u64 {
        self.inner.borrow().generation
    }

    /// 推进打开请求代际；旧代际结果将被丢弃。
    pub fn begin_open_generation(&self) -> u64 {
        let mut inner = self.inner.borrow_mut();
        inner.generation = inner.generation.saturating_add(1);
        inner.generation
    }

    pub fn request_open_file(
        &self,
        descriptor: OpenFileDescriptor,
        cancel: &CancelToken,
    ) -> Result<String, String> {
        let generation = self.begin_open_generation();
        self.request_open_file_for_generation(descriptor, generation, cancel)
    }

    pub fn request_open_file_for_generation(
        &self,
        descriptor: OpenFileDescriptor,
        generation: u64,
        cancel: &CancelToken,
    ) -> Result<String, String> {
        if cancel.is_cancelled() {
            return Err("打开文件已取消".to_string());
        }
        if generation < self.inner.borrow().generation {
            return Err("打开文件结果已过期".to_string());
        }
        self.open_file(descriptor)
    }

    pub fn open_file(&self, descriptor: OpenFileDescriptor) -> Result<String, String> {
        let mut inner = self.inner.borrow_mut();
        if let Some(tab) = inner.tabs.iter().find(|tab| tab.path == descriptor.path) {
            let id = tab.id.clone();
            let window_id = tab.window_id.clone();
            drop(inner);
            self.activate_tab(&id);
            self.inner.borrow_mut().active_window = window_id;
            return Ok(id);
        }
        let provider = select_provider(&inner, &descriptor)?;
        let editor = provider.provider.create_editor(&descriptor);
        let tab_id = format!("tab-{}", inner.next_tab);
        inner.next_tab = inner.next_tab.saturating_add(1);
        let title = descriptor
            .path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("untitled")
            .to_string();
        let window_id = inner.active_window.clone();
        if let Some(window) = inner
            .windows
            .iter_mut()
            .find(|window| window.id == window_id)
        {
            window.tabs.push(tab_id.clone());
            window.active = Some(tab_id.clone());
        }
        inner.tabs.push(TabEntry {
            id: tab_id.clone(),
            window_id,
            path: descriptor.path.clone(),
            title,
            icon: None,
            editor,
            pinned: false,
            preview: descriptor.preview,
            closable: true,
        });
        inner.active_tab = Some(tab_id.clone());
        push_history(&mut inner, descriptor.path);
        inner.revision = inner.revision.saturating_add(1);
        let listeners = clone_listeners(&inner);
        drop(inner);
        notify(listeners, &FileEditorEvent::Opened(tab_id.clone()));
        Ok(tab_id)
    }

    pub fn close_tab(&self, id: &str) -> bool {
        let mut inner = self.inner.borrow_mut();
        let Some(index) = inner.tabs.iter().position(|tab| tab.id == id) else {
            return false;
        };
        if !inner.tabs[index].closable || inner.tabs[index].pinned {
            return false;
        }
        let removed = inner.tabs.remove(index);
        removed.editor.borrow_mut().dispose();
        if let Some(window) = inner
            .windows
            .iter_mut()
            .find(|window| window.id == removed.window_id)
        {
            window.tabs.retain(|tab_id| tab_id != id);
            if window.active.as_deref() == Some(id) {
                window.active = window
                    .tabs
                    .get(index.min(window.tabs.len().saturating_sub(1)))
                    .cloned();
            }
        }
        if inner.active_tab.as_deref() == Some(id) {
            inner.active_tab = inner
                .windows
                .iter()
                .find_map(|window| window.active.clone());
        }
        inner.revision = inner.revision.saturating_add(1);
        let listeners = clone_listeners(&inner);
        drop(inner);
        notify(listeners, &FileEditorEvent::Closed(id.to_string()));
        true
    }

    pub fn activate_tab(&self, id: &str) -> bool {
        let mut inner = self.inner.borrow_mut();
        let Some((path, window_id)) = inner
            .tabs
            .iter()
            .find(|tab| tab.id == id)
            .map(|tab| (tab.path.clone(), tab.window_id.clone()))
        else {
            return false;
        };
        let previous = inner.active_tab.replace(id.to_string());
        if let Some(previous_id) = previous.as_deref()
            && previous_id != id
            && let Some(previous_tab) = inner.tabs.iter().find(|tab| tab.id == previous_id)
        {
            previous_tab.editor.borrow_mut().deselect_notify();
        }
        if let Some(current) = inner.tabs.iter().find(|tab| tab.id == id) {
            current.editor.borrow_mut().select_notify();
        }
        if let Some(window) = inner
            .windows
            .iter_mut()
            .find(|window| window.id == window_id)
        {
            window.active = Some(id.to_string());
        }
        inner.active_window = window_id;
        push_history(&mut inner, path);
        inner.revision = inner.revision.saturating_add(1);
        let listeners = clone_listeners(&inner);
        drop(inner);
        notify(listeners, &FileEditorEvent::Selected(id.to_string()));
        true
    }

    pub fn active_tab_id(&self) -> Option<String> {
        self.inner.borrow().active_tab.clone()
    }

    pub fn active_window_id(&self) -> String {
        self.inner.borrow().active_window.clone()
    }

    pub fn tab_count(&self) -> usize {
        self.inner.borrow().tabs.len()
    }

    pub fn tab_states(&self) -> Vec<EditorTabState> {
        let inner = self.inner.borrow();
        inner
            .tabs
            .iter()
            .map(|tab| EditorTabState {
                id: tab.id.clone(),
                path: tab.path.clone(),
                title: tab.title.clone(),
                icon: tab.icon.clone(),
                modified: tab.editor.borrow().is_modified(),
                pinned: tab.pinned,
                preview: tab.preview,
                active: inner.active_tab.as_deref() == Some(tab.id.as_str()),
                closable: tab.closable,
            })
            .collect()
    }

    pub fn editor(&self, id: &str) -> Option<Rc<RefCell<dyn FileEditor>>> {
        self.inner
            .borrow()
            .tabs
            .iter()
            .find(|tab| tab.id == id)
            .map(|tab| Rc::clone(&tab.editor))
    }

    pub fn set_pinned(&self, id: &str, pinned: bool) -> bool {
        let mut inner = self.inner.borrow_mut();
        let Some(tab) = inner.tabs.iter_mut().find(|tab| tab.id == id) else {
            return false;
        };
        tab.pinned = pinned;
        inner.revision = inner.revision.saturating_add(1);
        true
    }

    pub fn set_preview(&self, id: &str, preview: bool) -> bool {
        let mut inner = self.inner.borrow_mut();
        let Some(tab) = inner.tabs.iter_mut().find(|tab| tab.id == id) else {
            return false;
        };
        tab.preview = preview;
        inner.revision = inner.revision.saturating_add(1);
        true
    }

    pub fn split_active_tab(&self) -> Option<String> {
        let mut inner = self.inner.borrow_mut();
        let active_tab = inner.active_tab.clone()?;
        let window_id = format!("split-{}", inner.next_window);
        inner.next_window = inner.next_window.saturating_add(1);
        let tab = inner.tabs.iter_mut().find(|tab| tab.id == active_tab)?;
        let old_window = tab.window_id.clone();
        tab.window_id = window_id.clone();
        if let Some(window) = inner
            .windows
            .iter_mut()
            .find(|window| window.id == old_window)
        {
            window.tabs.retain(|id| id != &active_tab);
            if window.active.as_deref() == Some(active_tab.as_str()) {
                window.active = window.tabs.first().cloned();
            }
        }
        inner.windows.push(WindowEntry {
            id: window_id.clone(),
            tabs: vec![active_tab.clone()],
            active: Some(active_tab),
        });
        inner.active_window = window_id.clone();
        inner.revision = inner.revision.saturating_add(1);
        let listeners = clone_listeners(&inner);
        drop(inner);
        notify(listeners, &FileEditorEvent::SplitChanged(window_id.clone()));
        Some(window_id)
    }

    pub fn close_window(&self, id: &str) -> bool {
        let mut inner = self.inner.borrow_mut();
        if inner.windows.len() <= 1 || !inner.windows.iter().any(|window| window.id == id) {
            return false;
        }
        let target = inner
            .windows
            .iter()
            .find(|window| window.id != id)
            .map(|window| window.id.clone())
            .expect("至少一个其它窗口");
        let moved_tabs: Vec<String> = inner
            .tabs
            .iter()
            .filter(|tab| tab.window_id == id)
            .map(|tab| tab.id.clone())
            .collect();
        for tab in &mut inner.tabs {
            if tab.window_id == id {
                tab.window_id = target.clone();
            }
        }
        if let Some(window) = inner.windows.iter_mut().find(|window| window.id == target) {
            window.tabs.extend(moved_tabs);
        }
        inner.windows.retain(|window| window.id != id);
        if inner.active_window == id {
            inner.active_window = target;
        }
        inner.revision = inner.revision.saturating_add(1);
        true
    }

    pub fn area_state(&self) -> EditorAreaState {
        let inner = self.inner.borrow();
        let tabs = self.tab_states();
        let windows = inner
            .windows
            .iter()
            .map(|window| EditorWindowState {
                id: window.id.clone(),
                tabs: window.tabs.clone(),
                active_tab: window.active.clone(),
            })
            .collect();
        EditorAreaState {
            version: 1,
            windows,
            tabs,
            active_window: Some(inner.active_window.clone()),
            navigation_history: inner.navigation_history.clone(),
            navigation_index: inner.navigation_index,
        }
    }

    pub fn restore_state(&self, state: &EditorAreaState) -> Vec<String> {
        let mut failures = Vec::new();
        let mut inner = self.inner.borrow_mut();
        for tab in &inner.tabs {
            tab.editor.borrow_mut().dispose();
        }
        inner.tabs.clear();
        inner.windows = state
            .windows
            .iter()
            .map(|window| WindowEntry {
                id: window.id.clone(),
                tabs: window.tabs.clone(),
                active: window.active_tab.clone(),
            })
            .collect();
        if inner.windows.is_empty() {
            inner.windows.push(WindowEntry {
                id: "main".to_string(),
                tabs: Vec::new(),
                active: None,
            });
        }
        inner.active_window = state
            .active_window
            .clone()
            .filter(|id| inner.windows.iter().any(|window| &window.id == id))
            .unwrap_or_else(|| inner.windows[0].id.clone());
        inner.active_tab = None;
        inner.navigation_history = state.navigation_history.clone();
        inner.navigation_index = state
            .navigation_index
            .min(state.navigation_history.len().saturating_sub(1));
        let max_tab_id = state
            .tabs
            .iter()
            .filter_map(|tab| tab.id.strip_prefix("tab-")?.parse::<u64>().ok())
            .max()
            .unwrap_or(0);
        inner.next_tab = inner.next_tab.max(max_tab_id + 1);
        for tab_state in &state.tabs {
            let window_id = inner
                .windows
                .iter()
                .find(|window| window.tabs.contains(&tab_state.id))
                .map(|window| window.id.clone())
                .unwrap_or_else(|| inner.windows[0].id.clone());
            let descriptor = OpenFileDescriptor::new(tab_state.path.clone());
            let provider = match select_provider(&inner, &descriptor) {
                Ok(provider) => provider,
                Err(error) => {
                    failures.push(format!("{}: {error}", tab_state.path.display()));
                    continue;
                }
            };
            let editor = provider.provider.create_editor(&descriptor);
            if let Ok(mut editor_ref) = editor.try_borrow_mut() {
                editor_ref.set_modified(tab_state.modified);
            }
            inner.tabs.push(TabEntry {
                id: tab_state.id.clone(),
                window_id: window_id.clone(),
                path: tab_state.path.clone(),
                title: tab_state.title.clone(),
                icon: tab_state.icon.clone(),
                editor,
                pinned: tab_state.pinned,
                preview: tab_state.preview,
                closable: tab_state.closable,
            });
            if tab_state.active {
                inner.active_tab = Some(tab_state.id.clone());
                inner.active_window = window_id;
            }
        }
        if inner.active_tab.is_none() {
            inner.active_tab = inner
                .windows
                .iter()
                .find_map(|window| window.active.clone())
                .or_else(|| inner.tabs.first().map(|tab| tab.id.clone()));
        }
        inner.revision = inner.revision.saturating_add(1);
        failures
    }

    pub fn navigation_back(&self) -> Option<String> {
        self.navigate_history(-1)
    }

    pub fn navigation_forward(&self) -> Option<String> {
        self.navigate_history(1)
    }

    fn navigate_history(&self, direction: isize) -> Option<String> {
        let mut inner = self.inner.borrow_mut();
        if inner.navigation_history.is_empty() {
            return None;
        }
        let next = if direction < 0 {
            inner.navigation_index.checked_sub(1)?
        } else {
            let candidate = inner.navigation_index + 1;
            if candidate >= inner.navigation_history.len() {
                return None;
            }
            candidate
        };
        let path = inner.navigation_history[next].clone();
        let tab_id = inner
            .tabs
            .iter()
            .find(|tab| tab.path == path)
            .map(|tab| tab.id.clone())?;
        inner.navigation_index = next;
        drop(inner);
        self.activate_tab(&tab_id);
        // activate_tab 会追加历史；导航本身应保持当前位置。
        let mut inner = self.inner.borrow_mut();
        inner.navigation_index = next;
        Some(tab_id)
    }

    pub fn notifications_for(&self, path: &Path) -> Vec<EditorNotification> {
        let inner = self.inner.borrow();
        let mut entries: Vec<&NotificationEntry> = inner.notifications.iter().collect();
        entries.sort_by_key(|entry| entry.descriptor.order);
        let context = EditorNotificationContext {
            path: path.to_path_buf(),
            kind: EditorKind::Text,
        };
        entries
            .into_iter()
            .flat_map(|entry| entry.provider.collect(&context))
            .collect()
    }

    pub fn subscribe(
        &self,
        listener: impl Fn(&FileEditorEvent) + 'static,
    ) -> FileEditorSubscription {
        let mut inner = self.inner.borrow_mut();
        let id = inner.next_listener;
        inner.next_listener = inner.next_listener.saturating_add(1);
        inner.listeners.push((id, Rc::new(listener)));
        drop(inner);
        FileEditorSubscription {
            inner: Rc::clone(&self.inner),
            id,
        }
    }
}

fn select_provider<'a>(
    inner: &'a ManagerInner,
    descriptor: &OpenFileDescriptor,
) -> Result<&'a ProviderEntry, String> {
    if let Some(provider_id) = &descriptor.provider_id {
        return inner
            .providers
            .iter()
            .find(|entry| entry.descriptor.id == *provider_id)
            .ok_or_else(|| format!("找不到文件编辑器 provider: {provider_id}"));
    }
    let mut candidates: Vec<&ProviderEntry> = inner
        .providers
        .iter()
        .filter(|entry| {
            entry.descriptor.accepts(&descriptor.path) && entry.provider.accepts(&descriptor.path)
        })
        .collect();
    candidates.sort_by(|a, b| {
        b.descriptor
            .priority
            .cmp(&a.descriptor.priority)
            .then_with(|| a.descriptor.id.cmp(&b.descriptor.id))
    });
    candidates.first().copied().ok_or_else(|| {
        format!(
            "没有可用的文件编辑器 provider: {}",
            descriptor.path.display()
        )
    })
}

fn push_history(inner: &mut ManagerInner, path: PathBuf) {
    if inner.navigation_history.is_empty() {
        inner.navigation_history.push(path);
        inner.navigation_index = 0;
        return;
    }
    if inner.navigation_history.get(inner.navigation_index) == Some(&path) {
        return;
    }
    inner
        .navigation_history
        .truncate(inner.navigation_index.saturating_add(1));
    inner.navigation_history.push(path);
    inner.navigation_index = inner.navigation_history.len().saturating_sub(1);
}

fn clone_listeners(inner: &ManagerInner) -> Vec<FileEditorManagerListener> {
    inner
        .listeners
        .iter()
        .map(|(_, listener)| Rc::clone(listener))
        .collect()
}

fn notify(listeners: Vec<FileEditorManagerListener>, event: &FileEditorEvent) {
    for listener in listeners {
        listener(event);
    }
}

/// 文件编辑器管理器契约（与 `FileEditorManagerImpl` 对齐；供插件/产品以 trait 消费）。
pub trait FileEditorManager {
    fn open_file(&self, descriptor: OpenFileDescriptor) -> Result<String, String>;
    fn close_tab(&self, id: &str) -> bool;
    fn activate_tab(&self, id: &str) -> bool;
    fn area_state(&self) -> EditorAreaState;
    fn notifications_for(&self, path: &Path) -> Vec<EditorNotification>;
}

impl FileEditorManager for FileEditorManagerImpl {
    fn open_file(&self, descriptor: OpenFileDescriptor) -> Result<String, String> {
        FileEditorManagerImpl::open_file(self, descriptor)
    }

    fn close_tab(&self, id: &str) -> bool {
        FileEditorManagerImpl::close_tab(self, id)
    }

    fn activate_tab(&self, id: &str) -> bool {
        FileEditorManagerImpl::activate_tab(self, id)
    }

    fn area_state(&self) -> EditorAreaState {
        FileEditorManagerImpl::area_state(self)
    }

    fn notifications_for(&self, path: &Path) -> Vec<EditorNotification> {
        FileEditorManagerImpl::notifications_for(self, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct DiffProvider {
        created: Rc<Cell<u32>>,
    }

    impl FileEditorProvider for DiffProvider {
        fn id(&self) -> &str {
            "diff"
        }
        fn kind(&self) -> EditorKind {
            EditorKind::Diff
        }
        fn priority(&self) -> i32 {
            10
        }
        fn accepts(&self, path: &Path) -> bool {
            path.extension().is_some_and(|ext| ext == "diff")
        }
        fn create_editor(&self, descriptor: &OpenFileDescriptor) -> Rc<RefCell<dyn FileEditor>> {
            self.created.set(self.created.get() + 1);
            Rc::new(RefCell::new(
                SimpleTextEditor::new("diff", descriptor.path.clone()).with_kind(EditorKind::Diff),
            ))
        }
    }

    struct BannerProvider;
    impl EditorNotificationProvider for BannerProvider {
        fn collect(&self, context: &EditorNotificationContext) -> Vec<EditorNotification> {
            if context.path.extension().is_some_and(|ext| ext == "diff") {
                vec![
                    EditorNotification::new(
                        "diff-banner",
                        "差异文件",
                        "这是一个差异预览",
                        UiTone::Info,
                    )
                    .action("打开设置"),
                ]
            } else {
                Vec::new()
            }
        }
    }

    fn manager() -> (FileEditorManagerImpl, Rc<Cell<u32>>) {
        let manager = FileEditorManagerImpl::new();
        let created = Rc::new(Cell::new(0));
        manager
            .register_provider(
                FileEditorProviderDescriptor::new("text", "text", EditorKind::Text),
                Rc::new(SimpleTextEditorProvider::default()),
            )
            .unwrap();
        manager
            .register_provider(
                FileEditorProviderDescriptor::new("diff", "diff", EditorKind::Diff)
                    .with_pattern("*.diff")
                    .with_priority(10),
                Rc::new(DiffProvider {
                    created: Rc::clone(&created),
                }),
            )
            .unwrap();
        (manager, created)
    }

    #[test]
    fn open_selects_provider_by_pattern_priority_and_reuses_tab() {
        let (manager, created) = manager();
        let text_id = manager
            .open_file(OpenFileDescriptor::new("src/main.txt"))
            .expect("打开文本");
        let diff_id = manager
            .open_file(OpenFileDescriptor::new("patch.diff"))
            .expect("打开 diff");
        assert_eq!(created.get(), 1);
        assert_eq!(manager.tab_count(), 2);
        assert_eq!(
            manager.editor(&diff_id).unwrap().borrow().kind(),
            EditorKind::Diff
        );
        let again = manager
            .open_file(OpenFileDescriptor::new("src/main.txt"))
            .expect("复用已有标签");
        assert_eq!(again, text_id);
        assert_eq!(manager.active_tab_id().as_deref(), Some(text_id.as_str()));
        assert_eq!(manager.tab_count(), 2);
        let forced = manager
            .open_file(OpenFileDescriptor::new("forced.txt").with_provider("text"))
            .expect("显式 provider");
        assert_eq!(manager.tab_count(), 3);
        assert!(manager.editor(&forced).is_some());
    }

    #[test]
    fn close_activate_pin_preview_and_listener_events() {
        let (manager, _) = manager();
        let a = manager.open_file(OpenFileDescriptor::new("a.txt")).unwrap();
        let b = manager.open_file(OpenFileDescriptor::new("b.txt")).unwrap();
        let events = Rc::new(RefCell::new(Vec::new()));
        let log = Rc::clone(&events);
        let subscription = manager.subscribe(move |event| log.borrow_mut().push(event.clone()));
        assert!(manager.activate_tab(&a));
        assert!(manager.set_pinned(&b, true));
        assert!(!manager.close_tab(&b), "pinned 标签不可关闭");
        assert!(manager.set_preview(&b, true));
        assert!(manager.set_pinned(&b, false));
        assert!(manager.close_tab(&b));
        assert_eq!(manager.tab_count(), 1);
        assert_eq!(manager.active_tab_id().as_deref(), Some(a.as_str()));
        assert!(matches!(events.borrow().last(), Some(FileEditorEvent::Closed(id)) if id == &b));
        drop(subscription);
        let state = manager.area_state();
        assert_eq!(state.tabs.len(), 1);
        assert!(state.tabs[0].active);
    }

    #[test]
    fn split_state_restore_navigation_history_and_notifications() {
        let (manager, _) = manager();
        let a = manager.open_file(OpenFileDescriptor::new("a.txt")).unwrap();
        let b = manager.open_file(OpenFileDescriptor::new("b.txt")).unwrap();
        let window = manager.split_active_tab().expect("拆分窗口");
        assert!(window.starts_with("split-"));
        assert_eq!(manager.area_state().windows.len(), 2);
        assert_eq!(manager.active_window_id(), window);
        assert!(manager.close_window(&window));
        assert_eq!(manager.area_state().windows.len(), 1);
        assert_eq!(manager.tab_count(), 2);
        let _ = b;

        // 导航历史：a -> b，back 回 a，forward 回 b。
        assert!(manager.activate_tab(&a));
        assert!(manager.activate_tab(&b));
        assert_eq!(manager.navigation_back().as_deref(), Some(a.as_str()));
        assert_eq!(manager.navigation_forward().as_deref(), Some(b.as_str()));

        let state = manager.area_state();
        let restored = FileEditorManagerImpl::new();
        restored
            .register_provider(
                FileEditorProviderDescriptor::new("text", "text", EditorKind::Text),
                Rc::new(SimpleTextEditorProvider::default()),
            )
            .unwrap();
        let failures = restored.restore_state(&state);
        assert!(failures.is_empty(), "{failures:?}");
        assert_eq!(restored.tab_count(), 2);
        assert_eq!(restored.active_tab_id().as_deref(), Some(b.as_str()));
        let missing = FileEditorManagerImpl::new();
        let failures = missing.restore_state(&state);
        assert_eq!(failures.len(), 2, "无 provider 时报告失败而不崩溃");

        manager
            .register_notification_provider(
                EditorNotificationProviderDescriptor::new("diff-banner", "diff-banner"),
                Rc::new(BannerProvider),
            )
            .unwrap();
        let notices = manager.notifications_for(Path::new("patch.diff"));
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].title, "差异文件");
        assert!(manager.notifications_for(Path::new("main.txt")).is_empty());
        assert!(manager.unregister_notification_provider("diff-banner"));
    }

    #[test]
    fn open_request_cancel_and_stale_generation_are_rejected() {
        let (manager, _) = manager();
        let cancel = CancelToken::new();
        cancel.cancel();
        let error = manager
            .request_open_file(OpenFileDescriptor::new("a.txt"), &cancel)
            .expect_err("取消应拒绝");
        assert!(error.contains("取消"));
        let generation = manager.begin_open_generation();
        let stale = generation - 1;
        let fresh = CancelToken::new();
        let error = manager
            .request_open_file_for_generation(OpenFileDescriptor::new("a.txt"), stale, &fresh)
            .expect_err("旧代际应丢弃");
        assert!(error.contains("过期"));
        let id = manager
            .request_open_file_for_generation(OpenFileDescriptor::new("a.txt"), generation, &fresh)
            .expect("最新代际打开成功");
        assert_eq!(manager.tab_count(), 1);
        assert_eq!(manager.active_tab_id().as_deref(), Some(id.as_str()));
    }
}
