//! 对话框数据契约（UIF-2）：`ValidationInfo` / `Modality`。
//!
//! 对应 IntelliJ `DialogPanel`/`ComponentValidator`/`ModalityState` 的中性部分；
//! 宿主实现见 `keyide-ui::dialogs`。

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt;
use std::rc::Rc;

/// 校验错误信息（对应 `ValidationInfo`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidationInfo {
    pub message: String,
}

impl ValidationInfo {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for ValidationInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ValidationInfo {}

/// 对话框模态性（映射到窗口模态栈/输入拦截）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Modality {
    #[default]
    Modal,
    NonModal,
}

impl Modality {
    pub fn is_modal(self) -> bool {
        matches!(self, Self::Modal)
    }
}

/// 模态状态（对应 IntelliJ `ModalityState`）：记录模态层级；输入路由用它判断
/// 目标层是否被更高层模态阻塞。`NON_MODAL` 永不阻塞，`ANY` 表示任意模态状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ModalityState {
    level: u32,
    modal: bool,
    any: bool,
}

impl Default for ModalityState {
    fn default() -> Self {
        Self::NON_MODAL
    }
}

impl ModalityState {
    /// 无模态（普通窗口层）。
    pub const NON_MODAL: Self = Self {
        level: 0,
        modal: false,
        any: false,
    };

    /// 任意模态状态（不受模态阻塞影响，例如系统级输入）。
    pub const ANY: Self = Self {
        level: u32::MAX,
        modal: false,
        any: true,
    };

    /// 第 `level` 层模态（level >= 1；0 归一为无模态）。
    pub fn modal(level: u32) -> Self {
        if level == 0 {
            Self::NON_MODAL
        } else {
            Self {
                level,
                modal: true,
                any: false,
            }
        }
    }

    pub fn level(self) -> u32 {
        self.level
    }

    pub fn is_modal(self) -> bool {
        self.modal
    }

    pub fn is_any(self) -> bool {
        self.any
    }

    /// 目标状态是否被 `blocker` 阻塞（更高层模态阻塞低层；ANY 不被阻塞）。
    pub fn blocked_by(self, blocker: Self) -> bool {
        if self.any || !blocker.modal {
            return false;
        }
        self.level < blocker.level
    }

    /// 同一模态层级（IntelliJ `ModalityState.equals` 语义：层级相同即等价）。
    pub fn is_equivalent(self, other: Self) -> bool {
        self.any == other.any && self.level == other.level && self.modal == other.modal
    }
}

/// 活跃 UI 事务表（中性；主线程单写者语义由宿主在 UI 层执行）。
#[derive(Clone, Default)]
pub struct TransactionTracker {
    inner: Rc<RefCell<BTreeMap<u64, String>>>,
    next_id: Rc<RefCell<u64>>,
}

impl TransactionTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// 开启一个命名事务；`TransactionGuard::drop` 或 `release` 自动结束。
    pub fn begin(&self, label: impl Into<String>) -> TransactionGuard {
        let id = {
            let mut next = self.next_id.borrow_mut();
            *next = next.saturating_add(1);
            *next
        };
        self.inner.borrow_mut().insert(id, label.into());
        TransactionGuard {
            id,
            tracker: self.clone(),
            released: false,
        }
    }

    pub fn active_count(&self) -> usize {
        self.inner.borrow().len()
    }

    pub fn active_labels(&self) -> Vec<String> {
        self.inner.borrow().values().cloned().collect()
    }

    pub fn is_active(&self, id: u64) -> bool {
        self.inner.borrow().contains_key(&id)
    }

    fn release(&self, id: u64) {
        self.inner.borrow_mut().remove(&id);
    }
}

/// 事务守卫（对应 IntelliJ `TransactionGuard`）：Drop 时结束事务，支持显式释放与幂等。
pub struct TransactionGuard {
    id: u64,
    tracker: TransactionTracker,
    released: bool,
}

impl TransactionGuard {
    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn is_active(&self) -> bool {
        !self.released && self.tracker.is_active(self.id)
    }

    pub fn release(mut self) {
        self.finish();
    }

    fn finish(&mut self) {
        if !self.released {
            self.tracker.release(self.id);
            self.released = true;
        }
    }
}

impl Drop for TransactionGuard {
    fn drop(&mut self) {
        self.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modality_state_orders_levels_and_blocks_lower_layers_but_not_any() {
        let base = ModalityState::NON_MODAL;
        let modal_1 = ModalityState::modal(1);
        let modal_2 = ModalityState::modal(2);
        assert_eq!(ModalityState::modal(0), base);
        assert!(!base.is_modal());
        assert!(modal_1.is_modal());
        assert_eq!(modal_1.level(), 1);
        assert!(base.blocked_by(modal_1));
        assert!(modal_1.blocked_by(modal_2));
        assert!(!modal_2.blocked_by(modal_1));
        assert!(!modal_1.blocked_by(modal_1));
        assert!(!ModalityState::ANY.blocked_by(modal_2));
        assert!(ModalityState::ANY.is_any());
        assert!(!base.blocked_by(base));
        assert!(modal_1.is_equivalent(ModalityState::modal(1)));
        assert!(!modal_1.is_equivalent(modal_2));
        assert!(modal_1 < modal_2);
    }

    #[test]
    fn transaction_guard_releases_on_drop_and_is_idempotent() {
        let tracker = TransactionTracker::new();
        assert_eq!(tracker.active_count(), 0);
        let guard_a = tracker.begin("设置写入");
        let guard_b = tracker.begin("文档提交");
        assert_eq!(tracker.active_count(), 2);
        assert_eq!(tracker.active_labels().len(), 2);
        let id_a = guard_a.id();
        assert!(tracker.is_active(id_a));
        drop(guard_a);
        assert!(!tracker.is_active(id_a));
        assert_eq!(tracker.active_count(), 1);
        guard_b.release();
        assert_eq!(tracker.active_count(), 0);
        // Clone 共享同一事务表
        let clone = tracker.clone();
        let guard_c = clone.begin("嵌套");
        assert_eq!(tracker.active_count(), 1);
        drop(guard_c);
        assert_eq!(tracker.active_count(), 0);
        assert_eq!(tracker.active_labels(), Vec::<String>::new());
    }
}
