//! 构建运行时薄出口（F-8.2 起实现位于 `keyide_ui::runtime::build`）。

#[allow(unused_imports)]
pub use keyide_ui::runtime::build::*;

#[cfg(test)]
#[path = "build_runtime/tests.rs"]
mod tests;
