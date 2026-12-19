//! 高亮器入口（F-7）：实现已迁入 `keyide_ui::editor::highlighter`。

#[allow(unused_imports)]
pub use keyide_ui::editor::highlighter::{PlatformHighlighter, editor_diagnostics, install};

#[cfg(test)]
mod tests;
