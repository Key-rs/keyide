//! 工具窗口管理器实现（UIF-3）：`ToolWindowManagerImpl` / `ToolWindowFactory` / `ContentManager`。

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use gpui_kit::{AnyElement, App, Window};

use keyide_platform::tool_windows::ToolWindowAnchor;
use keyide_platform::ui::toolwindow::{
    ContentState, DesktopLayout, ToolWindowEP, ToolWindowManager, ToolWindowRect, ToolWindowState,
};

/// 工具窗口内容视图（对应 IntelliJ `Content`/组件；可渲染 gpui-kit 元素）。
pub trait ToolWindowContent {
    fn id(&self) -> &str;
    fn title(&self) -> String;
    fn render(&self, window: &mut Window, cx: &mut App) -> AnyElement;
    fn dispose(&self) {}
}

/// 工具窗口工厂（gpui-kit 面向，可信编译期插件/产品包实现）。
pub trait ToolWindowFactory {
    fn create_tool_window_content(&self) -> Vec<Rc<dyn ToolWindowContent>>;

    fn is_applicable(&self) -> bool {
        true
    }

    fn should_be_available(&self) -> bool {
        true
    }
}

/// 工具窗口管理器事件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToolWindowEvent {
    Registered(String),
    Unregistered(String),
    Shown(String),
    Hidden(String),
    Activated(String),
    ContentChanged(String),
    LayoutChanged,
}

/// 工具窗口呈现模式（停靠/漂浮/独立窗口）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolWindowPresentation {
    Docked,
    Floating,
    Windowed,
}

type ToolWindowListener = Rc<dyn Fn(&ToolWindowEvent)>;

/// 监听订阅句柄；drop 时退订。
pub struct ToolWindowSubscription {
    inner: Rc<RefCell<ManagerInner>>,
    id: u64,
}

impl Drop for ToolWindowSubscription {
    fn drop(&mut self) {
        if let Ok(mut inner) = self.inner.try_borrow_mut() {
            inner.listeners.retain(|(id, _)| *id != self.id);
        }
    }
}

struct ToolWindowEntry {
    ep: ToolWindowEP,
    owner: Option<String>,
    state: ToolWindowState,
    factory: Option<Rc<dyn ToolWindowFactory>>,
    contents: Option<Vec<Rc<dyn ToolWindowContent>>>,
    selected_content: Option<usize>,
    active: bool,
}

impl ToolWindowEntry {
    fn new(
        ep: ToolWindowEP,
        owner: Option<String>,
        factory: Option<Rc<dyn ToolWindowFactory>>,
    ) -> Self {
        let state = ToolWindowState {
            id: ep.id.clone(),
            anchor: ep.anchor,
            order: ep.order,
            visible: !ep.do_not_activate_on_start,
            is_split: ep.split,
            width: None,
            height: None,
            content_id: None,
            maximized: false,
            floating: false,
            windowed: false,
            auto_hide: false,
            compact: false,
            rect: None,
        };
        Self {
            ep,
            owner,
            state,
            factory,
            contents: None,
            selected_content: None,
            active: false,
        }
    }

    fn ensure_contents(&mut self) -> usize {
        if self.contents.is_none() {
            let contents = self
                .factory
                .as_ref()
                .filter(|factory| factory.is_applicable() && factory.should_be_available())
                .map(|factory| factory.create_tool_window_content())
                .unwrap_or_default();
            if !contents.is_empty() {
                self.selected_content = Some(0);
                self.state.content_id = Some(contents[0].id().to_string());
            }
            self.contents = Some(contents);
        }
        self.contents.as_ref().map_or(0, Vec::len)
    }
}

struct ManagerInner {
    entries: HashMap<String, ToolWindowEntry>,
    order: Vec<String>,
    factories: HashMap<String, Rc<dyn ToolWindowFactory>>,
    listeners: Vec<(u64, ToolWindowListener)>,
    next_listener: u64,
    revision: u64,
    active_id: Option<String>,
}

/// 工具窗口管理器实现（按窗口/工程持有；可克隆共享同一状态）。
#[derive(Clone)]
pub struct ToolWindowManagerImpl {
    inner: Rc<RefCell<ManagerInner>>,
}

impl Default for ToolWindowManagerImpl {
    fn default() -> Self {
        Self::new()
    }
}

impl ToolWindowManagerImpl {
    pub fn new() -> Self {
        Self {
            inner: Rc::new(RefCell::new(ManagerInner {
                entries: HashMap::new(),
                order: Vec::new(),
                factories: HashMap::new(),
                listeners: Vec::new(),
                next_listener: 1,
                revision: 0,
                active_id: None,
            })),
        }
    }

    pub fn revision(&self) -> u64 {
        self.inner.borrow().revision
    }

    pub fn register_factory(&self, key: impl Into<String>, factory: Rc<dyn ToolWindowFactory>) {
        let mut inner = self.inner.borrow_mut();
        inner.factories.insert(key.into(), factory);
        inner.revision = inner.revision.saturating_add(1);
    }

    pub fn unregister_factory(&self, key: &str) -> bool {
        let mut inner = self.inner.borrow_mut();
        let removed = inner.factories.remove(key).is_some();
        if removed {
            inner.revision = inner.revision.saturating_add(1);
        }
        removed
    }

    pub fn register_ep(&self, ep: ToolWindowEP) -> Result<(), String> {
        self.register_ep_with_owner(ep, None)
    }

    pub fn register_ep_with_owner(
        &self,
        ep: ToolWindowEP,
        owner: Option<&str>,
    ) -> Result<(), String> {
        ep.validate()?;
        let mut inner = self.inner.borrow_mut();
        if inner.entries.contains_key(&ep.id) {
            return Err(format!("工具窗口 id 重复登记: {}", ep.id));
        }
        let factory = ep
            .factory_key
            .as_ref()
            .and_then(|key| inner.factories.get(key).cloned());
        let id = ep.id.clone();
        inner.entries.insert(
            id.clone(),
            ToolWindowEntry::new(ep, owner.map(str::to_string), factory),
        );
        let mut order = std::mem::take(&mut inner.order);
        order.push(id.clone());
        order.sort_by(|a, b| {
            let left = inner
                .entries
                .get(a)
                .map(|entry| entry.ep.order)
                .unwrap_or(0);
            let right = inner
                .entries
                .get(b)
                .map(|entry| entry.ep.order)
                .unwrap_or(0);
            left.cmp(&right).then_with(|| a.cmp(b))
        });
        inner.order = order;
        inner.revision = inner.revision.saturating_add(1);
        let listeners = clone_listeners(&inner);
        drop(inner);
        notify(listeners, &ToolWindowEvent::Registered(id));
        Ok(())
    }

    pub fn unregister_owner(&self, owner: &str) -> Vec<String> {
        let mut inner = self.inner.borrow_mut();
        let ids: Vec<String> = inner
            .entries
            .iter()
            .filter(|(_, entry)| entry.owner.as_deref() == Some(owner))
            .map(|(id, _)| id.clone())
            .collect();
        for id in &ids {
            inner.entries.remove(id);
            inner.order.retain(|candidate| candidate != id);
        }
        if !ids.is_empty() {
            inner.revision = inner.revision.saturating_add(1);
            let listeners = clone_listeners(&inner);
            drop(inner);
            for id in &ids {
                notify(
                    listeners.clone(),
                    &ToolWindowEvent::Unregistered(id.clone()),
                );
            }
        }
        ids
    }

    pub fn ep(&self, id: &str) -> Option<ToolWindowEP> {
        self.inner
            .borrow()
            .entries
            .get(id)
            .map(|entry| entry.ep.clone())
    }

    pub fn tool_windows(&self) -> Vec<ToolWindowEP> {
        let inner = self.inner.borrow();
        inner
            .order
            .iter()
            .filter_map(|id| inner.entries.get(id).map(|entry| entry.ep.clone()))
            .collect()
    }

    pub fn toggle(&self, id: &str) -> bool {
        if self.is_visible(id) {
            self.hide(id)
        } else {
            self.show(id)
        }
    }

    pub fn set_anchor(&self, id: &str, anchor: ToolWindowAnchor) -> bool {
        let mut inner = self.inner.borrow_mut();
        let Some(entry) = inner.entries.get_mut(id) else {
            return false;
        };
        entry.ep.anchor = anchor;
        entry.state.anchor = anchor;
        inner.revision = inner.revision.saturating_add(1);
        let listeners = clone_listeners(&inner);
        drop(inner);
        notify(listeners, &ToolWindowEvent::LayoutChanged);
        true
    }

    pub fn set_split(&self, id: &str, split: bool) -> bool {
        let mut inner = self.inner.borrow_mut();
        let Some(entry) = inner.entries.get_mut(id) else {
            return false;
        };
        entry.ep.split = split;
        entry.state.is_split = split;
        inner.revision = inner.revision.saturating_add(1);
        let listeners = clone_listeners(&inner);
        drop(inner);
        notify(listeners, &ToolWindowEvent::LayoutChanged);
        true
    }

    pub fn set_maximized(&self, id: &str, maximized: bool) -> bool {
        let mut inner = self.inner.borrow_mut();
        let Some(entry) = inner.entries.get_mut(id) else {
            return false;
        };
        if maximized && !entry.ep.extensions.maximizable {
            return false;
        }
        entry.state.maximized = maximized;
        inner.revision = inner.revision.saturating_add(1);
        true
    }

    /// 漂浮模式（独立浮动层）；与窗口化模式互斥。
    pub fn set_floating(&self, id: &str, floating: bool) -> bool {
        self.update_state(id, |state| {
            state.floating = floating;
            if floating {
                state.windowed = false;
            }
        })
    }

    /// 窗口化模式（独立系统窗口）；与漂浮模式互斥。
    pub fn set_windowed(&self, id: &str, windowed: bool) -> bool {
        self.update_state(id, |state| {
            state.windowed = windowed;
            if windowed {
                state.floating = false;
            }
        })
    }

    pub fn set_auto_hide(&self, id: &str, auto_hide: bool) -> bool {
        self.update_state(id, |state| state.auto_hide = auto_hide)
    }

    pub fn set_compact(&self, id: &str, compact: bool) -> bool {
        self.update_state(id, |state| state.compact = compact)
    }

    /// 设置漂浮/窗口化矩形；非法矩形（NaN/非正尺寸）拒绝。
    pub fn set_rect(&self, id: &str, rect: ToolWindowRect) -> bool {
        if !rect.is_valid() {
            return false;
        }
        self.update_state(id, |state| state.rect = Some(rect))
    }

    /// 当前呈现模式：窗口化优先于漂浮，否则停靠。
    pub fn presentation(&self, id: &str) -> Option<ToolWindowPresentation> {
        let inner = self.inner.borrow();
        let state = &inner.entries.get(id)?.state;
        Some(if state.windowed {
            ToolWindowPresentation::Windowed
        } else if state.floating {
            ToolWindowPresentation::Floating
        } else {
            ToolWindowPresentation::Docked
        })
    }

    fn update_state(&self, id: &str, apply: impl FnOnce(&mut ToolWindowState)) -> bool {
        let mut inner = self.inner.borrow_mut();
        let Some(entry) = inner.entries.get_mut(id) else {
            return false;
        };
        apply(&mut entry.state);
        inner.revision = inner.revision.saturating_add(1);
        true
    }

    pub fn active_id(&self) -> Option<String> {
        self.inner.borrow().active_id.clone()
    }

    /// 懒创建内容并返回内容数量（首次访问才调用工厂）。
    pub fn ensure_contents(&self, id: &str) -> Option<usize> {
        let mut inner = self.inner.borrow_mut();
        let entry = inner.entries.get_mut(id)?;
        let count = entry.ensure_contents();
        inner.revision = inner.revision.saturating_add(1);
        Some(count)
    }

    pub fn contents(&self, id: &str) -> Option<Vec<Rc<dyn ToolWindowContent>>> {
        self.inner
            .borrow()
            .entries
            .get(id)
            .and_then(|entry| entry.contents.clone())
    }

    pub fn content_states(&self, id: &str) -> Vec<ContentState> {
        let inner = self.inner.borrow();
        let Some(entry) = inner.entries.get(id) else {
            return Vec::new();
        };
        entry
            .contents
            .as_ref()
            .map(|contents| {
                contents
                    .iter()
                    .enumerate()
                    .map(|(index, content)| ContentState {
                        id: content.id().to_string(),
                        title: content.title(),
                        selected: entry.selected_content == Some(index),
                        closable: entry.ep.can_close_contents,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn select_content(&self, id: &str, index: usize) -> bool {
        let mut inner = self.inner.borrow_mut();
        let Some(entry) = inner.entries.get_mut(id) else {
            return false;
        };
        let Some(contents) = entry.contents.as_ref() else {
            return false;
        };
        let Some(content) = contents.get(index) else {
            return false;
        };
        entry.selected_content = Some(index);
        entry.state.content_id = Some(content.id().to_string());
        inner.revision = inner.revision.saturating_add(1);
        let listeners = clone_listeners(&inner);
        drop(inner);
        notify(listeners, &ToolWindowEvent::ContentChanged(id.to_string()));
        true
    }

    pub fn add_content(&self, id: &str, content: Rc<dyn ToolWindowContent>) -> bool {
        let mut inner = self.inner.borrow_mut();
        let Some(entry) = inner.entries.get_mut(id) else {
            return false;
        };
        let contents = entry.contents.get_or_insert_with(Vec::new);
        contents.push(content);
        if entry.selected_content.is_none() {
            entry.selected_content = Some(0);
            entry.state.content_id = Some(contents[0].id().to_string());
        }
        inner.revision = inner.revision.saturating_add(1);
        true
    }

    pub fn close_content(&self, id: &str, index: usize) -> bool {
        let mut inner = self.inner.borrow_mut();
        let Some(entry) = inner.entries.get_mut(id) else {
            return false;
        };
        if !entry.ep.can_close_contents {
            return false;
        }
        let Some(contents) = entry.contents.as_mut() else {
            return false;
        };
        if index >= contents.len() {
            return false;
        }
        let removed = contents.remove(index);
        removed.dispose();
        if contents.is_empty() {
            entry.selected_content = None;
            entry.state.content_id = None;
        } else {
            let selected = entry.selected_content.unwrap_or(0).min(contents.len() - 1);
            entry.selected_content = Some(selected);
            entry.state.content_id = Some(contents[selected].id().to_string());
        }
        inner.revision = inner.revision.saturating_add(1);
        let listeners = clone_listeners(&inner);
        drop(inner);
        notify(listeners, &ToolWindowEvent::ContentChanged(id.to_string()));
        true
    }

    pub fn subscribe(
        &self,
        listener: impl Fn(&ToolWindowEvent) + 'static,
    ) -> ToolWindowSubscription {
        let mut inner = self.inner.borrow_mut();
        let id = inner.next_listener;
        inner.next_listener = inner.next_listener.saturating_add(1);
        inner.listeners.push((id, Rc::new(listener)));
        drop(inner);
        ToolWindowSubscription {
            inner: Rc::clone(&self.inner),
            id,
        }
    }

    pub fn apply_layout_profile(&self, layout: &DesktopLayout) -> Vec<String> {
        self.apply_layout(layout.clone())
    }

    pub fn layout_snapshot(&self) -> DesktopLayout {
        self.snapshot()
    }

    pub fn content_map(&self) -> BTreeMap<String, Vec<ContentState>> {
        let inner = self.inner.borrow();
        inner
            .entries
            .keys()
            .filter_map(|id| {
                let states = self.content_states(id);
                (!states.is_empty()).then_some((id.clone(), states))
            })
            .collect()
    }
}

impl ToolWindowManager for ToolWindowManagerImpl {
    fn register(&self, ep: ToolWindowEP) -> Result<(), String> {
        self.register_ep(ep)
    }

    fn unregister(&self, id: &str) -> bool {
        let mut inner = self.inner.borrow_mut();
        let removed = inner.entries.remove(id).is_some();
        if removed {
            inner.order.retain(|candidate| candidate != id);
            if inner.active_id.as_deref() == Some(id) {
                inner.active_id = None;
            }
            inner.revision = inner.revision.saturating_add(1);
            let listeners = clone_listeners(&inner);
            drop(inner);
            notify(listeners, &ToolWindowEvent::Unregistered(id.to_string()));
        }
        removed
    }

    fn tool_window_ids(&self) -> Vec<String> {
        self.inner.borrow().order.clone()
    }

    fn state(&self, id: &str) -> Option<ToolWindowState> {
        self.inner
            .borrow()
            .entries
            .get(id)
            .map(|entry| entry.state.clone())
    }

    fn show(&self, id: &str) -> bool {
        let mut inner = self.inner.borrow_mut();
        let Some(entry) = inner.entries.get_mut(id) else {
            return false;
        };
        entry.state.visible = true;
        inner.revision = inner.revision.saturating_add(1);
        let listeners = clone_listeners(&inner);
        drop(inner);
        notify(listeners, &ToolWindowEvent::Shown(id.to_string()));
        true
    }

    fn hide(&self, id: &str) -> bool {
        let mut inner = self.inner.borrow_mut();
        let Some(entry) = inner.entries.get_mut(id) else {
            return false;
        };
        entry.state.visible = false;
        entry.active = false;
        if inner.active_id.as_deref() == Some(id) {
            inner.active_id = None;
        }
        inner.revision = inner.revision.saturating_add(1);
        let listeners = clone_listeners(&inner);
        drop(inner);
        notify(listeners, &ToolWindowEvent::Hidden(id.to_string()));
        true
    }

    fn activate(&self, id: &str) -> bool {
        let mut inner = self.inner.borrow_mut();
        let Some(entry) = inner.entries.get_mut(id) else {
            return false;
        };
        entry.state.visible = true;
        entry.active = true;
        for (other_id, other) in inner.entries.iter_mut() {
            if other_id != id {
                other.active = false;
            }
        }
        inner.active_id = Some(id.to_string());
        inner.revision = inner.revision.saturating_add(1);
        let listeners = clone_listeners(&inner);
        drop(inner);
        notify(listeners, &ToolWindowEvent::Activated(id.to_string()));
        true
    }

    fn is_visible(&self, id: &str) -> bool {
        self.inner
            .borrow()
            .entries
            .get(id)
            .is_some_and(|entry| entry.state.visible)
    }

    fn snapshot(&self) -> DesktopLayout {
        let inner = self.inner.borrow();
        let tool_windows = inner
            .order
            .iter()
            .filter_map(|id| inner.entries.get(id).map(|entry| entry.state.clone()))
            .collect();
        let contents = inner
            .entries
            .iter()
            .filter_map(|(id, entry)| {
                entry.contents.as_ref().and_then(|contents| {
                    let states: Vec<ContentState> = contents
                        .iter()
                        .enumerate()
                        .map(|(index, content)| ContentState {
                            id: content.id().to_string(),
                            title: content.title(),
                            selected: entry.selected_content == Some(index),
                            closable: entry.ep.can_close_contents,
                        })
                        .collect();
                    (!states.is_empty()).then_some((id.clone(), states))
                })
            })
            .collect();
        DesktopLayout {
            version: 1,
            tool_windows,
            contents,
        }
    }

    fn apply_layout(&self, layout: DesktopLayout) -> Vec<String> {
        let mut failures = Vec::new();
        let mut inner = self.inner.borrow_mut();
        for state in &layout.tool_windows {
            let Some(entry) = inner.entries.get_mut(&state.id) else {
                failures.push(format!("未知工具窗口: {}", state.id));
                continue;
            };
            entry.state = state.clone();
            entry.ep.anchor = state.anchor;
            entry.ep.split = state.is_split;
        }
        if !layout.tool_windows.is_empty() {
            inner.revision = inner.revision.saturating_add(1);
        }
        let listeners = clone_listeners(&inner);
        drop(inner);
        if failures.len() < layout.tool_windows.len() {
            notify(listeners, &ToolWindowEvent::LayoutChanged);
        }
        failures
    }
}

fn clone_listeners(inner: &ManagerInner) -> Vec<ToolWindowListener> {
    inner
        .listeners
        .iter()
        .map(|(_, listener)| Rc::clone(listener))
        .collect()
}

fn notify(listeners: Vec<ToolWindowListener>, event: &ToolWindowEvent) {
    for listener in listeners {
        listener(event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{IntoElement as _, ParentElement as _, div};
    use keyide_platform::tool_windows::ToolWindowExtensions;
    use std::cell::Cell;

    struct FakeContent {
        id: &'static str,
        title: &'static str,
        disposed: Rc<Cell<u32>>,
    }

    impl ToolWindowContent for FakeContent {
        fn id(&self) -> &str {
            self.id
        }

        fn title(&self) -> String {
            self.title.to_string()
        }

        fn render(&self, _window: &mut Window, _cx: &mut App) -> AnyElement {
            div().child(self.title).into_any_element()
        }

        fn dispose(&self) {
            self.disposed.set(self.disposed.get() + 1);
        }
    }

    struct FakeFactory {
        created: Rc<Cell<u32>>,
        disposed: Rc<Cell<u32>>,
        contents: Vec<(&'static str, &'static str)>,
        applicable: bool,
    }

    impl ToolWindowFactory for FakeFactory {
        fn create_tool_window_content(&self) -> Vec<Rc<dyn ToolWindowContent>> {
            self.created.set(self.created.get() + 1);
            self.contents
                .iter()
                .map(|(id, title)| {
                    Rc::new(FakeContent {
                        id,
                        title,
                        disposed: Rc::clone(&self.disposed),
                    }) as Rc<dyn ToolWindowContent>
                })
                .collect()
        }

        fn is_applicable(&self) -> bool {
            self.applicable
        }
    }

    fn fake_factory(created: Rc<Cell<u32>>, disposed: Rc<Cell<u32>>) -> Rc<dyn ToolWindowFactory> {
        Rc::new(FakeFactory {
            created,
            disposed,
            contents: vec![("tree", "项目"), ("structure", "结构")],
            applicable: true,
        })
    }

    #[test]
    fn tool_window_is_lazily_created_and_content_tabs_work() {
        let manager = ToolWindowManagerImpl::new();
        let created = Rc::new(Cell::new(0));
        let disposed = Rc::new(Cell::new(0));
        manager.register_factory(
            "project",
            fake_factory(Rc::clone(&created), Rc::clone(&disposed)),
        );
        manager
            .register_ep(
                ToolWindowEP::new("project", "项目", ToolWindowAnchor::Left)
                    .with_factory_key("project")
                    .with_order(0),
            )
            .unwrap();
        assert_eq!(created.get(), 0, "注册不触发懒创建");
        assert_eq!(manager.ensure_contents("project"), Some(2));
        assert_eq!(created.get(), 1);
        assert_eq!(manager.content_states("project").len(), 2);
        assert!(manager.select_content("project", 1));
        assert!(manager.content_states("project")[1].selected);
        assert!(manager.add_content(
            "project",
            Rc::new(FakeContent {
                id: "third",
                title: "第三",
                disposed: Rc::clone(&disposed),
            })
        ));
        assert_eq!(manager.content_states("project").len(), 3);
        assert!(manager.close_content("project", 2));
        assert_eq!(disposed.get(), 1);
        assert_eq!(
            manager.ensure_contents("project"),
            Some(2),
            "已创建不重复调用工厂"
        );
        assert_eq!(created.get(), 1);
    }

    #[test]
    fn floating_windowed_auto_hide_compact_rect_and_layout_round_trip() {
        let manager = ToolWindowManagerImpl::new();
        manager
            .register_ep(
                ToolWindowEP::new("terminal", "终端", ToolWindowAnchor::Bottom)
                    .with_factory_key("terminal")
                    .with_order(0),
            )
            .unwrap();
        assert_eq!(
            manager.presentation("terminal"),
            Some(ToolWindowPresentation::Docked)
        );
        assert!(manager.set_floating("terminal", true));
        assert_eq!(
            manager.presentation("terminal"),
            Some(ToolWindowPresentation::Floating)
        );
        assert!(manager.state("terminal").unwrap().floating);
        // 窗口化与漂浮互斥
        assert!(manager.set_windowed("terminal", true));
        let state = manager.state("terminal").unwrap();
        assert!(state.windowed && !state.floating);
        assert_eq!(
            manager.presentation("terminal"),
            Some(ToolWindowPresentation::Windowed)
        );
        assert!(manager.set_auto_hide("terminal", true));
        assert!(manager.set_compact("terminal", true));
        let rect = ToolWindowRect::new(120.0, 80.0, 640.0, 480.0);
        assert!(manager.set_rect("terminal", rect));
        // 非法矩形拒绝且不污染状态
        assert!(!manager.set_rect("terminal", ToolWindowRect::new(0.0, 0.0, f32::NAN, 10.0)));
        assert!(!manager.set_rect("terminal", ToolWindowRect::new(0.0, 0.0, 0.0, 10.0)));
        assert_eq!(manager.state("terminal").unwrap().rect, Some(rect));
        // 快照序列化往返保留扩展状态
        let snapshot = manager.snapshot();
        let json = keyide_platform::serde_json::to_string(&snapshot).expect("序列化布局");
        let decoded: DesktopLayout =
            keyide_platform::serde_json::from_str(&json).expect("反序列化布局");
        assert_eq!(decoded, snapshot);
        let saved = decoded.tool_window("terminal").unwrap();
        assert!(saved.windowed && saved.auto_hide && saved.compact);
        assert_eq!(saved.rect, Some(rect));
        // 兼容旧布局 JSON（缺省新字段）
        let legacy = keyide_platform::serde_json::json!({
            "id": "terminal",
            "anchor": "bottom",
            "order": 0,
            "visible": true,
            "is_split": false,
            "maximized": false
        });
        let decoded: ToolWindowState =
            keyide_platform::serde_json::from_value(legacy).expect("旧布局兼容");
        assert!(!decoded.floating && !decoded.windowed && !decoded.auto_hide && !decoded.compact);
        assert_eq!(decoded.rect, None);
        // 未知 id 安全返回
        assert!(!manager.set_floating("missing", true));
        assert_eq!(manager.presentation("missing"), None);
    }

    #[test]
    fn visibility_anchor_split_maximize_events_and_layout_round_trip() {
        let manager = ToolWindowManagerImpl::new();
        manager
            .register_ep(
                ToolWindowEP::new("terminal", "终端", ToolWindowAnchor::Bottom)
                    .with_order(2)
                    .with_extensions(ToolWindowExtensions::NONE.with_maximizable()),
            )
            .unwrap();
        manager
            .register_ep(ToolWindowEP::new("project", "项目", ToolWindowAnchor::Left).with_order(1))
            .unwrap();
        assert_eq!(manager.tool_window_ids(), vec!["project", "terminal"]);
        let events = Rc::new(RefCell::new(Vec::new()));
        let log = Rc::clone(&events);
        let subscription = manager.subscribe(move |event| log.borrow_mut().push(event.clone()));
        assert!(manager.activate("terminal"));
        assert!(manager.is_visible("terminal"));
        assert_eq!(manager.active_id().as_deref(), Some("terminal"));
        assert!(manager.hide("terminal"));
        assert!(!manager.is_visible("terminal"));
        assert!(manager.toggle("terminal"));
        assert!(manager.is_visible("terminal"));
        assert!(manager.set_anchor("project", ToolWindowAnchor::Right));
        assert!(manager.set_split("project", true));
        assert!(manager.set_maximized("terminal", true));
        assert_eq!(
            manager.state("project").unwrap().anchor,
            ToolWindowAnchor::Right
        );
        assert!(manager.state("project").unwrap().is_split);
        assert!(manager.state("terminal").unwrap().maximized);
        assert!(
            matches!(events.borrow().first(), Some(ToolWindowEvent::Activated(id)) if id == "terminal")
        );
        drop(subscription);
        let snapshot = manager.snapshot();
        assert_eq!(snapshot.tool_windows.len(), 2);
        let failures = manager.apply_layout(snapshot);
        assert!(failures.is_empty());
        let mut bad = manager.snapshot();
        bad.tool_windows
            .push(ToolWindowState::new("missing", ToolWindowAnchor::Left, 9));
        let failures = manager.apply_layout(bad);
        assert_eq!(failures, vec!["未知工具窗口: missing".to_string()]);
    }

    #[test]
    fn owner_cleanup_removes_tool_windows_and_factories_are_optional() {
        let manager = ToolWindowManagerImpl::new();
        manager
            .register_ep_with_owner(
                ToolWindowEP::new("plugin.a", "插件 A", ToolWindowAnchor::Right),
                Some("plugin-a"),
            )
            .unwrap();
        manager
            .register_ep_with_owner(
                ToolWindowEP::new("plugin.b", "插件 B", ToolWindowAnchor::Right),
                Some("plugin-b"),
            )
            .unwrap();
        assert_eq!(manager.ensure_contents("plugin.a"), Some(0));
        assert_eq!(
            manager.unregister_owner("plugin-a"),
            vec!["plugin.a".to_string()]
        );
        assert!(!manager.tool_window_ids().contains(&"plugin.a".to_string()));
        assert!(manager.tool_window_ids().contains(&"plugin.b".to_string()));
        assert_eq!(
            manager.register_ep(ToolWindowEP::new(
                "plugin.b",
                "重复",
                ToolWindowAnchor::Left
            )),
            Err("工具窗口 id 重复登记: plugin.b".to_string())
        );
    }
}
