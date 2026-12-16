mod action;
mod app;
mod chrome;
mod dock;
mod kernel;
mod plugin;
mod plugins;
mod settings_pages;
mod theme;
mod workspace;

use gpui_kit::{AppContext as _, TaskExt as _, application, open_window};

fn main() {
    // 竖条图标不再走组件的 Lucide 资产目录：它们是从 CLion 安装包逐字节提取的 SVG，
    // 由 `src/plugins/` 的四个内置单元直接 `include_bytes!` 内嵌（出处见
    // `tools/extract-platform-icons.py`）。组件默认资产只剩 workspace 状态条那枚
    // CircleAlert 还在用，直接喂 `gpui_kit::assets::Assets` 即可。
    application()
        .with_assets(gpui_kit::assets::Assets)
        .run(|cx| {
            app::init(cx);
            open_window(app::window_options(), cx, |window, cx| {
                cx.new(|cx| workspace::Workspace::new(window, cx))
            })
            .detach_and_log_err(cx);
        });
}
