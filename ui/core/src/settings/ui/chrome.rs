//! 设置窗口框架部件（P7.1/P7.2 → R3-01 对齐 IDEA 2026.3 Settings 实拍）：
//! 40px 自绘标题栏（图标 + 标题 + 仅关闭键）、36px 面包屑页头（路径 + 后退/前进/pin）、
//! 50px 页脚（帮助 + 消息 + `确定 / 取消 / 应用(A)`）。
//!
//! 几何与配色来自 `.scratch/idea-ref/settings/idea-settings-overview.png`（客户区 884×692）：
//! 标题栏无底部分隔线、背景 `#191A1C`；标题图标 16×16 @ (12,12)；关闭键 32×40 贴右缘；
//! 页头面包屑左距 16、13px 半粗 `#D1D3D9`；右侧三枚 24×24 图标钮（pin 按钮底 `#40434A` 系
//! 近 measured `#3E3F40`）；页脚顶线 1px `#26282C`，按钮 72×28、圆角 4、间距 12、右距 15，
//! 主按钮底 `#3871E1`、次按钮边 `#40434A`、禁用按钮边 `#33353B` + 文字 `#4C4F56`。

use gpui_kit::component::TitleBar;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window,
    WindowControlArea, div, px, relative,
};

use super::SettingsView;
use super::icons;
use super::tree::{self, TreeNode};
use crate::design::Settings;

impl SettingsView {
    /// 自绘深色窗口标题栏（`设置 - keyide` + 右侧关闭键，对齐 IDEA 设置窗 pinned 态）。
    ///
    /// 40px 高、背景 `titlebar_bg`；不画底部分隔线（IDEA 实拍标题栏与侧栏同底色连续）。
    pub(super) fn render_window_titlebar(
        &self,
        s: &Settings,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        TitleBar::new()
            .window_controls(false)
            .h(px(40.))
            .pl_0()
            .pr_0()
            .border_b_1()
            .border_color(s.titlebar_bg)
            .bg(s.titlebar_bg)
            .text_color(s.text)
            .child(
                div()
                    .id("settings-window-title")
                    .aria_label(super::window_title())
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .pl(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(icons::title_icon(s.icon, cx))
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(s.text)
                            .child(super::window_title()),
                    ),
            )
            .child(self.render_close_button(s, cx))
            .into_any_element()
    }

    fn render_close_button(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let hover = s.row_hover_bg;
        let icon = icons::close_icon(s.icon, cx);
        let parent_window = self.parent_window;
        div()
            .id("settings-window-close")
            .aria_label("关闭")
            .test_support()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .w(px(32.))
            .h_full()
            .hover(move |style| style.bg(hover))
            .when(cfg!(target_os = "windows"), |this| {
                this.occlude().window_control_area(WindowControlArea::Close)
            })
            .when(!cfg!(target_os = "windows"), |this| {
                this.on_click(move |_: &ClickEvent, window, cx| {
                    super::close_settings_window(window, parent_window);
                    cx.stop_propagation();
                })
            })
            .child(icon)
            .into_any_element()
    }

    pub(super) fn render_header(
        &self,
        s: &Settings,
        active: Option<&TreeNode>,
        toolbar: Option<AnyElement>,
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
        let mut crumbs: Vec<AnyElement> = Vec::new();
        if let Some(node) = active {
            let path = tree::path_ids(&self.tree, &node.id).unwrap_or_default();
            let ancestors: Vec<&TreeNode> = path
                .iter()
                .filter(|id| id.as_str() != node.id.as_str())
                .filter_map(|id| tree::find(&self.tree, id))
                .collect();
            for ancestor in ancestors {
                crumbs.push(
                    div()
                        .flex_none()
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(s.text)
                        .child(ancestor.title.clone())
                        .into_any_element(),
                );
                crumbs.push(
                    div()
                        .flex_none()
                        .px(px(5.))
                        .text_size(px(12.))
                        .text_color(s.text_muted)
                        .child("›")
                        .into_any_element(),
                );
            }
            crumbs.push(
                div()
                    .id("settings-title")
                    .aria_label(node.title.clone())
                    .test_support()
                    .flex_none()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(s.text)
                    .child(node.title.clone())
                    .into_any_element(),
            );
            if node.project_scoped || node.id == "look-feel" {
                crumbs.push(
                    div()
                        .id("settings-header-scope")
                        .aria_label("页面作用域")
                        .test_support()
                        .flex_none()
                        .pl(px(8.))
                        .flex()
                        .items_center()
                        .child(super::controls::scope_icon(s))
                        .into_any_element(),
                );
            }
        }
        div()
            .id("settings-header")
            .test_support()
            .h(px(36.))
            .flex_none()
            .pl(px(16.))
            .pr(px(9.))
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .child(
                div()
                    .flex()
                    .items_center()
                    .min_w_0()
                    .overflow_hidden()
                    .children(crumbs),
            )
            .when_some(toolbar, |header, toolbar| {
                header.child(
                    div()
                        .flex()
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .child(toolbar),
                )
            })
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .child(icon_button(
                        "settings-back",
                        "后退",
                        icons::back_icon(s.icon, cx).into_any_element(),
                        can_back,
                        false,
                        s,
                        cx.listener(Self::on_back),
                    ))
                    .child(icon_button(
                        "settings-forward",
                        "前进",
                        icons::forward_icon(s.icon, cx).into_any_element(),
                        can_forward,
                        false,
                        s,
                        cx.listener(Self::on_forward),
                    ))
                    .child(icon_button(
                        "settings-pin",
                        pin_label,
                        icons::pin_icon(pinned, s.icon, cx).into_any_element(),
                        true,
                        pinned,
                        s,
                        cx.listener(Self::on_pin),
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
                                .line_height(relative(1.55))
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
            // 1px 顶部分隔线 + 50px 内容区（IDEA 实拍分隔线 y=641、按钮 y=653..680、底 692）。
            .h(px(51.))
            .flex_none()
            .pl(px(14.))
            .pr(px(15.))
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
                        help_glyph(s),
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
                    .gap(px(12.))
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

/// 页头/页脚图标钮：24×24、圆角 4；pin 按下态底色取 `input_border`（IDEA 实拍 `#3E3F40` 近似）。
/// 帮助图标按 IDEA 实拍 20px 绘制（页脚 `?` 圆环 20×20 @ x=16）。
fn icon_button(
    id: &'static str,
    label: &str,
    icon: AnyElement,
    enabled: bool,
    active: bool,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .aria_label(label.to_string())
        .test_support()
        .size(px(24.))
        .flex_none()
        .rounded(px(4.))
        .flex()
        .items_center()
        .justify_center()
        .when(active, |this| this.bg(s.input_border))
        .when(enabled, |this| {
            this.cursor_pointer()
                .when(!active, |this| this.hover(|style| style.bg(s.row_hover_bg)))
                .on_click(
                    move |event: &ClickEvent, window: &mut Window, cx: &mut App| {
                        on_click(event, window, cx);
                    },
                )
        })
        .when(!enabled, |this| this.opacity(0.45))
        .child(icon)
        .into_any_element()
}

/// 页脚帮助圆环 `?`（IDEA 实拍 22×22 圆环、1px 描边、13px 问号，中心 x26/y667）。
fn help_glyph(s: &Settings) -> AnyElement {
    div()
        .size(px(22.))
        .rounded_full()
        .border_1()
        .border_color(s.icon)
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(s.icon)
        .child("?")
        .into_any_element()
}

/// 页脚按钮：72×28、圆角 4、13px；主按钮蓝底白字（`#3871E1`），次按钮描边 `#40434A`，
/// 禁用态描边 `#33353B` + 文字 `text_disabled`（`#4C4F56`），不使用整体透明度弱化。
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
    let fg = if primary {
        s.accent_foreground
    } else if enabled {
        s.text
    } else {
        s.text_disabled
    };
    let border = if primary {
        s.accent
    } else if enabled {
        s.input_border
    } else {
        s.menu_border
    };
    div()
        .id(id)
        .aria_label(label.to_string())
        .test_support()
        .h(px(28.))
        .w(px(72.))
        .rounded(px(4.))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(13.))
        .text_color(fg)
        .border_1()
        .border_color(border)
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
        .child(label.to_string())
        .into_any_element()
}
