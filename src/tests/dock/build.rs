//! 构建面板（UIF-7 阶段 3p 起迁入 `keyide_ui::api::panels::console`；根包保留薄出口）。

#[allow(unused_imports)] // 根包过渡期薄出口（F-10 删除）
pub use keyide_ui::api::panels::console::ConsolePanel as BuildPanel;
