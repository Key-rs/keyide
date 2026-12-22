//! 测试运行时薄出口（F-8.2 起实现位于 `keyide_ui::api::runtime::test_runtime`）。

#[allow(unused_imports)]
pub use crate::product_conventions::TEST_COMMAND_KEY;
#[allow(unused_imports)]
pub use keyide_ui::api::runtime::test_runtime::{TestRunState, TestRuntime};

#[cfg(test)]
mod tests;
