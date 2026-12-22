//! 提交面板（UIF-7 阶段 3k 起迁入 `keyide-plugin-git`；根包保留薄出口与面板集成测试）。

#[allow(unused_imports)] // 根包过渡期薄出口（F-10 删除）
pub use keyide_plugin_git::commit::CommitPanel;

#[cfg(test)]
use crate::theme;
#[cfg(test)]
use gpui_kit::AppContext as _;
#[cfg(test)]
use gpui_kit::Hsla;
#[cfg(test)]
pub use keyide_plugin_git::commit::{
    COMMIT_BUTTON_ID, MESSAGE_ID, PANEL_ID, PUSH_BUTTON_ID, TREE_ID,
};

#[cfg(test)]
mod tests;
