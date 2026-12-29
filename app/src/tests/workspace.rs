//! 工作区入口（F-6）：实现已迁入 `keyide_ui::api::workbench::ide_frame`。
//! 组合根通过 `host::RootFrameHost` 注入工程会话、领域动作与窗口会话持久化。

#[allow(unused_imports)]
pub use keyide_ui::api::workbench::ide_frame::{
    ActionPopup, FrameAction, FrameHost, FrameWindowInit, Workspace, default_workspace_size,
    frame_host, install_frame_host,
};

#[cfg(test)]
#[path = "workspace/search_everywhere_tests.rs"]
mod search_everywhere_tests;
#[cfg(test)]
#[path = "workspace/tests.rs"]
mod tests;
#[cfg(test)]
#[path = "workspace/tool_window_tests.rs"]
mod tool_window_tests;
#[cfg(test)]
#[path = "workspace/trust.rs"]
mod trust;
