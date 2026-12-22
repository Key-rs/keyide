//! 通用面板动作（UIF-7 阶段 3k）：提交面板请求显示差异面板。

use gpui_kit::Action;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = vcs, no_json)]
pub struct ShowDiffAction;
