//! 目标面板（UIF-7 阶段 3l 起迁入 `keyide-plugin-cmake`；根包保留薄出口与集成测试）。

#[allow(unused_imports)] // 根包过渡期薄出口（F-10 删除）
pub use keyide_plugin_cmake::targets::TargetsPanel;

#[cfg(test)]
use crate::plugin::PanelFacts;

#[cfg(test)]
mod tests;
