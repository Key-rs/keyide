//! 设置入口弹出菜单（P7.4）：点击标题栏齿轮先出现 CLion 式菜单，`设置…` 项再打开设置窗口。
//!
//! 菜单项/顺序/分组/图标/快捷键取自 CLion 2026.3.1：
//! - `intellij.platform.ide.impl.jar!idea/PlatformActions.xml` 的 `SettingsEntryPointGroup`
//!   （`RunAnything` / sep / `ShowSettings` / `ShowPlugins` / sep / `ChangeLaf` / `ChangeKeymap` / `ChangeView`）；
//! - `intellij.settingsSync.core.jar!intellij.settingsSync.core.xml` 在 `ShowPlugins` 后插入
//!   `SettingsSyncSeparator` + `SettingsSyncStatusAction`（`Backup and Sync… 关闭`）；
//! - `SettingsEntryPointAction.java:214-219` 在新 UI 主工具栏位置末尾追加分隔线与
//!   `CustomizeMainToolbarGroup`（`自定义主工具栏` 子菜单箭头）；
//! - `SettingsEntryPointGroup.java` 对非 `NoDots` 动作补 `…`；`$default.xml` 中
//!   `RunAnything` 为 `ctrl control`（显示 `Ctrl Ctrl`）、`ShowSettings` 为 `Ctrl+Alt+S`；
//! - `SettingsSyncStatusAction.kt` 把状态 `关闭` 作为右对齐弱化文字追加在菜单项文本后。

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::{
    App, Bounds, Context, FocusHandle, KeyDownEvent, MouseDownEvent, Pixels, Point, Window, point,
    px, size,
};

const RUN_ANYTHING_ICON: &[u8] = include_bytes!("../assets/icons/runAnything_dark.svg");
const GEAR_PLAIN_ICON: &[u8] = include_bytes!("../assets/icons/gearPlain_dark.svg");
const STATUS_DISABLED_ICON: &[u8] = include_bytes!("../assets/icons/statusDisabled_dark.svg");

const MENU_WIDTH: Pixels = px(200.0);
const ITEM_HEIGHT: Pixels = px(28.0);
const MENU_RADIUS: Pixels = px(8.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MenuIcon {
    RunAnything,
    Settings,
    SyncDisabled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MenuCommand {
    RunAnything,
    OpenSettings,
    Plugins,
    BackupAndSync,
    Theme,
    Keymap,
    ViewMode,
    CustomizeToolbar,
}

impl MenuCommand {
    fn label(self) -> &'static str {
        match self {
            Self::RunAnything => "运行任何内容",
            Self::OpenSettings => "设置",
            Self::Plugins => "插件",
            Self::BackupAndSync => "Backup and Sync",
            Self::Theme => "主题",
            Self::Keymap => "按键映射",
            Self::ViewMode => "视图模式",
            Self::CustomizeToolbar => "自定义主工具栏",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MenuItem {
    id: &'static str,
    label: &'static str,
    shortcut: Option<&'static str>,
    status: Option<&'static str>,
    icon: Option<MenuIcon>,
    command: MenuCommand,
    submenu: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Entry {
    Separator,
    Item(MenuItem),
}

const ITEM_RUN_ANYTHING: MenuItem = MenuItem {
    id: "settings-menu-run-anything",
    label: "运行任何内容…",
    shortcut: Some("Ctrl Ctrl"),
    status: None,
    icon: Some(MenuIcon::RunAnything),
    command: MenuCommand::RunAnything,
    submenu: false,
};

const ITEM_OPEN_SETTINGS: MenuItem = MenuItem {
    id: "settings-menu-open-settings",
    label: "设置…",
    shortcut: Some("Ctrl+Alt+S"),
    status: None,
    icon: Some(MenuIcon::Settings),
    command: MenuCommand::OpenSettings,
    submenu: false,
};

const ITEM_PLUGINS: MenuItem = MenuItem {
    id: "settings-menu-plugins",
    label: "插件…",
    shortcut: None,
    status: None,
    icon: None,
    command: MenuCommand::Plugins,
    submenu: false,
};

const ITEM_BACKUP_AND_SYNC: MenuItem = MenuItem {
    id: "settings-menu-backup-sync",
    label: "Backup and Sync…",
    shortcut: None,
    status: Some("关闭"),
    icon: Some(MenuIcon::SyncDisabled),
    command: MenuCommand::BackupAndSync,
    submenu: false,
};

const ITEM_THEME: MenuItem = MenuItem {
    id: "settings-menu-theme",
    label: "主题…",
    shortcut: None,
    status: None,
    icon: None,
    command: MenuCommand::Theme,
    submenu: false,
};

const ITEM_KEYMAP: MenuItem = MenuItem {
    id: "settings-menu-keymap",
    label: "按键映射…",
    shortcut: None,
    status: None,
    icon: None,
    command: MenuCommand::Keymap,
    submenu: false,
};

const ITEM_VIEW_MODE: MenuItem = MenuItem {
    id: "settings-menu-view-mode",
    label: "视图模式…",
    shortcut: None,
    status: None,
    icon: None,
    command: MenuCommand::ViewMode,
    submenu: false,
};

const ITEM_CUSTOMIZE_TOOLBAR: MenuItem = MenuItem {
    id: "settings-menu-customize-toolbar",
    label: "自定义主工具栏",
    shortcut: None,
    status: None,
    icon: None,
    command: MenuCommand::CustomizeToolbar,
    submenu: true,
};

/// 与截图逐项一致：8 个菜单项 + 4 条分隔线；首项 `运行任何内容…` 打开即预选。
const MENU_ENTRIES: &[Entry] = &[
    Entry::Item(ITEM_RUN_ANYTHING),
    Entry::Separator,
    Entry::Item(ITEM_OPEN_SETTINGS),
    Entry::Item(ITEM_PLUGINS),
    Entry::Separator,
    Entry::Item(ITEM_BACKUP_AND_SYNC),
    Entry::Separator,
    Entry::Item(ITEM_THEME),
    Entry::Item(ITEM_KEYMAP),
    Entry::Item(ITEM_VIEW_MODE),
    Entry::Separator,
    Entry::Item(ITEM_CUSTOMIZE_TOOLBAR),
];

const FIRST_SELECTED: usize = 0;

/// 设置入口菜单状态：打开时锚定在标题栏齿轮下方，面板在 `deferred(anchored)` 层绘制。
pub struct SettingsEntryMenu {
    focus_handle: FocusHandle,
    open: bool,
    origin: Point<Pixels>,
    /// 齿轮按钮在窗口内的命中区域：点击齿轮只切换菜单，不算“点击外部”。
    gear_bounds: Bounds<Pixels>,
    selected: Option<usize>,
    previous_focus: Option<FocusHandle>,
}

impl SettingsEntryMenu {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            open: false,
            origin: point(px(0.), px(0.)),
            gear_bounds: Bounds {
                origin: point(px(0.), px(0.)),
                size: size(px(0.), px(0.)),
            },
            selected: None,
            previous_focus: None,
        }
    }

    fn compute_anchor(&self, window: &Window, cx: &App) -> (Point<Pixels>, Bounds<Pixels>) {
        let bar = crate::theme::title_bar(cx);
        let chrome = crate::theme::chrome(cx);
        let controls_width = px(f32::from(bar.window_button_width) * 3.0);
        let gear_left =
            window.viewport_size().width - bar.controls_gap - controls_width - bar.button_size;
        let origin = point(gear_left, chrome.title_bar_height + px(2.));
        let gear_bounds = Bounds {
            origin: point(gear_left - px(2.), px(0.)),
            size: size(bar.button_size + px(4.), chrome.title_bar_height),
        };
        (origin, gear_bounds)
    }

    pub fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open {
            self.close(window, cx);
        } else {
            self.open(window, cx);
        }
    }

    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (origin, gear_bounds) = self.compute_anchor(window, cx);
        self.origin = origin;
        self.gear_bounds = gear_bounds;
        self.open = true;
        self.selected = Some(FIRST_SELECTED);
        self.previous_focus = window.focused(cx);
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.open {
            return;
        }
        self.open = false;
        self.selected = None;
        if let Some(previous) = self.previous_focus.take() {
            window.focus(&previous, cx);
        }
        cx.notify();
    }

    fn activate(&mut self, command: MenuCommand, window: &mut Window, cx: &mut Context<Self>) {
        self.close(window, cx);
        match command {
            MenuCommand::OpenSettings => crate::settings::open(window, cx),
            other => {
                window.push_notification(
                    Notification::info(format!("{}尚未接入（占位）", other.label())),
                    cx,
                );
            }
        }
    }

    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let len = MENU_ENTRIES.len() as isize;
        let current = self.selected.unwrap_or(FIRST_SELECTED as isize as usize) as isize;
        for step in 1..=len {
            let index = (current + delta * step).rem_euclid(len) as usize;
            if matches!(MENU_ENTRIES[index], Entry::Item(_)) {
                self.selected = Some(index);
                cx.notify();
                return;
            }
        }
    }

    fn selected_item(&self) -> Option<MenuItem> {
        self.selected
            .and_then(|index| match MENU_ENTRIES.get(index) {
                Some(Entry::Item(item)) => Some(*item),
                _ => None,
            })
    }

    fn on_mouse_down_out(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let on_gear = event.position.x >= self.gear_bounds.origin.x
            && event.position.x <= self.gear_bounds.origin.x + self.gear_bounds.size.width
            && event.position.y >= self.gear_bounds.origin.y
            && event.position.y <= self.gear_bounds.origin.y + self.gear_bounds.size.height;
        if on_gear {
            return;
        }
        self.close(window, cx);
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "escape" => {
                self.close(window, cx);
                cx.stop_propagation();
            }
            "down" => {
                self.move_selection(1, cx);
                cx.stop_propagation();
            }
            "up" => {
                self.move_selection(-1, cx);
                cx.stop_propagation();
            }
            "enter" => {
                if let Some(item) = self.selected_item() {
                    self.activate(item.command, window, cx);
                }
                cx.stop_propagation();
            }
            _ => {}
        }
    }

    /// 测试辅助：当前键盘/悬停选中的 `MENU_ENTRIES` 下标。
    #[cfg(test)]
    pub(crate) fn selected_index(&self) -> Option<usize> {
        self.selected
    }
}

mod view;

#[cfg(test)]
mod tests;
