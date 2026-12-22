//! 调试面板（UIF-7 阶段 3s 起迁入 `keyide_ui::api::panels::debug`；根包保留薄出口与集成测试）。

#[allow(unused_imports)] // 根包过渡期薄出口（F-10 删除）
pub use keyide_ui::api::panels::debug::DebugPanel;

#[cfg(test)]
mod tests;
