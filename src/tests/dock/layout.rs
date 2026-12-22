//! 默认停靠布局入口（F-6）：实现已迁入 `keyide_ui::api::tool_windows::dock::layout`。

#[allow(unused_imports)]
pub use keyide_ui::api::tool_windows::dock::layout::{
    BOTTOM, CENTER, LEFT, RIGHT, apply_default, panels_of, placement_of, rebuild,
};

#[cfg(test)]
mod tests;
