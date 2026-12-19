//! 产品动作目录（F-4 起实现迁入 `keyide_product_idea::action_catalog`；根包保留薄出口与集成测试）。

#[allow(unused_imports)] // 根包过渡期薄出口
pub use keyide_product_idea::action_catalog::*;

#[cfg(test)]
#[path = "catalog_tests.rs"]
mod tests;
