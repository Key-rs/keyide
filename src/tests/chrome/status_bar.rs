//! 状态栏入口（F-6）：实现已迁入 `keyide_ui::api::chrome::status_bar`。

#[allow(unused_imports)]
pub use keyide_ui::api::chrome::status_bar::{
    StatusBarHost, StatusBarLeftContent, StatusBarTaskInfo, install_status_bar_host, status_bar,
};

#[cfg(test)]
mod tests;
