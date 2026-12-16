//! 状态版本源：谁的状态变了谁 `bump`，载体经 `carrier::watch` 订阅重算（spec §5 第 4 步）。
//!
//! 选 gpui `Global` 而不是自建监听表：`global_mut` 会推 `NotifyGlobalObservers`
//! （`gpui-0.3.0/src/app.rs:2818`），同一次效果冲刷里同类型的多次修改按类型去重合并成一次通知
//! （`app.rs:2379` 的 `push_effect` + `app.rs:1039` 的 `pending_global_notifications`），
//! 观察者（`app.rs:2865`、`app/context.rs:163`）因此每轮至多回调一次，不会为连发的 bump 重算多遍。

use gpui_kit::{App, Global};

/// 动作系统所依赖状态的版本号。载体不关心**什么**变了，只关心"变了"。
#[derive(Default)]
pub struct ActionState {
    revision: u64,
}

impl Global for ActionState {}

/// 装初值。用 `set_global` 而不是 `default_global`：漏装要炸在明处（CONVENTIONS 决策记录）。
pub fn install(cx: &mut App) {
    cx.set_global(ActionState::default());
}

/// 状态变了，发一声。返回新版本号——生产里返回值可丢，测试拿它断递增。
pub fn bump(cx: &mut App) -> u64 {
    let state = cx.global_mut::<ActionState>();
    state.revision += 1;
    state.revision
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{ReadGlobal, TestAppContext};
    use std::cell::RefCell;
    use std::rc::Rc;

    #[gpui_kit::test]
    fn install_sets_the_revision_to_zero(cx: &mut TestAppContext) {
        cx.update(crate::app::init);
        cx.read(|cx| assert_eq!(ActionState::global(cx).revision, 0));
    }

    #[gpui_kit::test]
    fn bump_returns_a_running_revision(cx: &mut TestAppContext) {
        cx.update(crate::app::init);
        cx.update(|cx| {
            assert_eq!(bump(cx), 1);
            assert_eq!(bump(cx), 2);
        });
        cx.read(|cx| assert_eq!(ActionState::global(cx).revision, 2));
    }

    #[gpui_kit::test]
    fn bumps_in_one_update_coalesce_into_a_single_observer_call(cx: &mut TestAppContext) {
        // 观察者每轮至多回调一次是 `carrier::watch` 不重复重算的前提，也是选 Global 广播的理由；
        // 把它钉成断言：同一次 update 里连发两次 bump，回调只来一次且看到的是终值。
        cx.update(crate::app::init);
        let seen = Rc::new(RefCell::new(Vec::new()));
        let log = seen.clone();
        let subscription = cx.update(|cx| {
            cx.observe_global::<ActionState>(move |cx| {
                log.borrow_mut().push(ActionState::global(cx).revision);
            })
        });
        cx.update(|cx| {
            assert_eq!(bump(cx), 1);
            assert_eq!(bump(cx), 2);
        });
        assert_eq!(
            *seen.borrow(),
            vec![2],
            "同轮两次 bump 该合并成一次回调、看到终值 2"
        );
        drop(subscription);
    }
}
