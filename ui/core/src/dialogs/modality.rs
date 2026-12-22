//! 模态栈 / 输入拦截 / 焦点归还（G-5，对应 parity checklist UI-RT-04）。
//!
//! 维护模态/非模态层栈：最高层模态阻塞其它层输入（`ModalityState::blocked_by`），
//! 弹出层通过 RAII `ModalGuard` 自动出栈并把焦点归还到进入前的组件。

use std::cell::RefCell;
use std::rc::Rc;

use keyide_platform::ui::dialog::{Modality, ModalityState};

/// 栈中的一层（模态对话框/弹出层/非模态浮层）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModalLayer {
    pub id: String,
    pub label: String,
    pub modality: Modality,
    pub state: ModalityState,
    /// 进入该层前的焦点标记（出栈时归还）。
    pub focus_before: Option<String>,
}

struct ModalityStackInner {
    layers: Vec<ModalLayer>,
    last_returned_focus: Option<String>,
    total_pushed: u64,
    total_popped: u64,
}

impl ModalityStackInner {
    fn modal_layers(&self) -> impl Iterator<Item = &ModalLayer> {
        self.layers.iter().filter(|layer| layer.modality.is_modal())
    }

    fn modal_depth_value(&self) -> u32 {
        self.modal_layers().count() as u32
    }

    fn top_modal(&self) -> Option<&ModalLayer> {
        self.modal_layers().last()
    }
}

/// 模态栈（按窗口持有；`ModalGuard` 共享同一内部栈）。
#[derive(Clone)]
pub struct ModalityStack {
    inner: Rc<RefCell<ModalityStackInner>>,
}

impl Default for ModalityStack {
    fn default() -> Self {
        Self::new()
    }
}

impl ModalityStack {
    pub fn new() -> Self {
        Self {
            inner: Rc::new(RefCell::new(ModalityStackInner {
                layers: Vec::new(),
                last_returned_focus: None,
                total_pushed: 0,
                total_popped: 0,
            })),
        }
    }

    /// 压入一层；返回 RAII 守卫，Drop 时自动出栈并归还焦点。
    pub fn push(
        &self,
        id: impl Into<String>,
        label: impl Into<String>,
        modality: Modality,
        focus_before: Option<&str>,
    ) -> ModalGuard {
        let id = id.into();
        let mut inner = self.inner.borrow_mut();
        let state = if modality.is_modal() {
            ModalityState::modal(inner.modal_depth_value() + 1)
        } else {
            ModalityState::NON_MODAL
        };
        inner.layers.push(ModalLayer {
            id: id.clone(),
            label: label.into(),
            modality,
            state,
            focus_before: focus_before.map(str::to_string),
        });
        inner.total_pushed = inner.total_pushed.saturating_add(1);
        drop(inner);
        ModalGuard {
            stack: self.clone(),
            id,
            active: true,
        }
    }

    pub fn push_modal(
        &self,
        id: impl Into<String>,
        label: impl Into<String>,
        focus_before: Option<&str>,
    ) -> ModalGuard {
        self.push(id, label, Modality::Modal, focus_before)
    }

    pub fn push_non_modal(
        &self,
        id: impl Into<String>,
        label: impl Into<String>,
        focus_before: Option<&str>,
    ) -> ModalGuard {
        self.push(id, label, Modality::NonModal, focus_before)
    }

    pub fn depth(&self) -> usize {
        self.inner.borrow().layers.len()
    }

    pub fn modal_depth(&self) -> usize {
        self.inner.borrow().modal_layers().count()
    }

    pub fn top(&self) -> Option<ModalLayer> {
        self.inner.borrow().layers.last().cloned()
    }

    pub fn top_modal(&self) -> Option<ModalLayer> {
        self.inner.borrow().top_modal().cloned()
    }

    pub fn layers(&self) -> Vec<ModalLayer> {
        self.inner.borrow().layers.clone()
    }

    pub fn contains(&self, id: &str) -> bool {
        self.inner
            .borrow()
            .layers
            .iter()
            .any(|layer| layer.id == id)
    }

    /// 当前模态状态（最高层模态的层级；无模态为 `NON_MODAL`）。
    pub fn current_modality(&self) -> ModalityState {
        self.inner
            .borrow()
            .top_modal()
            .map_or(ModalityState::NON_MODAL, |layer| layer.state)
    }

    /// 指定层（`None` 表示主窗口底层；`Some("system")` 表示系统级输入）是否允许接收输入。
    pub fn allows_input(&self, target_layer: Option<&str>) -> bool {
        if target_layer == Some("system") {
            return true;
        }
        let inner = self.inner.borrow();
        match inner.top_modal() {
            None => true,
            Some(modal) => target_layer == Some(modal.id.as_str()),
        }
    }

    pub fn blocks_input(&self, target_layer: Option<&str>) -> bool {
        !self.allows_input(target_layer)
    }

    /// 最近一次出栈归还的焦点标记。
    pub fn last_returned_focus(&self) -> Option<String> {
        self.inner.borrow().last_returned_focus.clone()
    }

    pub fn lifecycle_counts(&self) -> (u64, u64) {
        let inner = self.inner.borrow();
        (inner.total_pushed, inner.total_popped)
    }

    fn pop(&self, id: &str) -> Option<ModalLayer> {
        let mut inner = self.inner.borrow_mut();
        let index = inner.layers.iter().rposition(|layer| layer.id == id)?;
        let was_top = index + 1 == inner.layers.len();
        let layer = inner.layers.remove(index);
        inner.total_popped = inner.total_popped.saturating_add(1);
        if was_top {
            inner.last_returned_focus = layer.focus_before.clone();
        }
        // 移除后重算剩余模态层的层级状态，保持 state.level 与模态深度一致。
        let mut modal_level = 0u32;
        for existing in inner.layers.iter_mut() {
            if existing.modality.is_modal() {
                modal_level += 1;
                existing.state = ModalityState::modal(modal_level);
            } else {
                existing.state = ModalityState::NON_MODAL;
            }
        }
        Some(layer)
    }
}

/// 模态层守卫：关闭/Drop 出栈并归还焦点（幂等）。
pub struct ModalGuard {
    stack: ModalityStack,
    id: String,
    active: bool,
}

impl ModalGuard {
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn modality_state(&self) -> ModalityState {
        self.stack
            .layers()
            .into_iter()
            .find(|layer| layer.id == self.id)
            .map_or(ModalityState::NON_MODAL, |layer| layer.state)
    }

    fn close_inner(&mut self) {
        if self.active {
            self.stack.pop(&self.id);
            self.active = false;
        }
    }

    pub fn close(mut self) {
        self.close_inner();
    }
}

impl Drop for ModalGuard {
    fn drop(&mut self) {
        self.close_inner();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modal_stack_blocks_lower_layers_and_returns_focus_in_order() {
        let stack = ModalityStack::new();
        assert_eq!(stack.depth(), 0);
        assert!(stack.allows_input(None));
        assert_eq!(stack.current_modality(), ModalityState::NON_MODAL);

        let guard1 = stack.push_modal("dialog-1", "设置", Some("editor"));
        assert_eq!(stack.depth(), 1);
        assert_eq!(stack.modal_depth(), 1);
        assert_eq!(stack.current_modality(), ModalityState::modal(1));
        assert_eq!(guard1.modality_state(), ModalityState::modal(1));
        assert!(!stack.allows_input(None), "模态层阻塞主窗口输入");
        assert!(stack.blocks_input(None));
        assert!(stack.allows_input(Some("dialog-1")));
        assert!(stack.allows_input(Some("system")));

        let guard2 = stack.push_modal("dialog-2", "确认", Some("dialog-1-input"));
        assert_eq!(stack.modal_depth(), 2);
        assert_eq!(stack.current_modality(), ModalityState::modal(2));
        assert_eq!(stack.top_modal().unwrap().id, "dialog-2");
        assert!(
            !stack.allows_input(Some("dialog-1")),
            "高层模态阻塞低层模态"
        );
        assert!(stack.allows_input(Some("dialog-2")));
        assert_eq!(guard2.modality_state(), ModalityState::modal(2));

        // 非模态浮层不增加模态深度，但仍受现存模态阻塞
        let guard3 = stack.push_non_modal("popup-1", "查找", Some("dialog-2-input"));
        assert_eq!(stack.depth(), 3);
        assert_eq!(stack.modal_depth(), 2);
        assert_eq!(stack.top().unwrap().id, "popup-1");
        assert!(!stack.allows_input(Some("popup-1")));
        assert!(stack.allows_input(Some("dialog-2")));
        guard3.close();
        assert_eq!(stack.depth(), 2);
        assert_eq!(
            stack.last_returned_focus().as_deref(),
            Some("dialog-2-input")
        );

        // 关闭顶层模态：焦点归还到 dialog-1，层级降回 1
        guard2.close();
        assert_eq!(stack.depth(), 1);
        assert_eq!(stack.current_modality(), ModalityState::modal(1));
        assert!(stack.allows_input(Some("dialog-1")));
        assert_eq!(
            stack.last_returned_focus().as_deref(),
            Some("dialog-1-input")
        );
        assert_eq!(stack.top_modal().unwrap().state, ModalityState::modal(1));

        // Drop 守卫同样出栈并归还进入前焦点
        drop(guard1);
        assert_eq!(stack.depth(), 0);
        assert!(stack.allows_input(None));
        assert_eq!(stack.last_returned_focus().as_deref(), Some("editor"));
        assert_eq!(stack.lifecycle_counts(), (3, 3));
    }

    #[test]
    fn closing_lower_layer_keeps_top_layer_and_recomputes_levels() {
        let stack = ModalityStack::new();
        let guard1 = stack.push_modal("a", "A", Some("base"));
        let guard2 = stack.push_modal("b", "B", Some("a-input"));
        assert_eq!(stack.current_modality(), ModalityState::modal(2));
        // 显式关闭非顶层守卫（异常清理路径）
        guard1.close();
        assert!(!stack.contains("a"));
        assert!(stack.contains("b"));
        assert_eq!(stack.modal_depth(), 1);
        assert_eq!(stack.current_modality(), ModalityState::modal(1));
        assert_eq!(stack.top_modal().unwrap().id, "b");
        assert!(stack.allows_input(Some("b")));
        guard2.close();
        assert_eq!(stack.depth(), 0);
        // 非模态层单独存在时不阻塞输入
        let popup = stack.push_non_modal("popup", "查找", Some("editor"));
        assert!(stack.allows_input(None));
        assert_eq!(stack.current_modality(), ModalityState::NON_MODAL);
        assert!(popup.is_active());
        popup.close();
        assert!(!stack.contains("popup"));
    }
}
