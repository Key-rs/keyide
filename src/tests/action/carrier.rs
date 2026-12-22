//! 动作载体层（F-4 起迁入 `keyide_ui::api::actions::carrier`；根包保留薄出口与集成测试）。

#[allow(unused_imports)] // 根包过渡期薄出口
pub use keyide_ui::api::actions::carrier::*;

#[cfg(test)]
#[path = "carrier_tests.rs"]
mod tests;
