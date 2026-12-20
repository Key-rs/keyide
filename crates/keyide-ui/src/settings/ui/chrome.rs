//! 设置窗口框架部件（P7.1/P7.2）：顶栏标题 + 历史/固定/侧栏按钮，页脚帮助 +
//! 消息 + `确定 / 取消 / 应用(A)`。

use gpui_kit::component::{Icon, TitleBar};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window,
    div, px,
};

use super::SettingsView;
use super::icons;
use super::tree::TreeNode;
use crate::design::Settings;

impl SettingsView {
    /// 自绘深色窗口标题栏（`设置 - keyide` + 最小化/最大化/关闭），
    /// 避免 Windows 标题栏强调色把独立设置窗口染成蓝色。
    pub(super) fn render_window_titlebar(
        &self,
        s: &Settings,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        TitleBar::new()
            .h(px(36.))
            .pl_0()
            .border_b_1()
            .border_color(s.border)
            .bg(s.titlebar_bg)
            .text_color(s.text)
            .child(
                div()
                    .id("settings-window-title")
                    .aria_label(super::window_title())
                    .test_support()
                    .h_full()
                    .pl_4()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(icons::title_icon(s.icon, cx))
                    .child(div().text_size(px(13.)).child(super::window_title())),
            )
            .into_any_element()
    }

    pub(super) fn render_header(
        &self,
        s: &Settings,
        active: Option<&TreeNode>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let can_back = self.can_go_back();
        let can_forward = self.can_go_forward();
        let pinned = self.pinned;
        let pin_label = if pinned {
            "取消固定"
        } else {
            "固定设置窗口"
        };
        let sidebar_label = if self.sidebar_visible {
            "隐藏侧栏"
        } else {
            "显示侧栏"
        };
        div()
            .id("settings-header")
            .test_support()
            .h(px(52.))
            .flex_none()
            .px_4()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .border_b_1()
            .border_color(s.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .when_some(active, |this, node| {
                        this.child(icons::page_icon(node.kind, px(18.), s.icon, cx))
                            .child(
                                div()
                                    .id("settings-title")
                                    .aria_label(node.title.clone())
                                    .test_support()
                                    .text_size(px(14.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(s.text)
                                    .child(node.title.clone()),
                            )
                    }),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(icon_button(
                        "settings-back",
                        "后退",
                        icons::back_icon(s.icon, cx),
                        can_back,
                        false,
                        s,
                        cx.listener(Self::on_back),
                    ))
                    .child(icon_button(
                        "settings-forward",
                        "前进",
                        icons::forward_icon(s.icon, cx),
                        can_forward,
                        false,
                        s,
                        cx.listener(Self::on_forward),
                    ))
                    .child(icon_button(
                        "settings-pin",
                        pin_label,
                        icons::pin_icon(pinned, s.icon, cx),
                        true,
                        pinned,
                        s,
                        cx.listener(Self::on_pin),
                    ))
                    .child(icon_button(
                        "settings-sidebar-toggle",
                        sidebar_label,
                        icons::sidebar_icon(self.sidebar_visible, s.icon),
                        true,
                        false,
                        s,
                        cx.listener(Self::on_toggle_sidebar),
                    )),
            )
            .into_any_element()
    }

    /// 离开未保存页确认浮层（BHV-06）：放弃更改 / 取消。
    pub(super) fn render_pending_switch_confirm(
        &self,
        s: &Settings,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let target = self.pending_switch.as_deref()?;
        let target_title = super::tree::find(&self.tree, target)
            .map(|node| node.title.clone())
            .unwrap_or_else(|| target.to_string());
        let message = format!("当前页面有未保存的更改。切换到“{target_title}”将放弃这些更改。");
        Some(
            div()
                .id("settings-leave-confirm")
                .test_support()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(s.titlebar_bg.opacity(0.55))
                .occlude()
                .child(
                    div()
                        .id("settings-leave-dialog")
                        .test_support()
                        .w(px(420.))
                        .max_w(px(460.))
                        .p_4()
                        .rounded(px(8.))
                        .bg(s.menu_bg)
                        .border_1()
                        .border_color(s.menu_border)
                        .flex()
                        .flex_col()
                        .gap_4()
                        .child(
                            div()
                                .text_size(px(13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(s.text)
                                .child("放弃未保存的更改？"),
                        )
                        .child(
                            div()
                                .id("settings-leave-message")
                                .aria_label(message.clone())
                                .test_support()
                                .text_size(px(12.))
                                .line_height(gpui_kit::relative(1.55))
                                .text_color(s.text_muted)
                                .child(message),
                        )
                        .child(
                            div()
                                .flex()
                                .justify_end()
                                .gap_2()
                                .child(settings_button(
                                    "settings-leave-discard",
                                    "放弃更改",
                                    true,
                                    true,
                                    s,
                                    cx.listener(Self::on_leave_discard),
                                ))
                                .child(settings_button(
                                    "settings-leave-cancel",
                                    "取消",
                                    false,
                                    true,
                                    s,
                                    cx.listener(Self::on_leave_cancel),
                                )),
                        ),
                )
                .into_any_element(),
        )
    }

    pub(super) fn render_footer(
        &self,
        s: &Settings,
        dirty: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let message = self.message.clone();
        let is_error = self.message_is_error;
        div()
            .id("settings-footer")
            .test_support()
            .h(px(56.))
            .flex_none()
            .px_4()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .bg(s.footer_bg)
            .border_t_1()
            .border_color(s.border)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(icon_button(
                        "settings-help",
                        "帮助",
                        icons::help_icon(s.icon, cx),
                        true,
                        false,
                        s,
                        cx.listener(Self::on_help),
                    ))
                    .when_some(message, |this, text| {
                        this.child(
                            div()
                                .id("settings-message")
                                .aria_label(text.clone())
                                .test_support()
                                .min_w_0()
                                .text_size(px(12.))
                                .text_color(if is_error { s.error } else { s.text_muted })
                                .child(text),
                        )
                    }),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(settings_button(
                        "settings-ok",
                        "确定",
                        true,
                        true,
                        s,
                        cx.listener(Self::on_ok),
                    ))
                    .child(settings_button(
                        "settings-cancel",
                        "取消",
                        false,
                        true,
                        s,
                        cx.listener(Self::on_cancel),
                    ))
                    .child(settings_button(
                        "settings-apply",
                        "应用(A)",
                        false,
                        dirty,
                        s,
                        cx.listener(Self::on_apply),
                    )),
            )
            .into_any_element()
    }
}

fn icon_button(
    id: &'static str,
    label: &str,
    icon: Icon,
    enabled: bool,
    active: bool,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .aria_label(label.to_string())
        .test_support()
        .size(px(28.))
        .flex_none()
        .rounded(px(6.))
        .flex()
        .items_center()
        .justify_center()
        .when(active, |this| this.bg(s.row_selected_bg))
        .when(enabled, |this| {
            this.cursor_pointer()
                .when(!active, |this| this.hover(|style| style.bg(s.row_hover_bg)))
                .on_click(
                    move |event: &ClickEvent, window: &mut Window, cx: &mut App| {
                        on_click(event, window, cx);
                    },
                )
        })
        .when(!enabled, |this| this.opacity(0.35))
        .child(icon)
        .into_any_element()
}

fn settings_button(
    id: &'static str,
    label: &str,
    primary: bool,
    enabled: bool,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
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
        .min_w(px(72.))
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
        .into_any_element()
}
