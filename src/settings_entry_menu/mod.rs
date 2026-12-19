//! 设置入口弹出菜单（UIF-7 阶段 3n 起通用组件迁入 `keyide_ui::settings::entry_menu`；
//! 根包保留产品菜单数据与命令路由注入 + 集成测试）。

#[allow(unused_imports)]
pub use keyide_ui::settings::entry_menu::*;

use keyide_ui::settings::entry_menu::{
    SettingsEntryMenuConfig, SettingsEntryMenuEntry, SettingsEntryMenuItem,
    install_settings_entry_menu,
};

const ITEM_RUN_ANYTHING: SettingsEntryMenuItem = SettingsEntryMenuItem {
    id: "settings-menu-run-anything",
    label: "运行任何内容…",
    shortcut: Some("Ctrl Ctrl"),
    status: None,
    icon: Some("runAnything"),
    submenu: false,
    command: "run-anything",
};

const ITEM_OPEN_SETTINGS: SettingsEntryMenuItem = SettingsEntryMenuItem {
    id: "settings-menu-open-settings",
    label: "设置…",
    shortcut: Some("Ctrl+Alt+S"),
    status: None,
    icon: Some("settings"),
    submenu: false,
    command: "open-settings",
};

const ITEM_PLUGINS: SettingsEntryMenuItem = SettingsEntryMenuItem {
    id: "settings-menu-plugins",
    label: "插件…",
    shortcut: None,
    status: None,
    icon: None,
    submenu: false,
    command: "plugins",
};

const ITEM_BACKUP_AND_SYNC: SettingsEntryMenuItem = SettingsEntryMenuItem {
    id: "settings-menu-backup-sync",
    label: "Backup and Sync…",
    shortcut: None,
    status: Some("关闭"),
    icon: Some("statusDisabled"),
    submenu: false,
    command: "backup-and-sync",
};

const ITEM_THEME: SettingsEntryMenuItem = SettingsEntryMenuItem {
    id: "settings-menu-theme",
    label: "主题…",
    shortcut: None,
    status: None,
    icon: None,
    submenu: false,
    command: "theme",
};

const ITEM_KEYMAP: SettingsEntryMenuItem = SettingsEntryMenuItem {
    id: "settings-menu-keymap",
    label: "按键映射…",
    shortcut: None,
    status: None,
    icon: None,
    submenu: false,
    command: "keymap",
};

const ITEM_VIEW_MODE: SettingsEntryMenuItem = SettingsEntryMenuItem {
    id: "settings-menu-view-mode",
    label: "视图模式…",
    shortcut: None,
    status: None,
    icon: None,
    submenu: false,
    command: "view-mode",
};

const ITEM_CUSTOMIZE_TOOLBAR: SettingsEntryMenuItem = SettingsEntryMenuItem {
    id: "settings-menu-customize-toolbar",
    label: "自定义主工具栏",
    shortcut: None,
    status: None,
    icon: None,
    submenu: true,
    command: "customize-toolbar",
};

/// 与截图逐项一致：8 个菜单项 + 4 条分隔线；首项 `运行任何内容…` 打开即预选。
fn menu_entries() -> Vec<SettingsEntryMenuEntry> {
    use SettingsEntryMenuEntry::{Item, Separator};
    vec![
        Item(ITEM_RUN_ANYTHING),
        Separator,
        Item(ITEM_OPEN_SETTINGS),
        Item(ITEM_PLUGINS),
        Separator,
        Item(ITEM_BACKUP_AND_SYNC),
        Separator,
        Item(ITEM_THEME),
        Item(ITEM_KEYMAP),
        Item(ITEM_VIEW_MODE),
        Separator,
        Item(ITEM_CUSTOMIZE_TOOLBAR),
    ]
}

fn command_label(command: &str) -> &'static str {
    match command {
        "run-anything" => "运行任何内容",
        "open-settings" => "设置",
        "plugins" => "插件",
        "backup-and-sync" => "Backup and Sync",
        "theme" => "主题",
        "keymap" => "按键映射",
        "view-mode" => "视图模式",
        "customize-toolbar" => "自定义主工具栏",
        _ => "该功能",
    }
}

/// 产品组合根注入设置入口菜单数据与命令路由。
pub(crate) fn install(cx: &mut gpui_kit::App) {
    install_settings_entry_menu(
        cx,
        SettingsEntryMenuConfig {
            entries: menu_entries(),
            on_activate: std::rc::Rc::new(|window, cx, command| match command {
                "open-settings" => crate::settings::open(window, cx),
                "theme" => crate::settings::open_at(window, cx, Some("look-feel"), None),
                "keymap" => crate::settings::open_at(window, cx, Some("keymap"), None),
                other => {
                    crate::notifications::info(
                        window,
                        cx,
                        keyide_platform::notifications::GENERAL_GROUP,
                        format!("{}尚未接入（占位）", command_label(other)),
                    );
                }
            }),
        },
    );
}

#[cfg(test)]
use gpui_kit::{App, Context, Window, px};

#[cfg(test)]
mod tests;
