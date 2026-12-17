//! 设置入口菜单渲染（P7.4）：CLion 2026.3 新 UI 列表弹窗的逐像素复刻。
//!
//! 尺寸/排版来自 IntelliJ `PopupListElementRenderer` / `PopupUtil` / `JBUI.CurrentTheme.Popup`
//! 与 CLion 2026.3.1 `ManyIslandsDark.theme.json`：
//! - 字体：中文环境回退 `Microsoft YaHei UI` 12px（`win.messagebox.font`，非 Inter 13px）；
//! - 行高 `List.rowHeight = 24`；列表上下 `Popup.Body.*InsetNo* = 8`；
//! - 选中条：左右内缩 `Popup.Selection.leftRightInset = 8`、圆角 `arc = 8`（直径→半径 4）；
//! - 内容缩进：图标 16 + `ActionsList.icon.gap - 2 = 4` + 16px 内边距，右侧快捷键/状态对称 16px；
//! - 快捷键 `MenuItem.acceleratorForeground = text-secondary (gray-80)`，选中态 `text-default (gray-130)`；
//! - `Backup and Sync… 关闭` 的“关闭”来自 HTML 文本内联（`Popup.mnemonicForeground`，gray-80）；
//! - 子菜单箭头是 16px `expui` chevron，放在右内边距 0 的 16px 槽内（与选中条右缘齐）；
//! - 分隔线总高 9（`Popup.separatorInsets = 4,8`，线宽 1，水平缩进 8）。

use gpui_kit::component::Icon;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, ClickEvent, Context, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, anchored, deferred, div, px,
};

use super::*;
use crate::theme::Settings;

const CHEVRON_RIGHT_ICON: &[u8] = include_bytes!("../assets/icons/chevronRight_dark.svg");

fn render_menu_item(
    item: MenuItem,
    index: usize,
    selected: bool,
    s: &Settings,
    cx: &mut Context<SettingsEntryMenu>,
) -> AnyElement {
    let icon_color = if selected { s.text } else { s.icon };
    let icon_slot: AnyElement = match item.icon {
        Some(icon) => {
            let data = match icon {
                MenuIcon::RunAnything => RUN_ANYTHING_ICON,
                MenuIcon::Settings => SETTINGS_ICON,
                MenuIcon::SyncDisabled => STATUS_DISABLED_ICON,
            };
            Icon::default()
                .data(data)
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
                        .data(CHEVRON_RIGHT_ICON)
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
        let s = crate::theme::settings(cx).clone();
        let origin = self.origin;
        let selected = self.selected;
        let mut separator_index = 0usize;
        let mut children: Vec<AnyElement> = Vec::with_capacity(MENU_ENTRIES.len());
        for (index, entry) in MENU_ENTRIES.iter().enumerate() {
            match entry {
                Entry::Separator => {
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
                Entry::Item(item) => {
                    children.push(render_menu_item(
                        *item,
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
            .font_family("Microsoft YaHei UI")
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
