//! 设置页通用表单控件（逐页像素对齐）：16px 复选框、28px 下拉框、分组标题分隔线与描边按钮。
//!
//! 几何/颜色取自 2026.3 设置实拍（客户区 884×692）：
//! - 复选框 16×16，未选中 1px `control_border` / `control_bg`，选中整块 `checkbox_checked` + 白勾；
//! - 下拉框高 28、圆角 4、1px 描边 `input_border`、底色 `menu_bg`，禁用态描边 `menu_border`、
//!   文字 `text_disabled`、底色透明；
//! - 分组标题 13px 文本 + 6px 间隔 + 1px `menu_border` 横线到底；
//! - 描边按钮高 28、圆角 4、1px `input_border`、文字 13px。

use gpui_kit::component::{Icon, IconName};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, ClickEvent, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div,
    px,
};

use crate::design::Settings;

/// 勾选图标（白色 16×16 盒内 10×8 勾）。
const CHECK_SVG: &[u8] = br##"<svg width="12" height="12" viewBox="0 0 12 12" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M2.2 6.2L4.8 8.8L9.8 3.4" stroke="#FFFFFF" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;

/// 齿轮图标（16×16 线框）。
const GEAR_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M6.6 1.5h2.8l.4 1.7 1.3.8 1.7-.5 1.4 2.4-1.2 1.3v1.6l1.2 1.3-1.4 2.4-1.7-.5-1.3.8-.4 1.7H6.6l-.4-1.7-1.3-.8-1.7.5L1.8 10l1.2-1.3V7.1L1.8 5.8l1.4-2.4 1.7.5 1.3-.8.4-1.6Z" fill="none" stroke="#000000" stroke-width="1.2" stroke-linejoin="round"/><circle cx="8" cy="8" r="2" fill="none" stroke="#000000" stroke-width="1.2"/></svg>"##;

/// 9×9 页面作用域图标（窗口外框 + 顶栏）。
const SCOPE_SVG: &[u8] = br##"<svg width="9" height="9" viewBox="0 0 9 9" fill="none" xmlns="http://www.w3.org/2000/svg"><path fill-rule="evenodd" clip-rule="evenodd" d="M1 3V6C1 6.55228 1.44772 7 2 7H7C7.55228 7 8 6.55228 8 6V3H1ZM8 2H1C1 1.44772 1.44772 1 2 1H7C7.55228 1 8 1.44772 8 2ZM0 6V2C0 0.895431 0.895431 0 2 0H7C8.10457 0 9 0.895431 9 2V6C9 7.10457 8.10457 8 7 8H2C0.89543 8 0 7.10457 0 6Z" fill="#000000"/></svg>"##;

/// 8×8 外链箭头（IDEA 设置实拍：右上箭头 + 顶/右箭头边，浅灰 `#C3C5CB` 7×7 墨迹）。
const EXTERNAL_LINK_SVG: &[u8] = br##"<svg width="8" height="8" viewBox="0 0 8 8" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M1.5 6.5L6.5 1.5M2 1.5H6.5V6" stroke="#000000" stroke-width="1.1" stroke-linecap="square"/></svg>"##;

/// 9×5 实心三角（数值 spinner 上下箭头；IDEA 设置实拍上/下各 9×5、间距 3px）。
const SPINNER_UP_SVG: &[u8] = br##"<svg width="9" height="5" viewBox="0 0 9 5" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M0 5L4.5 0L9 5Z" fill="#000000"/></svg>"##;
const SPINNER_DOWN_SVG: &[u8] = br##"<svg width="9" height="5" viewBox="0 0 9 5" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M0 0L4.5 5L9 0Z" fill="#000000"/></svg>"##;

/// 14×14 双向展开箭头（例外主机等右端展开按钮；IDEA 设置实拍两枚对角箭头，墨迹 14×14）。
const EXPAND_ARROWS_SVG: &[u8] = br##"<svg width="14" height="14" viewBox="0 0 14 14" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M7.5 6.5L13 1M8.5 1H13V5.5M6.5 7.5L1 13M5.5 13H1V8.5" stroke="#000000" stroke-width="1.3" stroke-linecap="square"/></svg>"##;

/// 双向展开箭头图标（14×14，按传入颜色染色）。
pub fn expand_arrows(color: Hsla) -> AnyElement {
    Icon::default()
        .data(EXPAND_ARROWS_SVG)
        .size(px(14.))
        .text_color(color)
        .into_any_element()
}

/// 设置页外链箭头图标（8×8，按传入颜色染色）。
pub fn external_link_arrow(color: Hsla) -> AnyElement {
    Icon::default()
        .data(EXTERNAL_LINK_SVG)
        .size(px(8.))
        .text_color(color)
        .into_any_element()
}

/// 数值 spinner 实心三角（9×5，`up=false` 为向下）。
pub fn spinner_triangle(up: bool, color: Hsla) -> AnyElement {
    Icon::default()
        .data(if up { SPINNER_UP_SVG } else { SPINNER_DOWN_SVG })
        .size(px(9.))
        .text_color(color)
        .into_any_element()
}

/// 9×9 作用域图标（按 `scope_icon` 令牌染色）。
pub fn scope_icon(s: &Settings) -> AnyElement {
    Icon::default()
        .data(SCOPE_SVG)
        .size(px(9.))
        .text_color(s.scope_icon)
        .into_any_element()
}

pub fn label(text: impl Into<SharedString>, s: &Settings) -> AnyElement {
    div()
        .text_size(px(13.))
        .line_height(px(16.))
        .text_color(s.text)
        .whitespace_nowrap()
        .child(text.into())
        .into_any_element()
}

pub fn secondary_text(
    id: impl Into<SharedString>,
    text: impl Into<SharedString>,
    s: &Settings,
) -> AnyElement {
    div()
        .id(id.into())
        .test_support()
        .text_size(px(12.))
        .line_height(px(15.))
        .text_color(s.text_secondary)
        .child(text.into())
        .into_any_element()
}

/// 16×16 复选框本体（无文字）。`enabled=false` 时保持可见但不响应点击。
pub fn checkbox_box(
    id: impl Into<SharedString>,
    checked: bool,
    enabled: bool,
    s: &Settings,
    on_toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    checkbox_box_state(
        id,
        if checked {
            CheckState::On
        } else {
            CheckState::Off
        },
        enabled,
        s,
        on_toggle,
    )
}

/// 复选框三态（组复选框：未选/部分/全选）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckState {
    Off,
    Partial,
    On,
}

/// 16×16 三态复选框本体。禁用态已勾选使用 `control_disabled_bg` + 灰色勾（实拍 #393B40/#6F737A）。
pub fn checkbox_box_state(
    id: impl Into<SharedString>,
    state: CheckState,
    enabled: bool,
    s: &Settings,
    on_toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let active = state != CheckState::Off;
    let aria = match state {
        CheckState::On => "已勾选",
        CheckState::Partial => "部分选中",
        CheckState::Off => "未勾选",
    };
    let fill = if enabled {
        s.checkbox_checked
    } else {
        s.control_disabled_bg
    };
    let mark = if enabled { Hsla::white() } else { s.scope_icon };
    div()
        .id(id.into())
        .aria_label(aria)
        .test_support()
        .size(px(16.))
        .flex_none()
        .rounded(px(2.))
        .flex()
        .items_center()
        .justify_center()
        .when(active, |this| this.bg(fill))
        .when(!active, |this| {
            this.bg(if enabled {
                s.control_bg
            } else {
                s.control_disabled_bg
            })
            .border_1()
            .border_color(s.control_border)
        })
        .when(enabled, |this| this.cursor_pointer().on_click(on_toggle))
        .when(active, |this| {
            this.child(match state {
                CheckState::On => Icon::default()
                    .data(CHECK_SVG)
                    .size(px(12.))
                    .text_color(mark)
                    .into_any_element(),
                CheckState::Partial => div()
                    .w(px(9.))
                    .h(px(2.))
                    .rounded(px(1.))
                    .bg(mark)
                    .into_any_element(),
                CheckState::Off => div().into_any_element(),
            })
        })
        .into_any_element()
}

/// 复选框 + 8px 间距 + 13px 文本（单行 16px 盒对齐）。
pub fn checkbox_row(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    checked: bool,
    enabled: bool,
    s: &Settings,
    on_toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let text = label.into();
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(checkbox_box(id, checked, enabled, s, on_toggle))
        .child(
            div()
                .text_size(px(13.))
                .line_height(px(16.))
                .text_color(if enabled { s.text } else { s.text_disabled })
                .whitespace_nowrap()
                .child(text),
        )
        .into_any_element()
}

/// 16×16 单选圆钮槽位（IDEA 设置实拍：视觉圆 18×18 居中溢出槽位 1px；已选 #3574F0 底 +
/// 6px 白点；未选 #2B2D30 底 + #5A5D63 边；禁用态 #393B40 底 / #4C4F56 边 / #6F737A 点）。
pub fn radio_button(
    id: impl Into<SharedString>,
    selected: bool,
    enabled: bool,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let fill = if !enabled {
        s.control_disabled_bg
    } else if selected {
        s.checkbox_checked
    } else {
        s.control_bg
    };
    let dot = if enabled { Hsla::white() } else { s.scope_icon };
    let circle = div()
        .size(px(18.))
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(fill)
        .when(!selected, |this| {
            this.border_1().border_color(if enabled {
                s.control_border
            } else {
                s.text_disabled
            })
        })
        .when(selected, |this| {
            this.child(div().size(px(6.)).rounded_full().bg(dot))
        });
    div()
        .id(id.into())
        .aria_label(if selected { "已选择" } else { "未选择" })
        .test_support()
        .size(px(16.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .when(enabled, |this| this.cursor_pointer().on_click(on_click))
        .child(circle)
        .into_any_element()
}

/// 28px 下拉框（闭合态）：`label` + 可选弱化后缀 + 右侧下拉箭头。
pub fn combo_box(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    suffix: Option<String>,
    width: f32,
    enabled: bool,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let text = label.into();
    let arrow = if enabled {
        s.text_secondary
    } else {
        s.text_disabled
    };
    div()
        .id(id.into())
        .aria_label(text.clone())
        .test_support()
        .h(px(28.))
        .w(px(width))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(6.))
        .pl(px(11.))
        .pr(px(9.))
        .rounded(px(4.))
        .border_1()
        .border_color(if enabled {
            s.input_border
        } else {
            s.menu_border
        })
        .when(enabled, |this| this.bg(s.menu_bg).cursor_pointer())
        .when(!enabled, |this| this.bg(Hsla::transparent_black()))
        .when(enabled, |this| this.on_click(on_click))
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_size(px(13.))
                .text_color(if enabled { s.text } else { s.text_disabled })
                .child(text),
        )
        .when_some(suffix, |this, muted| {
            this.child(
                div()
                    .flex_none()
                    .text_size(px(12.))
                    .text_color(if enabled {
                        s.text_secondary
                    } else {
                        s.text_disabled
                    })
                    .child(muted),
            )
        })
        .child(div().flex_1())
        .child(
            Icon::new(IconName::ChevronDown)
                .size(px(12.))
                .text_color(arrow),
        )
        .into_any_element()
}

/// 齿轮图标按钮（16×16，点击回调）。
pub fn gear_button(
    id: impl Into<SharedString>,
    enabled: bool,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id.into())
        .aria_label("设置")
        .test_support()
        .size(px(16.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .when(enabled, |this| {
            this.cursor_pointer()
                .rounded(px(3.))
                .hover(|style| style.bg(s.row_hover_bg))
                .on_click(on_click)
        })
        .child(
            Icon::default()
                .data(GEAR_SVG)
                .size(px(16.))
                .text_color(if enabled {
                    s.text_secondary
                } else {
                    s.text_disabled
                }),
        )
        .into_any_element()
}

/// 分组标题：13px 文本 + 6px 间隔 + 1px 横线。
pub fn section_header(title: impl Into<SharedString>, s: &Settings) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .w_full()
        .child(
            div()
                .flex_none()
                .text_size(px(13.))
                .text_color(s.text)
                .child(title.into()),
        )
        .child(div().flex_1().h(px(1.)).bg(s.menu_border))
        .into_any_element()
}

/// 28px 搜索输入框（左侧 16px 放大镜、`input_border` 描边、4px 圆角、宽 294px）。
pub fn search_input(
    id: impl Into<SharedString>,
    input: &gpui_kit::Entity<gpui_kit::component::input::InputState>,
    aria_label: &str,
    s: &Settings,
) -> AnyElement {
    let input_element = gpui_kit::component::input::Input::new(input)
        .aria_label(aria_label.to_string())
        .cleanable(false)
        .focus_bordered(false)
        .w_full()
        .bg(s.input_bg)
        .border_color(s.input_border)
        .text_color(s.text)
        .text_size(px(13.))
        .rounded(px(4.))
        .prefix(Icon::new(IconName::Search).size(px(16.)).text_color(s.icon));
    div()
        .id(id.into())
        .test_support()
        .w(px(294.))
        .h(px(28.))
        .child(gpui_kit::Styled::h(input_element, px(28.)))
        .into_any_element()
}

/// 28px 可编辑下拉框的只读外观（左侧文本宽 57px + 1px 分隔 + 右侧箭头），用于缩放/字号等。
pub fn split_combo_box(
    id: impl Into<SharedString>,
    text: impl Into<SharedString>,
    width: f32,
    enabled: bool,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let text = text.into();
    let border = if enabled {
        s.input_border
    } else {
        s.menu_border
    };
    let fg = if enabled { s.text } else { s.text_disabled };
    div()
        .id(id.into())
        .aria_label(text.clone())
        .test_support()
        .h(px(28.))
        .w(px(width))
        .flex_none()
        .flex()
        .rounded(px(4.))
        .border_1()
        .border_color(border)
        .when(enabled, |this| this.bg(s.menu_bg).cursor_pointer())
        .when(enabled, |this| this.on_click(on_click))
        .child(
            div()
                .w(px(width - 29.))
                .h_full()
                .flex()
                .items_center()
                .pl(px(11.))
                .text_size(px(13.))
                .text_color(fg)
                .child(text),
        )
        .child(div().w(px(1.)).h_full().bg(border))
        .child(
            div()
                .flex_1()
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    Icon::new(IconName::ChevronDown)
                        .size(px(12.))
                        .text_color(if enabled {
                            s.text_secondary
                        } else {
                            s.text_disabled
                        }),
                ),
        )
        .into_any_element()
}

/// 描边按钮（高 28、圆角 4、居中 13px 文本）。
pub fn outline_button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    width: f32,
    enabled: bool,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let text = label.into();
    div()
        .id(id.into())
        .aria_label(text.clone())
        .test_support()
        .h(px(28.))
        .w(px(width))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .border_1()
        .border_color(if enabled {
            s.input_border
        } else {
            s.menu_border
        })
        .text_size(px(13.))
        .text_color(if enabled { s.text } else { s.text_disabled })
        .when(enabled, |this| {
            this.cursor_pointer()
                .hover(|style| style.bg(s.row_hover_bg))
                .on_click(on_click)
        })
        .child(text)
        .into_any_element()
}
