mod action;
mod app;
mod appearance;
mod build_actions;
mod build_runtime;
mod chrome;
mod console_services;
mod debug;
mod debug_actions;
mod debug_log;
mod debug_panel_service;
mod dialogs;
mod diff;
mod dock;
mod editor_actions;
mod editor_panel_services;
mod editor_session;
mod extension_host_runtime;
mod file_tree;
mod host;
mod i18n;
mod index_runtime;
mod kernel;
mod language;
mod language_pack;
mod local_history;
mod notifications;
mod operations;
#[cfg(test)]
mod p1_5c_tests;
#[cfg(test)]
mod p1_6_tests;
#[cfg(test)]
mod p2_1_tests;
#[cfg(test)]
mod p2_1b_tests;
#[cfg(test)]
mod p2_2_tests;
#[cfg(test)]
mod p2_2b_tests;
#[cfg(test)]
mod p2_2c_tests;
#[cfg(test)]
mod p2_2d_tests;
#[cfg(test)]
mod p2_3_tests;
mod plugin;
mod plugins;
mod product;
mod product_conventions;
mod project_import;
mod run;
mod run_actions;
mod search_everywhere;
mod settings;
mod settings_actions;
mod settings_entry_menu;
mod settings_pages;
mod settings_schema;
mod targets_service;
mod task_status;
mod terminal_runtime;
mod test_actions;
mod test_runtime;
mod theme;
mod tree_panel_service;
mod vcs;
mod vcs_actions;
mod window_sessions;
mod workspace;
mod workspace_action_handlers;
mod workspace_actions;
mod workspace_policy;
mod workspace_runtime;
mod workspace_session;

use gpui_kit::application;

fn main() {
    debug_log::startup();
    // 首个 CLI 参数作为初始文件夹；不传时由 app::launch 依次回退 env / 上次文件夹 / 当前目录。
    let cli_folder = std::env::args_os().nth(1).map(std::path::PathBuf::from);
    // 竖条图标不再走组件的 Lucide 资产目录：它们是从 IDEA 安装包逐字节提取的 SVG，
    // 由 `src/plugins/` 的四个内置单元直接 `include_bytes!` 内嵌（出处见
    // `tools/extract-platform-icons.py`）。组件默认资产只剩 workspace 状态条那枚
    // CircleAlert 还在用，直接喂 `gpui_kit::assets::Assets` 即可。
    application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            app::launch(cx, cli_folder);
            app::open_startup_windows(cx);
        });
}
