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
    SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window,
    deferred, div, px,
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

/// 16×16 文件夹轮廓图标（路径字段右侧浏览按钮；14×12 墨迹对齐 IDEA 实拍）。
const FOLDER_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M1.5 2.5H6.5L8.5 4.5H14.5V13.5H1.5Z" stroke="#000000" stroke-width="1" stroke-linejoin="miter"/></svg>"##;

/// 12×12 地球图标（Schema 字段右侧远程架构 URL 按钮；取自 IDEA Community
/// `expui/codeInsight/inlayGlobe_dark.svg` 的轮廓，Apache-2.0）。
const WEB_SVG: &[u8] = br##"<svg width="12" height="12" viewBox="0 0 12 12" fill="none" xmlns="http://www.w3.org/2000/svg"><circle cx="6" cy="6" r="5.5" stroke="#000000"/><path d="M8.5 6C8.5 7.59606 8.17547 9.01631 7.67411 10.019C7.15779 11.0517 6.53701 11.5 6 11.5C5.46299 11.5 4.84221 11.0517 4.32589 10.019C3.82453 9.01631 3.5 7.59606 3.5 6C3.5 4.40394 3.82453 2.98369 4.32589 1.98097C4.84221 0.948332 5.46299 0.5 6 0.5C6.53701 0.5 7.15779 0.948332 7.67411 1.98097C8.17547 2.98369 8.5 4.40394 8.5 6Z" stroke="#000000"/><path d="M11 4.5H1M11 7.5H1" stroke="#000000"/></svg>"##;

/// 16×16 齿轮（取自 IDEA Community `expui/general/settings.svg`，Apache-2.0）。
const GEAR_MENU_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path fill-rule="evenodd" clip-rule="evenodd" d="M3.22655 4.36961C2.92233 4.76924 2.66735 5.20781 2.47037 5.67626L3.30992 7.0943C3.6406 7.65283 3.6406 8.34718 3.30992 8.9057L2.47037 10.3237C2.66736 10.7922 2.92233 11.2308 3.22656 11.6304L4.87261 11.6124C5.52165 11.6053 6.12297 11.9524 6.44133 12.5181L7.24899 13.953C7.49593 13.984 7.74792 14 8.00408 14C8.2602 14 8.51214 13.984 8.75904 13.9531L9.56671 12.5181C9.88507 11.9524 10.4864 11.6053 11.1354 11.6124L12.7816 11.6304C13.0858 11.2308 13.3408 10.7923 13.5377 10.3239L12.6981 8.9057C12.3674 8.34718 12.3674 7.65283 12.6981 7.0943L13.5377 5.67613C13.3408 5.20773 13.0858 4.76921 12.7816 4.36961L11.1354 4.38764C10.4864 4.39475 9.88507 4.04758 9.56671 3.48194L8.75904 2.04693C8.51214 2.01599 8.2602 2 8.00408 2C7.74792 2 7.49594 2.016 7.24899 2.04695L6.44133 3.48194C6.12297 4.04758 5.52165 4.39475 4.87261 4.38764L3.22655 4.36961ZM10.655 8.00001C10.655 9.46412 9.46811 10.651 8.004 10.651C6.5399 10.651 5.353 9.46412 5.353 8.00001C5.353 6.53591 6.5399 5.34902 8.004 5.34902C9.46811 5.34902 10.655 6.53591 10.655 8.00001ZM4.88356 3.3877C5.16752 3.39081 5.4306 3.23892 5.56988 2.99146L6.43817 1.44875C6.54914 1.25159 6.7401 1.1101 6.96387 1.07676C7.30327 1.0262 7.65062 1 8.00408 1C8.3575 1 8.7048 1.02619 9.04414 1.07674C9.26792 1.11007 9.45889 1.25157 9.56986 1.44873L10.4382 2.99146C10.5774 3.23892 10.8405 3.39081 11.1245 3.3877L12.8938 3.36832C13.1196 3.36585 13.3372 3.46012 13.4781 3.63661C13.9099 4.17766 14.2632 4.78416 14.5207 5.43884C14.6034 5.6491 14.5763 5.88489 14.4612 6.07931L13.5586 7.60376C13.4139 7.84811 13.4139 8.15189 13.5586 8.39625L14.4612 9.92069C14.5763 10.1151 14.6034 10.3509 14.5207 10.5612C14.2632 11.2158 13.9099 11.8223 13.4781 12.3634C13.3372 12.5399 13.1196 12.6342 12.8938 12.6317L11.1245 12.6123C10.8405 12.6092 10.5774 12.7611 10.4382 13.0085L9.56986 14.5513C9.45889 14.7484 9.26792 14.8899 9.04414 14.9233C8.7048 14.9738 8.3575 15 8.00408 15C7.65062 15 7.30327 14.9738 6.96387 14.9232C6.7401 14.8899 6.54914 14.7484 6.43817 14.5512L5.56988 13.0085C5.4306 12.7611 5.16752 12.6092 4.88356 12.6123L3.1144 12.6317C2.8886 12.6342 2.67096 12.5399 2.5301 12.3634C2.09822 11.8223 1.74489 11.2158 1.48738 10.561C1.40469 10.3508 1.43184 10.115 1.54695 9.92057L2.44942 8.39625C2.5941 8.15189 2.5941 7.84811 2.44942 7.60376L1.54695 6.07944C1.43184 5.88502 1.40469 5.64924 1.48738 5.43898C1.74489 4.78425 2.09822 4.1777 2.53009 3.63661C2.67096 3.46012 2.8886 3.36585 3.1144 3.36832L4.88356 3.3877ZM9.655 8.00001C9.655 8.91183 8.91582 9.65101 8.004 9.65101C7.09218 9.65101 6.353 8.91183 6.353 8.00001C6.353 7.08819 7.09218 6.34902 8.004 6.34902C8.91582 6.34902 9.655 7.08819 9.655 8.00001Z" fill="#000000"/></svg>"##;

/// 4×4 右下角下拉三角（与齿轮组合成 IDEA actionsButton 图标）。
const GEAR_CORNER_SVG: &[u8] = br##"<svg width="4" height="4" viewBox="0 0 4 4" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M4 0V4H0Z" fill="#000000"/></svg>"##;

/// 16×16 文件夹图标（按传入颜色染色）。
pub fn folder_icon(color: Hsla) -> AnyElement {
    Icon::default()
        .data(FOLDER_SVG)
        .size(px(16.))
        .text_color(color)
        .into_any_element()
}

/// 12×12 地球图标（按传入颜色染色）。
pub fn web_icon(color: Hsla) -> AnyElement {
    Icon::default()
        .data(WEB_SVG)
        .size(px(12.))
        .text_color(color)
        .into_any_element()
}

/// 16×16 齿轮菜单图标（右下角带下拉小三角，按传入颜色染色）。
pub fn actions_gear_icon(color: Hsla) -> AnyElement {
    div()
        .relative()
        .size(px(16.))
        .child(
            Icon::default()
                .data(GEAR_MENU_SVG)
                .size(px(16.))
                .text_color(color),
        )
        .child(
            div().absolute().left(px(13.)).top(px(13.)).child(
                Icon::default()
                    .data(GEAR_CORNER_SVG)
                    .size(px(4.))
                    .text_color(color),
            ),
        )
        .into_any_element()
}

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

/// 保留菜单在控件旁的布局位置，但在普通页面内容和点击遮罩之后绘制。
/// 绝对定位和 `occlude` 本身都不会改变绘制顺序。
pub(crate) fn choice_popup(menu: impl IntoElement) -> AnyElement {
    deferred(menu).with_priority(2).into_any_element()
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
