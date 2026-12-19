//! 动作状态版本源（UIF-7 阶段 3z）：谁改状态谁 `bump`，载体经 `carrier::watch` 观察重算。

use gpui_kit::{App, Global};

/// 动作系统对外暴露的状态版本号。
#[derive(Default)]
pub struct ActionState {
    pub revision: u64,
}

impl Global for ActionState {}

/// 装配值：启动时 `set_global` 成 `default_global`。
pub fn install(cx: &mut App) {
    cx.set_global(ActionState::default());
}

/// 状态变了：把版本号 +1 并返回新值。
pub fn bump(cx: &mut App) -> u64 {
    let state = cx.global_mut::<ActionState>();
    state.revision += 1;
    state.revision
}
