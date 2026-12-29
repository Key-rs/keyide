#![cfg_attr(test, allow(dead_code, unused_imports))]
#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

mod app;
mod plugins;
mod product;

#[cfg(test)]
#[path = "tests/action/mod.rs"]
mod action;
#[cfg(test)]
#[path = "tests/appearance.rs"]
mod appearance;
#[cfg(test)]
#[path = "tests/build_actions.rs"]
mod build_actions;
#[cfg(test)]
#[path = "tests/build_runtime.rs"]
mod build_runtime;
#[cfg(test)]
#[path = "tests/plugin/canonical_tests.rs"]
mod canonical_plugin_tests;
#[cfg(test)]
#[path = "tests/chrome/mod.rs"]
mod chrome;
#[cfg(test)]
#[path = "tests/debug/mod.rs"]
mod debug;
#[cfg(test)]
#[path = "tests/debug_actions.rs"]
mod debug_actions;
#[cfg(test)]
#[path = "tests/diff.rs"]
mod diff;
#[cfg(test)]
#[path = "tests/dock/mod.rs"]
mod dock;
#[cfg(test)]
#[path = "tests/editor_actions.rs"]
mod editor_actions;
#[cfg(test)]
#[path = "tests/editor_session.rs"]
mod editor_session;
#[cfg(test)]
#[path = "tests/extension_host_runtime.rs"]
mod extension_host_runtime;
#[cfg(test)]
#[path = "tests/file_tree.rs"]
mod file_tree;
#[cfg(test)]
#[path = "tests/host.rs"]
mod host;
#[cfg(test)]
#[path = "tests/i18n.rs"]
mod i18n;
#[cfg(test)]
#[path = "tests/index_runtime.rs"]
mod index_runtime;
#[cfg(test)]
#[path = "tests/language/mod.rs"]
mod language;
#[cfg(test)]
#[path = "tests/language_pack.rs"]
mod language_pack;
#[cfg(test)]
#[path = "tests/local_history.rs"]
mod local_history;
#[cfg(test)]
#[path = "tests/notifications.rs"]
mod notifications;
#[cfg(test)]
#[path = "tests/operations.rs"]
mod operations;
#[cfg(test)]
#[path = "tests/p1_5c_tests.rs"]
mod p1_5c_tests;
#[cfg(test)]
#[path = "tests/p1_6_tests.rs"]
mod p1_6_tests;
#[cfg(test)]
#[path = "tests/p2_1_tests.rs"]
mod p2_1_tests;
#[cfg(test)]
#[path = "tests/p2_1b_tests.rs"]
mod p2_1b_tests;
#[cfg(test)]
#[path = "tests/p2_2_tests.rs"]
mod p2_2_tests;
#[cfg(test)]
#[path = "tests/p2_2b_tests.rs"]
mod p2_2b_tests;
#[cfg(test)]
#[path = "tests/p2_2c_tests.rs"]
mod p2_2c_tests;
#[cfg(test)]
#[path = "tests/p2_2d_tests.rs"]
mod p2_2d_tests;
#[cfg(test)]
#[path = "tests/p2_3_tests.rs"]
mod p2_3_tests;
#[cfg(test)]
#[path = "tests/plugin/mod.rs"]
mod plugin;
#[cfg(test)]
#[path = "tests/product_conventions.rs"]
mod product_conventions;
#[cfg(test)]
#[path = "tests/project_import.rs"]
mod project_import;
#[cfg(test)]
#[path = "tests/run.rs"]
mod run;
#[cfg(test)]
#[path = "tests/run_actions.rs"]
mod run_actions;
#[cfg(test)]
#[path = "tests/search_everywhere.rs"]
mod search_everywhere;
#[cfg(test)]
#[path = "tests/settings/mod.rs"]
mod settings;
#[cfg(test)]
#[path = "tests/settings_actions.rs"]
mod settings_actions;
#[cfg(test)]
#[path = "tests/settings_entry_menu/mod.rs"]
mod settings_entry_menu;
#[cfg(test)]
#[path = "tests/settings_schema.rs"]
mod settings_schema;
#[cfg(test)]
#[path = "tests/task_status.rs"]
mod task_status;
#[cfg(test)]
#[path = "tests/terminal_runtime/mod.rs"]
mod terminal_runtime;
#[cfg(test)]
#[path = "tests/test_actions.rs"]
mod test_actions;
#[cfg(test)]
#[path = "tests/test_runtime/mod.rs"]
mod test_runtime;
#[cfg(test)]
#[path = "tests/theme/mod.rs"]
mod theme;
#[cfg(test)]
#[path = "tests/vcs.rs"]
mod vcs;
#[cfg(test)]
#[path = "tests/vcs_actions.rs"]
mod vcs_actions;
#[cfg(test)]
#[path = "tests/workspace.rs"]
mod workspace;
#[cfg(test)]
#[path = "tests/workspace_actions.rs"]
mod workspace_actions;
#[cfg(test)]
#[path = "tests/workspace_policy.rs"]
mod workspace_policy;
#[cfg(test)]
#[path = "tests/workspace_runtime.rs"]
mod workspace_runtime;
#[cfg(test)]
#[path = "tests/workspace_session.rs"]
mod workspace_session;

use gpui_kit::application;

fn main() {
    if let Err(error) = keyide_platform::installed_data::prepare() {
        keyide_platform::installed_data::show_error(&error);
        std::process::exit(1);
    }
    keyide_platform::debug_log::startup();
    let first_arg = std::env::args_os().nth(1);
    // 竖条图标不再走组件的 Lucide 资产目录：它们是从 IDE 安装包逐字节提取的 SVG，
    // 由 `src/plugins/` 的四个内置单元直接 `include_bytes!` 内嵌（出处见
    // `tools/extract-platform-icons.py`）。组件默认资产只剩 workspace 状态条那枚
    // CircleAlert 还在用，直接喂 `gpui_kit::assets::Assets` 即可。
    application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            app::launch(cx, first_arg);
            app::open_startup_windows(cx);
        });
}
