//! 汉堡展开菜单（F-4 起迁入 `keyide_ui::api::actions::expanded_menu`；根包保留薄出口与集成测试）。

#[allow(unused_imports)] // 根包过渡期薄出口
pub use keyide_ui::api::actions::expanded_menu::*;

#[cfg(test)]
#[path = "expanded_menu_tests.rs"]
mod tests;
