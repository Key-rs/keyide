//! 调试面板（UIF-7 阶段 3s 起迁入 `keyide_ui::panels::debug`；根包保留薄出口与集成测试）。

pub use keyide_ui::panels::debug::DebugPanel;

#[cfg(test)]
mod tests;
