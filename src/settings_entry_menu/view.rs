//! 设置入口菜单渲染（P7.4）：面板、菜单项、图标/快捷键/状态/子菜单箭头与分隔线。

use gpui_kit::component::{Icon, IconName};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, ClickEvent, Context, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, anchored, deferred, div, px,
};

use super::*;
use crate::theme::Settings;

fn render_menu_item(
    item: MenuItem,
    index: usize,
    selected: bool,
    s: &Settings,
    cx: &mut Context<SettingsEntryMenu>,
) -> AnyElement {
    let fg = if selected {
        s.accent_foreground
    } else {
        s.text
    };
    let secondary = if selected {
        s.accent_foreground.opacity(0.85)
    } else {
        s.text_muted
    };
    let icon_slot: AnyElement = match item.icon {
        Some(icon) => {
            let data = match icon {
                MenuIcon::RunAnything => RUN_ANYTHING_ICON,
                MenuIcon::Settings => GEAR_PLAIN_ICON,
                MenuIcon::SyncDisabled => STATUS_DISABLED_ICON,
            };
            Icon::default()
                .data(data)
                .size(px(16.))
                .text_color(if selected {
                    s.accent_foreground
                } else {
                    s.icon
                })
                .into_any_element()
        }
        None => div().size(px(16.)).into_any_element(),
    };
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
                .text_color(secondary)
                .child(shortcut)
                .into_any_element(),
        )
    } else if let Some(status) = item.status {
        Some(
            div()
                .id(SharedString::from(format!(
                    "settings-menu-status-{}",
                    item.id
                )))
                .aria_label(status)
                .test_support()
                .flex_none()
                .text_size(px(12.))
                .text_color(if selected {
                    s.accent_foreground.opacity(0.85)
                } else {
                    s.text_muted
                })
                .child(status)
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
                .flex_none()
                .flex()
                .items_center()
                .child(
                    Icon::new(IconName::ChevronRight)
                        .size(px(14.))
                        .text_color(fg),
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
        .px(px(8.))
        .rounded(px(4.))
        .flex()
        .items_center()
        .gap(px(8.))
        .cursor_pointer()
        .text_size(px(13.))
        .font_weight(FontWeight::NORMAL)
        .text_color(fg)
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
                .whitespace_nowrap()
                .overflow_hidden()
                .child(item.label),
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
            .p(px(4.))
            .flex()
            .flex_col()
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
