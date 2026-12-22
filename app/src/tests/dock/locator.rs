//! 面板身份入口（F-6）：实现已迁入 `keyide_ui::api::tool_windows::dock::locator`。

#[allow(unused_imports)]
pub use keyide_ui::api::tool_windows::dock::locator::{
    active_panel, focused_tool_window, hide, is_focused, is_shown_for, panel_id_for,
    refocus_if_hidden, reveal,
};
