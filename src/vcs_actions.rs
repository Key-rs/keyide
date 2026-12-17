//! VCS 相关产品动作（P5）：提交面板选中文件后请求显示 Diff 面板。

use gpui_kit::Action;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = vcs, no_json)]
pub struct ShowDiffAction;
