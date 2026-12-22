//! 动作状态版本源（UIF-7 阶段 3z 起迁入 `keyide_ui::api::actions::state`；根包保留薄出口与集成测试）。

#[allow(unused_imports)] // 根包过渡期薄出口
pub use keyide_ui::api::actions::state::{ActionState, bump, install};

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
