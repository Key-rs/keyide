//! 索引运行时入口（F-8）：实现已迁入 `keyide_ui::api::runtime::index`。

#[allow(unused_imports)]
pub use keyide_ui::api::runtime::index::{INDEX_SYNC_DEBOUNCE, IndexRuntime};

#[cfg(test)]
#[path = "index_runtime/tests.rs"]
mod tests;
