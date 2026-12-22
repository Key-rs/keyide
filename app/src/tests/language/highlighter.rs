//! 高亮器入口（F-7）：实现已迁入 `keyide_ui::api::editor::highlighter`。

#[allow(unused_imports)]
pub use keyide_ui::api::editor::highlighter::{PlatformHighlighter, editor_diagnostics, install};

#[cfg(test)]
mod tests;
