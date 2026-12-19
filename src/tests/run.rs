//! 运行运行时入口（F-8）：实现已迁入 `keyide_ui::runtime::run`。

#[allow(unused_imports)]
pub use keyide_ui::runtime::run::{RUN_CONFIGURATIONS_KEY, RunRuntime, RunStatus};

#[cfg(test)]
#[path = "run/tests.rs"]
mod tests;
