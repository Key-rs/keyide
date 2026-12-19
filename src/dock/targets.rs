//! 目标面板（UIF-7 阶段 3l 起迁入 `keyide-plugin-cmake`；根包保留薄出口与集成测试）。

pub use keyide_plugin_cmake::targets::TargetsPanel;

#[cfg(test)]
use crate::plugin::PanelFacts;

#[cfg(test)]
mod tests;
