//! 动作候选搜索（F-4 起迁入 `keyide_ui::api::actions::search`；根包保留薄出口与集成测试）。

#[allow(unused_imports)] // 根包过渡期薄出口
pub use keyide_ui::api::actions::search::*;

#[cfg(test)]
#[path = "search_tests.rs"]
mod tests;
