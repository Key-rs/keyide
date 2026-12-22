//! 终端面板（UIF-7 阶段 3i 起迁入 `keyide-ui::panels::terminal`；根包保留薄出口与面板集成测试）。

#[allow(unused_imports)] // 根包过渡期薄出口（F-10 删除）
pub use keyide_ui::api::panels::terminal::TerminalPanel;

#[cfg(test)]
mod tests;
