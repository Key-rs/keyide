//! 差异面板（UIF-7 阶段 3j 起迁入 `keyide-plugin-git`；根包保留薄出口与面板集成测试）。

#[allow(unused_imports)] // 根包过渡期薄出口（F-10 删除）
pub use keyide_plugin_git::diff::DiffPanel;

#[cfg(test)]
use crate::theme;
#[cfg(test)]
use crate::vcs::VcsRuntime;
#[cfg(test)]
use gpui_kit::{Entity, Hsla};

#[cfg(test)]
mod tests;
