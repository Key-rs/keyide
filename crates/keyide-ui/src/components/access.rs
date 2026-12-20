//! 组件/UI 横切生命周期与无障碍（G-6）：`ClientProperties`、`UiThreadGuard`、
//! `UiDisposeScope`（包装平台 `Disposer`）、`AccessibilityNode`/`AccessibilityTree`。

use std::any::Any;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::thread::ThreadId;

use keyide_platform::disposer::Disposer;

/// 组件属性表（对应 IntelliJ `ClientProperty`）：按 key 存任意类型值。
#[derive(Default)]
pub struct ClientProperties {
    properties: RefCell<BTreeMap<String, Rc<dyn Any>>>,
}

impl ClientProperties {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn put<T: 'static>(&self, key: impl Into<String>, value: T) -> Option<Rc<dyn Any>> {
        self.properties
            .borrow_mut()
            .insert(key.into(), Rc::new(value))
    }

    pub fn get<T: 'static>(&self, key: &str) -> Option<Rc<T>> {
        let value = self.properties.borrow().get(key).cloned()?;
        value.downcast::<T>().ok()
    }

    pub fn contains(&self, key: &str) -> bool {
        self.properties.borrow().contains_key(key)
    }

    pub fn remove(&self, key: &str) -> bool {
        self.properties.borrow_mut().remove(key).is_some()
    }

    pub fn len(&self) -> usize {
        self.properties.borrow().len()
    }

    pub fn is_empty(&self) -> bool {
        self.properties.borrow().is_empty()
    }

    pub fn clear(&self) {
        self.properties.borrow_mut().clear();
    }
}

/// UI 线程亲和断言（对应 `@RequiresEdt` 的轻量运行时检查）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UiThreadGuard {
    ui_thread: ThreadId,
}

impl UiThreadGuard {
    /// 在当前线程创建守卫（宿主主线程调用）。
    pub fn capture_current() -> Self {
        Self {
            ui_thread: std::thread::current().id(),
        }
    }

    pub fn is_ui_thread(&self) -> bool {
        std::thread::current().id() == self.ui_thread
    }

    pub fn assert_ui_thread(&self, operation: &str) -> Result<(), String> {
        if self.is_ui_thread() {
            Ok(())
        } else {
            Err(format!("{operation} 必须在 UI 线程执行"))
        }
    }
}

/// UI 作用域释放器：包装平台 `Disposer`，提供组件清理/子作用域。
#[derive(Clone)]
pub struct UiDisposeScope {
    disposer: Rc<Disposer>,
}

impl Default for UiDisposeScope {
    fn default() -> Self {
        Self::new()
    }
}

impl UiDisposeScope {
    pub fn new() -> Self {
        Self {
            disposer: Disposer::new(),
        }
    }

    pub fn register(&self, cleanup: impl FnOnce() + 'static) {
        self.disposer.register(cleanup);
    }

    pub fn child(&self) -> Self {
        Self {
            disposer: self.disposer.create_child(),
        }
    }

    pub fn is_disposed(&self) -> bool {
        self.disposer.is_disposed()
    }

    pub fn dispose(&self) {
        self.disposer.dispose();
    }
}

/// 无障碍角色（对应 IntelliJ `AccessibleContext`/ARIA role 语义）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AccessibleRole {
    Panel,
    Button,
    CheckBox,
    Radio,
    TextField,
    ComboBox,
    List,
    Tree,
    Table,
    Tab,
    Menu,
    MenuItem,
    Dialog,
    StatusBar,
    Tooltip,
    Notification,
}

impl AccessibleRole {
    pub fn label(self) -> &'static str {
        match self {
            Self::Panel => "panel",
            Self::Button => "button",
            Self::CheckBox => "checkbox",
            Self::Radio => "radio",
            Self::TextField => "textbox",
            Self::ComboBox => "combobox",
            Self::List => "list",
            Self::Tree => "tree",
            Self::Table => "table",
            Self::Tab => "tab",
            Self::Menu => "menu",
            Self::MenuItem => "menuitem",
            Self::Dialog => "dialog",
            Self::StatusBar => "statusbar",
            Self::Tooltip => "tooltip",
            Self::Notification => "notification",
        }
    }
}

/// 无障碍节点（角色/名称/描述/状态/子节点）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccessibilityNode {
    pub id: String,
    pub role: AccessibleRole,
    pub name: String,
    pub description: Option<String>,
    pub focusable: bool,
    pub disabled: bool,
    pub selected: bool,
    pub expanded: Option<bool>,
    pub children: Vec<AccessibilityNode>,
}

impl AccessibilityNode {
    pub fn new(id: impl Into<String>, role: AccessibleRole, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            role,
            name: name.into(),
            description: None,
            focusable: true,
            disabled: false,
            selected: false,
            expanded: None,
            children: Vec::new(),
        }
    }

    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = Some(expanded);
        self
    }

    pub fn with_child(mut self, child: AccessibilityNode) -> Self {
        self.children.push(child);
        self
    }

    /// 节点及其子节点的可聚焦 id 遍历顺序（先序；禁用节点不可聚焦）。
    pub fn focus_order(&self) -> Vec<String> {
        let mut out = Vec::new();
        self.collect_focus_order(&mut out);
        out
    }

    fn collect_focus_order(&self, out: &mut Vec<String>) {
        if self.focusable && !self.disabled {
            out.push(self.id.clone());
        }
        for child in &self.children {
            child.collect_focus_order(out);
        }
    }

    /// 只在可见展开分支内遍历：折叠子节点（`expanded == Some(false)`）不下钻。
    pub fn visible_focus_order(&self) -> Vec<String> {
        let mut out = Vec::new();
        self.collect_visible_focus(&mut out);
        out
    }

    fn collect_visible_focus(&self, out: &mut Vec<String>) {
        if self.focusable && !self.disabled {
            out.push(self.id.clone());
        }
        if self.expanded == Some(false) {
            return;
        }
        for child in &self.children {
            child.collect_visible_focus(out);
        }
    }

    pub fn find(&self, id: &str) -> Option<&AccessibilityNode> {
        if self.id == id {
            return Some(self);
        }
        self.children.iter().find_map(|child| child.find(id))
    }
}

/// 无障碍树：焦点遍历、按 id 查找与校验（唯一 id/非空名称）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccessibilityTree {
    pub root: AccessibilityNode,
}

impl AccessibilityTree {
    pub fn new(root: AccessibilityNode) -> Self {
        Self { root }
    }

    pub fn focus_order(&self) -> Vec<String> {
        self.root.focus_order()
    }

    pub fn visible_focus_order(&self) -> Vec<String> {
        self.root.visible_focus_order()
    }

    pub fn find(&self, id: &str) -> Option<&AccessibilityNode> {
        self.root.find(id)
    }

    /// 校验所有节点 id 唯一、名称非空、角色合法。
    pub fn validate(&self) -> Result<(), String> {
        fn walk(node: &AccessibilityNode, seen: &mut Vec<String>) -> Result<(), String> {
            if node.id.trim().is_empty() {
                return Err("无障碍节点 id 不能为空".to_string());
            }
            if node.name.trim().is_empty() {
                return Err(format!("无障碍节点 {} 缺少名称", node.id));
            }
            if seen.iter().any(|id| id == &node.id) {
                return Err(format!("无障碍节点 id 重复: {}", node.id));
            }
            seen.push(node.id.clone());
            for child in &node.children {
                walk(child, seen)?;
            }
            Ok(())
        }
        let mut seen = Vec::new();
        walk(&self.root, &mut seen)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn client_properties_store_typed_values_and_remove() {
        let props = ClientProperties::new();
        assert!(props.is_empty());
        assert!(props.put("count", 7u32).is_none());
        assert!(props.put("count", 8u32).is_some());
        assert_eq!(props.get::<u32>("count").as_deref(), Some(&8));
        assert!(props.get::<String>("count").is_none());
        assert!(props.contains("count"));
        assert_eq!(props.len(), 1);
        assert!(props.remove("count"));
        assert!(!props.remove("count"));
        props.put("name", "abc".to_string());
        props.clear();
        assert!(props.is_empty());
    }

    #[test]
    fn ui_thread_guard_accepts_current_and_rejects_foreign_threads() {
        let guard = UiThreadGuard::capture_current();
        assert!(guard.is_ui_thread());
        assert!(guard.assert_ui_thread("apply").is_ok());
        let error = std::thread::spawn(move || guard.assert_ui_thread("apply"))
            .join()
            .expect("线程结束")
            .unwrap_err();
        assert!(error.contains("apply") && error.contains("UI 线程"));
    }

    #[test]
    fn dispose_scope_cascades_children_lifo_and_is_idempotent() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let scope = UiDisposeScope::new();
        let first = Rc::clone(&log);
        scope.register(move || first.borrow_mut().push("parent-1"));
        let second = Rc::clone(&log);
        scope.register(move || second.borrow_mut().push("parent-2"));
        let child = scope.child();
        let child_log = Rc::clone(&log);
        child.register(move || child_log.borrow_mut().push("child"));
        assert!(!scope.is_disposed());
        scope.dispose();
        assert!(scope.is_disposed());
        assert!(child.is_disposed());
        assert_eq!(*log.borrow(), vec!["child", "parent-2", "parent-1"]);
        scope.dispose();
        assert_eq!(log.borrow().len(), 3, "重复释放幂等");
        // 已释放作用域注册的清理立即执行
        let late = Rc::new(Cell::new(false));
        let late_clone = Rc::clone(&late);
        scope.register(move || late_clone.set(true));
        assert!(late.get());
    }

    #[test]
    fn accessibility_tree_validates_names_ids_and_focus_traversal() {
        let tree = AccessibilityTree::new(
            AccessibilityNode::new("dialog", AccessibleRole::Dialog, "设置")
                .expanded(true)
                .with_child(
                    AccessibilityNode::new("tab-general", AccessibleRole::Tab, "通用")
                        .selected(true),
                )
                .with_child(
                    AccessibilityNode::new("disabled-btn", AccessibleRole::Button, "应用")
                        .disabled(true),
                )
                .with_child(
                    AccessibilityNode::new("tree", AccessibleRole::Tree, "分类")
                        .expanded(false)
                        .with_child(AccessibilityNode::new(
                            "hidden-child",
                            AccessibleRole::MenuItem,
                            "隐藏子项",
                        )),
                )
                .with_child(
                    AccessibilityNode::new("static-label", AccessibleRole::Panel, "说明")
                        .focusable(false),
                ),
        );
        assert!(tree.validate().is_ok());
        assert_eq!(
            tree.focus_order(),
            vec!["dialog", "tab-general", "tree", "hidden-child"]
        );
        assert_eq!(
            tree.visible_focus_order(),
            vec!["dialog", "tab-general", "tree"]
        );
        let tab = tree.find("tab-general").expect("标签节点");
        assert_eq!(tab.role, AccessibleRole::Tab);
        assert_eq!(tab.role.label(), "tab");
        assert!(tab.selected);
        assert!(tree.find("missing").is_none());
        assert_eq!(AccessibleRole::Notification.label(), "notification");
        assert_eq!(
            AccessibilityNode::new("hint", AccessibleRole::Tooltip, "提示")
                .with_description("帮助")
                .description
                .as_deref(),
            Some("帮助")
        );

        // 重复 id / 空名称拒绝
        let duplicate = AccessibilityTree::new(
            AccessibilityNode::new("dup", AccessibleRole::Panel, "根").with_child(
                AccessibilityNode::new("dup", AccessibleRole::Button, "按钮"),
            ),
        );
        assert!(duplicate.validate().is_err());
        let unnamed =
            AccessibilityTree::new(AccessibilityNode::new("root", AccessibleRole::Panel, " "));
        assert!(unnamed.validate().is_err());
    }
}
