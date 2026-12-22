//! 面板工厂组合根薄适配（F-7）：通用/编辑器工厂实现在 `keyide_ui`，本文件只注入本窗口会话上下文。

use keyide_ui::api::kit::{App, Window};

#[allow(unused_imports)]
pub use keyide_ui::api::panels::editor::{
    editor_contribution, editor_factory, install_factory_resolver,
};
#[allow(unused_imports)]
pub use keyide_ui::api::tool_windows::dock::panels::{create_panel, handle, register};

/// 安装多窗口面板工厂上下文注入：面板工厂在本窗口会话全局上下文里执行。
pub fn install_panel_factory_invoker(cx: &mut App) {
    keyide_ui::api::tool_windows::dock::panels::install_panel_factory_invoker(
        cx,
        std::rc::Rc::new(|factory, window: &mut Window, cx| {
            let window_handle = window.window_handle();
            crate::workspace_runtime::with_window_context(cx, window_handle, |cx| {
                factory(window, cx)
            })
        }),
    );
}

#[allow(unused_imports)]
pub use keyide_ui::api::panels::placeholder_factory;

#[cfg(test)]
mod tests;
