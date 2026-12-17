//! 设置对话框渲染（P6.2）：侧栏、页脚、按钮与根布局。

use gpui_kit::component::input::Input;
use gpui_kit::component::{Icon, IconName, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, ClickEvent, Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _,
    Window, div, px,
};

use super::{PageEntry, SettingsView, page_icon};
use crate::theme::Settings;

impl SettingsView {
    fn render_sidebar(
        &self,
        s: &Settings,
        visible: &[&PageEntry],
        active_id: &str,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let mut list = div()
            .id("settings-sidebar-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px_2()
            .pb_3();
        let mut last_section = "";
        for page in visible {
            if page.section != last_section {
                last_section = page.section;
                list = list.child(
                    div()
                        .px_2()
                        .pt_3()
                        .pb_1()
                        .text_size(px(11.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(s.text_muted)
                        .child(page.section),
                );
            }
            let selected = page.id == active_id;
            let page_id = page.id.clone();
            let icon_color = if selected {
                s.accent_foreground
            } else {
                s.icon
            };
            let row = div()
                .id(SharedString::from(format!("settings-page-{}", page.id)))
                .aria_label(page.title.clone())
                .test_support()
                .h(px(32.))
                .px_2()
                .mx_1()
                .rounded(px(6.))
                .flex()
                .items_center()
                .gap_2()
                .cursor_pointer()
                .text_size(px(13.))
                .text_color(if selected {
                    s.accent_foreground
                } else {
                    s.text
                })
                .hover(|style| style.bg(s.row_hover_bg))
                .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                    this.select_page(&page_id, cx);
                }))
                .when(selected, |this| {
                    this.bg(s.row_selected_bg)
                        .border_1()
                        .border_color(s.row_selected_border)
                })
                .child(page_icon(page.icon, px(16.), icon_color))
                .child(page.title.clone());
            list = list.child(row);
        }
        if visible.is_empty() {
            list = list.child(
                div()
                    .p_4()
                    .text_size(px(12.))
                    .text_color(s.text_muted)
                    .child("没有匹配的设置页"),
            );
        }
        div()
            .id("settings-sidebar")
            .test_support()
            .w(s.sidebar_width)
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .bg(s.sidebar_bg)
            .border_r_1()
            .border_color(s.border)
            .child(
                div()
                    .p_4()
                    .pb_2()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .text_size(px(15.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(s.text)
                            .child("设置"),
                    )
                    .child(
                        Input::new(&self.search)
                            .aria_label("搜索设置")
                            .cleanable(false)
                            .focus_bordered(false)
                            .w_full()
                            .bg(s.input_bg)
                            .border_color(s.input_border)
                            .text_color(s.text)
                            .rounded(px(6.))
                            .prefix(Icon::new(IconName::Search).size(px(14.)).text_color(s.icon)),
                    ),
            )
            .child(list)
            .into_any_element()
    }

    fn render_footer(
        &self,
        s: &Settings,
        dirty: bool,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let message = self.message.clone();
        let is_error = self.message_is_error;
        let apply_label = "应用";
        div()
            .id("settings-footer")
            .test_support()
            .h(px(56.))
            .flex_none()
            .px_4()
            .flex()
            .items_center()
            .justify_between()
            .bg(s.footer_bg)
            .border_t_1()
            .border_color(s.border)
            .child(div().min_w_0().flex_1().when_some(message, |this, text| {
                this.child(
                    div()
                        .id("settings-message")
                        .aria_label(text.clone())
                        .test_support()
                        .text_size(px(12.))
                        .text_color(if is_error { s.error } else { s.text_muted })
                        .child(text),
                )
            }))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(settings_button(
                        "settings-cancel",
                        "取消",
                        false,
                        true,
                        s,
                        cx.listener(|_, _: &ClickEvent, window: &mut Window, cx| {
                            window.close_dialog(cx);
                        }),
                    ))
                    .child(settings_button(
                        "settings-apply",
                        apply_label,
                        false,
                        dirty,
                        s,
                        cx.listener(Self::on_apply),
                    ))
                    .child(settings_button(
                        "settings-ok",
                        "确定",
                        true,
                        true,
                        s,
                        cx.listener(Self::on_ok),
                    )),
            )
            .into_any_element()
    }
}

fn page_matches(page: &PageEntry, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    page.title.to_lowercase().contains(query)
        || page.id.to_lowercase().contains(query)
        || page
            .keywords
            .iter()
            .any(|keyword| keyword.to_lowercase().contains(query))
}

pub(super) fn settings_button(
    id: &'static str,
    label: &str,
    primary: bool,
    enabled: bool,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let hover_bg = if primary {
        s.accent_hover
    } else {
        s.row_hover_bg
    };
    let fg = if primary { s.accent_foreground } else { s.text };
    div()
        .id(id)
        .aria_label(label.to_string())
        .test_support()
        .h(px(30.))
        .px_4()
        .rounded(px(6.))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(13.))
        .text_color(fg)
        .border_1()
        .border_color(if primary { s.accent } else { s.input_border })
        .bg(if primary {
            s.accent
        } else {
            gpui_kit::Hsla::transparent_black()
        })
        .when(enabled, |this| {
            this.cursor_pointer()
                .hover(|style| style.bg(hover_bg))
                .on_click(
                    move |event: &ClickEvent, window: &mut Window, cx: &mut App| {
                        on_click(event, window, cx);
                    },
                )
        })
        .when(!enabled, |this| this.opacity(0.45))
        .child(label.to_string())
}

impl Render for SettingsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = crate::theme::settings(cx).clone();
        let query = self.search.read(cx).value().trim().to_lowercase();
        let visible: Vec<&PageEntry> = self
            .pages
            .iter()
            .filter(|page| page_matches(page, &query))
            .collect();
        let active_id = if visible.iter().any(|page| page.id == self.active_page) {
            self.active_page.clone()
        } else {
            visible
                .first()
                .map(|page| page.id.clone())
                .unwrap_or_default()
        };
        let active_page = self.pages.iter().find(|page| page.id == active_id);
        let dirty = self.is_dirty(cx);
        div()
            .id("settings-root")
            .test_support()
            .size_full()
            .flex()
            .flex_col()
            .rounded(s.radius)
            .overflow_hidden()
            .bg(s.sidebar_bg)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(self.render_sidebar(&s, &visible, &active_id, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .bg(s.content_bg)
                            .child(self.render_content(&s, active_page, cx)),
                    ),
            )
            .child(self.render_footer(&s, dirty, cx))
    }
}
