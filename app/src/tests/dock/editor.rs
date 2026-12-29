//! 编辑区面板入口（F-7）：实现已迁入 `keyide_ui::api::panels::editor`。

#[allow(unused_imports)]
pub use keyide_ui::api::panels::editor::{
    CONTENT_ID, EMPTY_HINT_ID, EditorFileIcon, EditorPanel, EditorPanelHost, SEPARATOR_ID,
    STRIP_ID, STRIP_LINE_ID, editor_contribution, editor_factory, install_editor_panel_host,
    install_factory_resolver,
};

#[cfg(test)]
mod breakpoint_tests;
#[cfg(test)]
mod code_vision_tests;
#[cfg(test)]
mod inspection_tests;
#[cfg(test)]
mod tests;
