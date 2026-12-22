//! 设置入口弹出菜单（UIF-7 阶段 3n 起通用组件迁入 `keyide_ui::api::settings::entry_menu`；
//! 根包保留产品菜单数据与命令路由注入 + 集成测试）。

use keyide_ui::api::kit::App;
pub use keyide_ui::api::settings::entry_menu::{
    SettingsEntryMenu, SettingsEntryMenuConfig, SettingsEntryMenuEntry, SettingsEntryMenuItem,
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

/// 与 IDEA 2026.3 实测截图一致：可真实执行的 7 个菜单项 + 3 条分隔线；
/// 「自定义主工具栏」对话框无后端（从菜单移除，不渲染点不动的假项/占位通知）。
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
    ]
}

/// 产品组合根注入设置入口菜单数据与命令路由：每一项都落到真实动作或真实设置页。
pub fn install(cx: &mut App) {
    install_settings_entry_menu(
        cx,
        SettingsEntryMenuConfig {
            entries: menu_entries(),
            on_activate: std::rc::Rc::new(|window, cx, command| match command {
                "run-anything" => {
                    window.dispatch_action(
                        Box::new(keyide_ui::api::actions::builtin::GotoAction),
                        cx,
                    );
                }
                "open-settings" => keyide_ui::api::settings::ui::open(window, cx),
                "plugins" => {
                    keyide_ui::api::settings::ui::open_at(window, cx, Some("plugins"), None)
                }
                "backup-and-sync" => {
                    keyide_ui::api::settings::ui::open_at(window, cx, Some("backup-sync"), None)
                }
                "theme" => {
                    keyide_ui::api::settings::ui::open_at(window, cx, Some("look-feel"), None)
                }
                "keymap" => keyide_ui::api::settings::ui::open_at(window, cx, Some("keymap"), None),
                "view-mode" => {
                    window.dispatch_action(
                        Box::new(keyide_ui::api::actions::builtin::ToggleViewModeAction),
                        cx,
                    );
                }
                other => {
                    keyide_ui::api::host::log_warn(
                        cx,
                        format!("设置入口菜单命令没有已接线处理器: {other}"),
                    );
                }
            }),
        },
    );
}
