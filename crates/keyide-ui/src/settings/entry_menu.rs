//! 设置入口弹出菜单（UIF-7 阶段 3n）：通用列表弹窗组件 + 可注入菜单模型/回调。
//!
//! 组件只负责锚点计算、列表渲染、键盘/外部点击关闭与选择；菜单项数据与命令路由由宿主注入。

use std::rc::Rc;

use gpui_kit::component::Icon;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Bounds, ClickEvent, Context, FocusHandle, Global, KeyDownEvent,
    MouseDownEvent, Pixels, Point, Render, SharedString, Window, anchored, deferred, div, point,
    px, size,
};
use gpui_kit::{
    FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _,
};

use crate::design::{current_icon, current_ide_theme, current_ui_font};

const MENU_WIDTH: Pixels = px(200.0);
const ITEM_HEIGHT: Pixels = px(24.0);
const MENU_RADIUS: Pixels = px(8.0);

/// 设置入口菜单项（中性 DTO）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SettingsEntryMenuItem {
    pub id: &'static str,
    pub label: &'static str,
    pub shortcut: Option<&'static str>,
    pub status: Option<&'static str>,
    /// 图标主题逻辑图标名。
    pub icon: Option<&'static str>,
    pub submenu: bool,
    /// 宿主命令 id（激活时回调给宿主）。
    pub command: &'static str,
}

/// 菜单条目：分隔线或菜单项。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsEntryMenuEntry {
    Separator,
    Item(SettingsEntryMenuItem),
}

/// 激活回调（宿主路由命令）。
pub type SettingsEntryActivateFn = Rc<dyn Fn(&mut Window, &mut App, &str)>;

/// 设置入口菜单配置（宿主注入）。
pub struct SettingsEntryMenuConfig {
    pub entries: Vec<SettingsEntryMenuEntry>,
    pub on_activate: SettingsEntryActivateFn,
}

struct SettingsEntryMenuConfigState(Option<Rc<SettingsEntryMenuConfig>>);

impl Global for SettingsEntryMenuConfigState {}

/// 安装设置入口菜单配置（产品/宿主在启动时注入）。
pub fn install_settings_entry_menu(cx: &mut App, config: SettingsEntryMenuConfig) {
    cx.set_global(SettingsEntryMenuConfigState(Some(Rc::new(config))));
}

fn installed_config(cx: &App) -> Option<Rc<SettingsEntryMenuConfig>> {
    cx.try_global::<SettingsEntryMenuConfigState>()
        .and_then(|state| state.0.clone())
}

/// 设置入口菜单状态：打开时锚定在标题栏齿轮下方，面板在 `deferred(anchored)` 层绘制。
pub struct SettingsEntryMenu {
    config: Option<Rc<SettingsEntryMenuConfig>>,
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
        let config = installed_config(cx);
        Self {
            config,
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

    fn entries(&self) -> &[SettingsEntryMenuEntry] {
        self.config
            .as_ref()
            .map(|config| config.entries.as_slice())
            .unwrap_or(&[])
    }

    fn compute_anchor(&self, window: &Window, cx: &App) -> (Point<Pixels>, Bounds<Pixels>) {
        let Some(theme) = current_ide_theme(cx) else {
            return (
                point(px(0.), px(0.)),
                Bounds {
                    origin: point(px(0.), px(0.)),
                    size: size(px(0.), px(0.)),
                },
            );
        };
        let bar = &theme.active.title_bar;
        let chrome = &theme.active.chrome;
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
        self.selected = self.first_item_index();
        self.previous_focus = window.focused(cx);
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn first_item_index(&self) -> Option<usize> {
        self.entries()
            .iter()
            .position(|entry| matches!(entry, SettingsEntryMenuEntry::Item(_)))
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

    fn activate(&mut self, command: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.close(window, cx);
        if let Some(config) = self.config.clone() {
            (config.on_activate)(window, cx, command);
        }
    }

    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let entries = self.entries();
        let len = entries.len() as isize;
        if len == 0 {
            return;
        }
        let current = self
            .selected
            .or_else(|| self.first_item_index())
            .unwrap_or(0) as isize;
        for step in 1..=len {
            let index = (current + delta * step).rem_euclid(len) as usize;
            if matches!(entries[index], SettingsEntryMenuEntry::Item(_)) {
                self.selected = Some(index);
                cx.notify();
                return;
            }
        }
    }

    fn selected_item(&self) -> Option<SettingsEntryMenuItem> {
        self.selected
            .and_then(|index| match self.entries().get(index) {
                Some(SettingsEntryMenuEntry::Item(item)) => Some(*item),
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

    /// 当前键盘/悬停选中的条目下标。
    pub fn selected_index(&self) -> Option<usize> {
        self.selected
    }
}

fn render_menu_item(
    item: SettingsEntryMenuItem,
    index: usize,
    selected: bool,
    s: &crate::design::Settings,
    cx: &mut Context<SettingsEntryMenu>,
) -> AnyElement {
    let icon_color = if selected { s.text } else { s.icon };
    let icon_slot: AnyElement = match item.icon {
        Some(key) => {
            let bytes = current_icon(cx, key);
            Icon::default()
                .data(bytes.as_ref())
                .size(px(16.))
                .text_color(icon_color)
                .into_any_element()
        }
        None => div().size(px(16.)).into_any_element(),
    };
    let status = item.status.map(|status| {
        div()
            .id(SharedString::from(format!(
                "settings-menu-status-{}",
                item.id
            )))
            .aria_label(status)
            .test_support()
            .flex_none()
            .text_size(px(12.))
            .text_color(s.menu_secondary)
            .child(status)
            .into_any_element()
    });
    let right: Option<AnyElement> = if let Some(shortcut) = item.shortcut {
        Some(
            div()
                .id(SharedString::from(format!(
                    "settings-menu-shortcut-{}",
                    item.id
                )))
                .aria_label(shortcut)
                .test_support()
                .flex_none()
                .text_size(px(12.))
                .text_color(if selected { s.text } else { s.menu_secondary })
                .child(shortcut)
                .into_any_element(),
        )
    } else if item.submenu {
        Some(
            div()
                .id(SharedString::from(format!(
                    "settings-menu-arrow-{}",
                    item.id
                )))
                .aria_label("子菜单")
                .test_support()
                .size(px(16.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    Icon::default()
                        .data(current_icon(cx, "chevronRight").as_ref())
                        .size(px(16.))
                        .text_color(if selected { s.text } else { s.text_muted }),
                )
                .into_any_element(),
        )
    } else {
        None
    };
    div()
        .id(item.id)
        .aria_label(item.label)
        .test_support()
        .h(ITEM_HEIGHT)
        .mx(px(8.))
        .pl(px(8.))
        .pr(px(8.))
        .when(item.submenu, |this| this.pr(px(0.)))
        .rounded(px(4.))
        .flex()
        .items_center()
        .gap(px(4.))
        .cursor_pointer()
        .text_size(px(12.))
        .font_weight(FontWeight::NORMAL)
        .text_color(s.text)
        .when(selected, |this| this.bg(s.row_selected_bg))
        .on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
            if *hovered && this.selected != Some(index) {
                this.selected = Some(index);
                cx.notify();
            }
        }))
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.activate(item.command, window, cx);
        }))
        .child(
            div()
                .size(px(16.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(icon_slot),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(4.))
                .whitespace_nowrap()
                .overflow_hidden()
                .text_size(px(12.))
                .text_color(s.text)
                .child(item.label)
                .when_some(status, |this, status| this.child(status)),
        )
        .when_some(right, |this, right| this.child(right))
        .into_any_element()
}

impl Render for SettingsEntryMenu {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.open {
            return div().into_any_element();
        }
        let Some(theme) = current_ide_theme(cx) else {
            return div().into_any_element();
        };
        let s = theme.active.settings.clone();
        let origin = self.origin;
        let selected = self.selected;
        let entries = self.entries().to_vec();
        let mut separator_index = 0usize;
        let mut children: Vec<AnyElement> = Vec::with_capacity(entries.len());
        for (index, entry) in entries.into_iter().enumerate() {
            match entry {
                SettingsEntryMenuEntry::Separator => {
                    children.push(
                        div()
                            .id(SharedString::from(format!(
                                "settings-menu-separator-{separator_index}"
                            )))
                            .test_support()
                            .h(px(1.))
                            .mx(px(8.))
                            .my(px(4.))
                            .bg(s.menu_border)
                            .into_any_element(),
                    );
                    separator_index += 1;
                }
                SettingsEntryMenuEntry::Item(item) => {
                    children.push(render_menu_item(
                        item,
                        index,
                        selected == Some(index),
                        &s,
                        cx,
                    ));
                }
            }
        }
        let panel = div()
            .id("settings-entry-menu")
            .aria_label("设置菜单")
            .test_support()
            .occlude()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down_out(cx.listener(Self::on_mouse_down_out))
            .w(MENU_WIDTH)
            .py(px(8.))
            .flex()
            .flex_col()
            .font_family(current_ui_font(cx))
            .rounded(MENU_RADIUS)
            .bg(s.menu_bg)
            .border_1()
            .border_color(s.menu_border)
            .children(children);
        deferred(
            anchored()
                .position(origin)
                .snap_to_window_with_margin(px(8.))
                .child(panel),
        )
        .into_any_element()
    }
}
