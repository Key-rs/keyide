//! 设置页公共 UI 组件层（form 引擎专用）：绝对坐标文本、复选框/单选/下拉/输入框、
//! 图标按钮、工具栏、列表行、表格、主从布局与弹层/对话框外壳。
//!
//! 几何/配色依据 IDEA 设置页 Islands Dark 实拍：正文 13px/行高 16、次要文本
//! 12px/行高 15、控件高 28、列表行高 24、勾选框 16、工具栏图标 `#C3C5CB`（禁用
//! `#5A5A5A`）、分隔线 `#33353B`、面板边框 `#26282C`。所有坐标均为相对设置页
//! 原点的绝对像素坐标；元素带 id 时统一注册测试标识，几何与交互均对齐设置页。

// 框架组件层供后续新页面使用；当前示范页只覆盖其中一部分。
#![allow(dead_code)]

use std::rc::Rc;

use crate::api::design::Settings;
use crate::api::kit::component::Icon;
use crate::api::kit::component::input::{Input, InputState};
use crate::api::kit::prelude::FluentBuilder as _;
use crate::api::kit::{
    AnyElement, App, ClickEvent, Entity, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, Rgba, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, TextAlign, Window, div, px,
};
use crate::api::settings::ui::controls;

/// 正文文本字号（IDEA 设置页实拍 13px）。
pub const TEXT_SIZE: f32 = 13.0;
/// 正文文本行高（IDEA 设置页实拍 16px）。
pub const TEXT_LINE_HEIGHT: f32 = 16.0;
/// 次要文本字号（IDEA 设置页实拍 12px）。
pub const SMALL_TEXT_SIZE: f32 = 12.0;
/// 次要文本行高（IDEA 设置页实拍 15px）。
pub const SMALL_LINE_HEIGHT: f32 = 15.0;
/// 输入框/下拉框/按钮的控件高度（IDEA 设置页实拍 28px）。
pub const CONTROL_HEIGHT: f32 = 28.0;
/// 菜单项/列表行的行高（IDEA 设置页实拍 24px）。
pub const ROW_HEIGHT: f32 = 24.0;
/// 复选框/单选槽位边长（IDEA 设置页实拍 16px）。
pub const CHECKBOX_SIZE: f32 = 16.0;

/// 工具栏图标启用态前景（Islands Dark `#C3C5CB`）。
pub const TOOLBAR_ICON_ENABLED: u32 = 0xC3C5CB;
/// 工具栏图标禁用态前景（IDEA 设置页实拍 `#5A5A5A`）。
pub const TOOLBAR_ICON_DISABLED: u32 = 0x5A5A5A;
/// 分组/工具栏分隔线颜色（IDEA 设置页实拍 `#33353B`）。
pub const DIVIDER_COLOR: u32 = 0x33353B;

/// 14×14 加号线框（`#000000` 以便按图标前景染色）。
pub const PLUS_SVG: &[u8] = br##"<svg width="14" height="14" viewBox="0 0 14 14" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M7 2.5V11.5M2.5 7H11.5" stroke="#000000" stroke-width="1.3" stroke-linecap="round"/></svg>"##;
/// 14×14 减号线框（`#000000` 以便按图标前景染色）。
pub const MINUS_SVG: &[u8] = br##"<svg width="14" height="14" viewBox="0 0 14 14" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M2.5 7H11.5" stroke="#000000" stroke-width="1.3" stroke-linecap="round"/></svg>"##;
/// 16×16 铅笔线框（`#000000` 以便按图标前景染色）。
pub const PENCIL_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M2.5 13.5L3.2 10.3L10.8 2.7L13.3 5.2L5.7 12.8L2.5 13.5Z" stroke="#000000" stroke-width="1.1" stroke-linejoin="round"/><path d="M9.6 3.9L12.1 6.4" stroke="#000000" stroke-width="1.1"/></svg>"##;
/// 16×16 复制线框（`#000000` 以便按图标前景染色）。
pub const COPY_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><rect x="5.5" y="5.5" width="8" height="9" rx="1" stroke="#000000" stroke-width="1.1"/><path d="M10.5 5.5V3.7C10.5 3.04 9.96 2.5 9.3 2.5H3.7C3.04 2.5 2.5 3.04 2.5 3.7V9.3C2.5 9.96 3.04 10.5 3.7 10.5H5.5" stroke="#000000" stroke-width="1.1" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
/// 14×14 上移箭头线框（`#000000` 以便按图标前景染色）。
pub const ARROW_UP_SVG: &[u8] = br##"<svg width="14" height="14" viewBox="0 0 14 14" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M7 12V2.5M2.8 6.7L7 2.5L11.2 6.7" stroke="#000000" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
/// 14×14 下移箭头线框（`#000000` 以便按图标前景染色）。
pub const ARROW_DOWN_SVG: &[u8] = br##"<svg width="14" height="14" viewBox="0 0 14 14" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M7 2V11.5M2.8 7.3L7 11.5L11.2 7.3" stroke="#000000" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
/// 16×16 下拉折角线框（`#000000` 以便按图标前景染色）。
pub const CHEVRON_DOWN_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M11.5 6.25L8 9.75L4.5 6.25" stroke="#000000" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
/// 8×6 精确下拉折角（VCS 设置页实测 chevron）。
pub const CHEVRON_8_SVG: &[u8] = br##"<svg width="8" height="6" viewBox="0 0 8 6" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M1 1L4 4L7 1" stroke="#000000" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
/// 精确下拉 chevron（Islands Dark 实测 `#9FA3AA`）。
pub const COMBO_CHEVRON: u32 = 0x9F_A3_AA;
/// spinner 启用三角（实测 `#9A9DA1`）。
pub const SPINNER_ARROW_ENABLED: u32 = 0x9A_9D_A1;
/// spinner 禁用三角（实测 `#585858`）。
pub const SPINNER_ARROW_DISABLED: u32 = 0x58_58_58;
/// 16×16 齿轮线框（自绘齿圈 + 8 齿，`#000000` 以便按图标前景染色）。
pub const GEAR_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><circle cx="8" cy="8" r="2.4" stroke="#000000" stroke-width="1.2"/><circle cx="8" cy="8" r="4.7" stroke="#000000" stroke-width="1.1"/><path d="M8 1.5V3.2M8 12.8V14.5M1.5 8H3.2M12.8 8H14.5M3.4 3.4L4.6 4.6M11.4 11.4L12.6 12.6M12.6 3.4L11.4 4.6M4.6 11.4L3.4 12.6" stroke="#000000" stroke-width="1.2" stroke-linecap="round"/></svg>"##;
/// 14×14 关闭叉号线框（`#000000` 以便按图标前景染色）。
pub const CLOSE_SVG: &[u8] = br##"<svg width="14" height="14" viewBox="0 0 14 14" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M3 3L11 11M11 3L3 11" stroke="#000000" stroke-width="1.3" stroke-linecap="round"/></svg>"##;
/// 14×14 对勾线框（`#000000` 以便按图标前景染色）。
pub const CHECK_SVG: &[u8] = br##"<svg width="14" height="14" viewBox="0 0 14 14" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M2.5 7.2L5.6 10.3L11.5 3.8" stroke="#000000" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
/// 14×14 帮助问号线框（`#000000` 以便按图标前景染色）。
pub const HELP_SVG: &[u8] = br##"<svg width="14" height="14" viewBox="0 0 14 14" fill="none" xmlns="http://www.w3.org/2000/svg"><circle cx="7" cy="7" r="6" stroke="#000000" stroke-width="1.1"/><path d="M5.3 5.4C5.3 4.4 6 3.7 7 3.7C8 3.7 8.7 4.4 8.7 5.3C8.7 6.1 8.3 6.5 7.6 6.9C7.1 7.2 6.9 7.5 6.9 8.1" stroke="#000000" stroke-width="1.1" stroke-linecap="round" stroke-linejoin="round"/><circle cx="6.9" cy="10.2" r="0.7" fill="#000000"/></svg>"##;

/// 0xRRGGBB 转为不透明 `Hsla`（与各设置页实拍色常量保持同一入口）。
pub fn hsla(rgb: u32) -> Hsla {
    Hsla::from(Rgba {
        r: ((rgb >> 16) & 0xFF) as f32 / 255.0,
        g: ((rgb >> 8) & 0xFF) as f32 / 255.0,
        b: (rgb & 0xFF) as f32 / 255.0,
        a: 1.0,
    })
}

/// 绝对定位文本盒：垂直居中，字号/行高按正文 13/16、小号 12/15 对齐，不换行。
#[allow(clippy::too_many_arguments)]
pub fn label_box(
    id: impl Into<SharedString>,
    text: impl Into<SharedString>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    s: &Settings,
    color: Hsla,
    size: f32,
) -> AnyElement {
    let _ = s;
    let text: SharedString = text.into();
    let line_height = if size >= TEXT_SIZE {
        TEXT_LINE_HEIGHT
    } else {
        SMALL_LINE_HEIGHT
    };
    div()
        .id(id.into())
        .test_support()
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(w))
        .h(px(h))
        .flex()
        .items_center()
        .text_size(px(size))
        .line_height(px(line_height))
        .text_color(color)
        .aria_label(text.clone())
        .whitespace_nowrap()
        .child(text)
        .into_any_element()
}

/// 次要说明文本盒：12px/15 行高、`s.text_secondary`。
pub fn secondary_label(
    id: impl Into<SharedString>,
    text: impl Into<SharedString>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    s: &Settings,
) -> AnyElement {
    label_box(id, text, x, y, w, h, s, s.text_secondary, SMALL_TEXT_SIZE)
}

/// 分组标题：绝对定位、13px/16 行高、`s.text`、不换行。
pub fn group_title(
    id: impl Into<SharedString>,
    text: impl Into<SharedString>,
    x: f32,
    y: f32,
    s: &Settings,
) -> AnyElement {
    let text: SharedString = text.into();
    div()
        .id(id.into())
        .test_support()
        .absolute()
        .left(px(x))
        .top(px(y))
        .h(px(TEXT_LINE_HEIGHT))
        .flex()
        .items_center()
        .text_size(px(TEXT_SIZE))
        .line_height(px(TEXT_LINE_HEIGHT))
        .text_color(s.text)
        .aria_label(text.clone())
        .whitespace_nowrap()
        .child(text)
        .into_any_element()
}

/// 1px 横向分隔线（IDEA 设置页实拍 `#33353B`）。
pub fn separator_line(
    id: impl Into<SharedString>,
    x: f32,
    y: f32,
    w: f32,
    s: &Settings,
) -> AnyElement {
    let _ = s;
    div()
        .id(id.into())
        .test_support()
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(w))
        .h(px(1.))
        .bg(hsla(DIVIDER_COLOR))
        .into_any_element()
}

/// 复选框 + 标签行：绝对定位在 (x,y)，16×16 复选框 + 8px 间距（标签盒起点 x+24）。
#[allow(clippy::too_many_arguments)]
pub fn checkbox_row(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    x: f32,
    y: f32,
    checked: bool,
    enabled: bool,
    s: &Settings,
    on_toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let id: SharedString = id.into();
    let label_id = SharedString::from(format!("{id}-label"));
    let label: SharedString = label.into();
    div()
        .absolute()
        .left(px(x))
        .top(px(y))
        .flex()
        .items_center()
        .gap(px(8.))
        .child(controls::checkbox_box(id, checked, enabled, s, on_toggle))
        .child(
            div()
                .id(label_id)
                .test_support()
                .h(px(TEXT_LINE_HEIGHT))
                .flex()
                .items_center()
                .text_size(px(TEXT_SIZE))
                .line_height(px(TEXT_LINE_HEIGHT))
                .text_color(if enabled { s.text } else { s.text_disabled })
                .aria_label(label.clone())
                .whitespace_nowrap()
                .child(label),
        )
        .into_any_element()
}

/// 单选圆钮 + 标签行：绝对定位在 (x,y)，16×16 槽位 + 8px 间距（标签盒起点 x+24）。
#[allow(clippy::too_many_arguments)]
pub fn radio_row(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    x: f32,
    y: f32,
    selected: bool,
    enabled: bool,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let id: SharedString = id.into();
    let label_id = SharedString::from(format!("{id}-label"));
    let label: SharedString = label.into();
    div()
        .absolute()
        .left(px(x))
        .top(px(y))
        .flex()
        .items_center()
        .gap(px(8.))
        .child(controls::radio_button(id, selected, enabled, s, on_click))
        .child(
            div()
                .id(label_id)
                .test_support()
                .h(px(TEXT_LINE_HEIGHT))
                .flex()
                .items_center()
                .text_size(px(TEXT_SIZE))
                .line_height(px(TEXT_LINE_HEIGHT))
                .text_color(if enabled { s.text } else { s.text_disabled })
                .aria_label(label.clone())
                .whitespace_nowrap()
                .child(label),
        )
        .into_any_element()
}

/// 下拉框：绝对定位在 (x,y)，内部沿用 `controls::combo_box` 的 28px 高/宽/交互。
#[allow(clippy::too_many_arguments)]
pub fn combo_at(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    suffix: Option<String>,
    x: f32,
    y: f32,
    width: f32,
    enabled: bool,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(width))
        .h(px(CONTROL_HEIGHT))
        .child(controls::combo_box(
            id, label, suffix, width, enabled, s, on_click,
        ))
        .into_any_element()
}

/// 精确样式下拉框（VCS 设置页实测：28 高、指定宽、1px `input_border`、`menu_bg` 底、
/// 文本左内距 9、8×6 chevron `#9FA3AA`；与 `combo_at` 的通用样式隔离，避免回归既有页）。
#[allow(clippy::too_many_arguments)]
pub fn combo_at_compact(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    x: f32,
    y: f32,
    width: f32,
    enabled: bool,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let id: SharedString = id.into();
    let label: SharedString = label.into();
    div()
        .id(id)
        .test_support()
        .aria_label(label.clone())
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(width))
        .h(px(CONTROL_HEIGHT))
        .rounded(px(4.))
        .border_1()
        .border_color(s.input_border)
        .bg(s.menu_bg)
        .when(enabled, |this| this.cursor_pointer().on_click(on_click))
        .child(
            div()
                .absolute()
                .left(px(9.))
                .top(px(0.))
                .h(px(CONTROL_HEIGHT))
                .flex()
                .items_center()
                .text_size(px(TEXT_SIZE))
                .line_height(px(TEXT_LINE_HEIGHT))
                .text_color(if enabled { s.text } else { s.text_disabled })
                .whitespace_nowrap()
                .child(label),
        )
        .child(
            div()
                .absolute()
                .left(px(width - 18.))
                .top(px(11.))
                .w(px(8.))
                .h(px(6.))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    Icon::default()
                        .data(CHEVRON_8_SVG)
                        .size(px(8.))
                        .text_color(hsla(COMBO_CHEVRON)),
                ),
        )
        .into_any_element()
}

/// 顶部对齐的说明文本块（12px/15、可换行、固定槽位高度）。
#[allow(clippy::too_many_arguments)]
pub fn comment_block(
    id: impl Into<SharedString>,
    text: impl Into<SharedString>,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    s: &Settings,
) -> AnyElement {
    let text: SharedString = text.into();
    div()
        .id(id.into())
        .test_support()
        .aria_label(text.clone())
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(width))
        .h(px(height))
        .text_size(px(SMALL_TEXT_SIZE))
        .line_height(px(SMALL_LINE_HEIGHT))
        .text_color(s.text_secondary)
        .whitespace_normal()
        .child(text)
        .into_any_element()
}

/// 28px 高数值 spinner：外部 id 为 `id_prefix`，上下箭头 id 为 `{id_prefix}-up/-down`。
#[allow(clippy::too_many_arguments)]
pub fn spinner_at(
    id_prefix: impl Into<SharedString>,
    input: &Entity<InputState>,
    x: f32,
    y: f32,
    width: f32,
    enabled: bool,
    s: &Settings,
    on_up: impl Fn(&mut Window, &mut App) + 'static,
    on_down: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let id: SharedString = id_prefix.into();
    let border = if enabled {
        s.input_border
    } else {
        s.menu_border
    };
    let arrow = if enabled {
        hsla(SPINNER_ARROW_ENABLED)
    } else {
        hsla(SPINNER_ARROW_DISABLED)
    };
    let input_el = Input::new(input)
        .cleanable(false)
        .focus_bordered(false)
        .disabled(!enabled)
        .border_0()
        .w(px(width - 28.))
        .bg(Hsla::transparent_black())
        .text_color(if enabled { s.text } else { s.text_disabled })
        .text_size(px(TEXT_SIZE))
        .text_align(TextAlign::Right);
    let input_el = crate::api::kit::Styled::h(input_el, px(26.));
    let up_id = SharedString::from(format!("{id}-up"));
    let down_id = SharedString::from(format!("{id}-down"));
    div()
        .id(id)
        .test_support()
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(width))
        .h(px(CONTROL_HEIGHT))
        .flex()
        .items_center()
        .rounded(px(4.))
        .border_1()
        .border_color(border)
        .child(input_el)
        .child(div().w(px(1.)).h(px(26.)).flex_none().bg(border))
        .child(
            div()
                .w(px(27.))
                .h(px(26.))
                .flex_none()
                .flex()
                .flex_col()
                .child(
                    div()
                        .id(up_id)
                        .aria_label("增加")
                        .test_support()
                        .h(px(13.))
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(enabled, |this| {
                            this.cursor_pointer()
                                .on_click(move |_: &ClickEvent, window, cx| on_up(window, cx))
                        })
                        .child(
                            div()
                                .mt(px(6.))
                                .child(controls::spinner_triangle(true, arrow)),
                        ),
                )
                .child(
                    div()
                        .id(down_id)
                        .aria_label("减少")
                        .test_support()
                        .h(px(13.))
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(enabled, |this| {
                            this.cursor_pointer()
                                .on_click(move |_: &ClickEvent, window, cx| on_down(window, cx))
                        })
                        .child(
                            div()
                                .mb(px(4.))
                                .child(controls::spinner_triangle(false, arrow)),
                        ),
                ),
        )
        .into_any_element()
}

/// 输入框容器：绝对定位在 (x,y,w,h)，外层 id/test_support，内部 `Input` 不另加 id。
#[allow(clippy::too_many_arguments)]
pub fn input_box(
    id: impl Into<SharedString>,
    input: &Entity<InputState>,
    aria: &'static str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    enabled: bool,
    s: &Settings,
) -> AnyElement {
    let element = Input::new(input)
        .aria_label(aria)
        .cleanable(false)
        .focus_bordered(false)
        .disabled(!enabled)
        .w_full()
        .h(px(h))
        .px(px(8.))
        .rounded(px(4.))
        .bg(s.input_bg)
        .border_color(if enabled {
            s.input_border
        } else {
            s.menu_border
        })
        .text_color(if enabled { s.text } else { s.text_disabled })
        .text_size(px(TEXT_SIZE));
    // 单行输入框的固有 `h` 只作用于多行内部高度，外层高度需经 Styled::h 指定。
    let element = crate::api::kit::Styled::h(element, px(h));
    div()
        .id(id.into())
        .test_support()
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(w))
        .h(px(h))
        .child(element)
        .into_any_element()
}

/// 描边按钮：绝对定位在 (x,y)，内部沿用 `controls::outline_button` 的 28px 高/宽/交互。
#[allow(clippy::too_many_arguments)]
pub fn outline_button_at(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    x: f32,
    y: f32,
    width: f32,
    enabled: bool,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(width))
        .h(px(CONTROL_HEIGHT))
        .child(controls::outline_button(
            id, label, width, enabled, s, on_click,
        ))
        .into_any_element()
}

/// 图标按钮：绝对定位 (x,y,w,h)，图标居中；禁用态用 `#5A5A5A` 且不响应交互。
#[allow(clippy::too_many_arguments)]
pub fn icon_button(
    id: impl Into<SharedString>,
    aria: &'static str,
    svg: &'static [u8],
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    icon_size: f32,
    enabled: bool,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id.into())
        .aria_label(aria)
        .test_support()
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(w))
        .h(px(h))
        .rounded(px(3.))
        .flex()
        .items_center()
        .justify_center()
        .when(enabled, |this| {
            this.cursor_pointer()
                .hover(|style| style.bg(s.row_hover_bg))
                .on_click(on_click)
        })
        .child(
            Icon::default()
                .data(svg)
                .size(px(icon_size))
                .text_color(if enabled {
                    s.icon
                } else {
                    hsla(TOOLBAR_ICON_DISABLED)
                }),
        )
        .into_any_element()
}

/// 弹出菜单项数据：`id` 作为元素测试 id，`label` 显示文本，`selected` 高亮底色。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuItem {
    pub id: String,
    pub label: String,
    pub selected: bool,
}

/// 透明弹层遮罩：覆盖 (0,0,width,height)，拦截点击并回调关闭。
pub fn popup_backdrop(
    id: impl Into<SharedString>,
    width: f32,
    height: f32,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id.into())
        .test_support()
        .absolute()
        .left(px(0.))
        .top(px(0.))
        .w(px(width))
        .h(px(height))
        .occlude()
        .on_click(on_click)
        .into_any_element()
}

/// 弹出菜单面板：绝对定位在 (x,y)，圆角 4、1px `s.menu_border`、`s.menu_bg`、内边距 4。
/// 每项高 24、左右内边距 8；选中项 `s.row_selected_bg`，未选中项 hover `s.row_hover_bg`。
pub fn popup_menu<F>(
    id: impl Into<SharedString>,
    items: Vec<MenuItem>,
    x: f32,
    y: f32,
    width: f32,
    s: &Settings,
    on_pick: F,
) -> AnyElement
where
    F: Fn(usize, &mut Window, &mut App) + 'static,
{
    let on_pick = Rc::new(on_pick);
    let mut children = Vec::with_capacity(items.len());
    for (index, item) in items.into_iter().enumerate() {
        let MenuItem {
            id: item_id,
            label,
            selected,
        } = item;
        let on_pick = Rc::clone(&on_pick);
        children.push(
            div()
                .id(SharedString::from(item_id))
                .test_support()
                .h(px(ROW_HEIGHT))
                .w_full()
                .flex_none()
                .px(px(8.))
                .flex()
                .items_center()
                .rounded(px(2.))
                .text_size(px(TEXT_SIZE))
                .line_height(px(TEXT_LINE_HEIGHT))
                .text_color(s.text)
                .aria_label(label.clone())
                .whitespace_nowrap()
                .when(selected, |this| this.bg(s.row_selected_bg))
                .when(!selected, |this| {
                    this.hover(|style| style.bg(s.row_hover_bg))
                })
                .cursor_pointer()
                .on_click(move |_: &ClickEvent, window, cx| {
                    on_pick(index, window, cx);
                })
                .child(label)
                .into_any_element(),
        );
    }
    controls::choice_popup(
        div()
            .id(id.into())
            .test_support()
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(width))
            .rounded(px(4.))
            .border_1()
            .border_color(s.menu_border)
            .bg(s.menu_bg)
            .p(px(4.))
            .flex()
            .flex_col()
            .occlude()
            .children(children),
    )
}

/// 空状态文本在列表槽位内上 1/3 处的纵坐标（槽高减 16 后三等分向上取整偏移）。
pub fn empty_state_top(slot_y: f32, slot_height: f32) -> f32 {
    slot_y + ((slot_height - 16.0) / 3.0).round()
}

/// 列表空状态文本：位于槽位水平居中、上 1/3 处，13px/16 行高，`s.text_secondary`。
pub fn empty_state_at(
    id: impl Into<SharedString>,
    text: impl Into<SharedString>,
    x: f32,
    slot_y: f32,
    width: f32,
    slot_height: f32,
    s: &Settings,
) -> AnyElement {
    let text: SharedString = text.into();
    div()
        .id(id.into())
        .test_support()
        .absolute()
        .left(px(x))
        .top(px(empty_state_top(slot_y, slot_height)))
        .w(px(width))
        .h(px(TEXT_LINE_HEIGHT))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(TEXT_SIZE))
        .line_height(px(TEXT_LINE_HEIGHT))
        .text_color(s.text_secondary)
        .aria_label(text.clone())
        .whitespace_nowrap()
        .child(text)
        .into_any_element()
}

/// 工具栏容器：绝对定位在 (x,y,w,h)，底边 1px `s.border`；children 原样渲染（页面以
/// 相对本容器的绝对坐标放置按钮）。`absolute` 本身即为绝对子元素的包含块。
pub fn toolbar(
    id: impl Into<SharedString>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    s: &Settings,
    children: Vec<AnyElement>,
) -> AnyElement {
    div()
        .id(id.into())
        .test_support()
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(w))
        .h(px(h))
        .border_b_1()
        .border_color(s.border)
        .children(children)
        .into_any_element()
}

/// 列表行：绝对定位在 (x,y,w,h)，flex 垂直居中；选中 `s.row_selected_bg`，
/// 启用且未选中时 hover `s.row_hover_bg` 并响应点击；occlude 以接收行点击。
#[allow(clippy::too_many_arguments)]
pub fn list_row(
    id: impl Into<SharedString>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    selected: bool,
    enabled: bool,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    children: Vec<AnyElement>,
) -> AnyElement {
    div()
        .id(id.into())
        .test_support()
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(w))
        .h(px(h))
        .occlude()
        .flex()
        .items_center()
        .when(selected, |this| this.bg(s.row_selected_bg))
        .when(enabled && !selected, |this| {
            this.hover(|style| style.bg(s.row_hover_bg))
        })
        .when(enabled, |this| this.cursor_pointer().on_click(on_click))
        .children(children)
        .into_any_element()
}

/// Scroll an absolutely positioned list without changing its row offsets.
pub(super) fn scroll_rows(
    id: impl Into<SharedString>,
    top: f32,
    row_height: f32,
    rows: Vec<AnyElement>,
) -> AnyElement {
    div()
        .id(id.into())
        .test_support()
        .absolute()
        .left_0()
        .right_0()
        .top(px(top))
        .bottom_0()
        .overflow_y_scroll()
        .child(
            div()
                .relative()
                .w_full()
                .h(px(row_height * rows.len() as f32))
                .children(rows),
        )
        .into_any_element()
}

/// 表格容器：绝对定位，1px `s.border`（Islands Dark `gray-30` = `#26282C`）、
/// `s.content_bg`、裁剪溢出并作为子元素的绝对定位包含块。
pub fn table_box(
    id: impl Into<SharedString>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    s: &Settings,
    children: Vec<AnyElement>,
) -> AnyElement {
    div()
        .id(id.into())
        .test_support()
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(w))
        .h(px(h))
        .border_1()
        .border_color(s.border)
        .bg(s.content_bg)
        .overflow_hidden()
        .children(children)
        .into_any_element()
}

/// 表头容器：绝对定位，底边 1px `s.border`，flex 垂直居中；children 原样渲染。
pub fn table_header(
    id: impl Into<SharedString>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    s: &Settings,
    children: Vec<AnyElement>,
) -> AnyElement {
    div()
        .id(id.into())
        .test_support()
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(w))
        .h(px(h))
        .border_b_1()
        .border_color(s.border)
        .flex()
        .items_center()
        .children(children)
        .into_any_element()
}

/// 主从布局容器：绝对定位在 (x,y,w,h)，左栏宽 `left_width`、右栏吃剩余宽度。
#[allow(clippy::too_many_arguments)]
pub fn master_details(
    id: impl Into<SharedString>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    left_width: f32,
    left: AnyElement,
    right: AnyElement,
) -> AnyElement {
    div()
        .id(id.into())
        .test_support()
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(w))
        .h(px(h))
        .child(
            div()
                .absolute()
                .left(px(0.))
                .top(px(0.))
                .w(px(left_width))
                .h(px(h))
                .child(left),
        )
        .child(
            div()
                .absolute()
                .left(px(left_width))
                .top(px(0.))
                .w(px(w - left_width))
                .h(px(h))
                .child(right),
        )
        .into_any_element()
}

/// 主操作按钮：28px 高、圆角 4、`s.accent` 填充 + `s.accent_foreground` 文字；禁用态
/// `control_disabled_bg`/`text_disabled`。供对话框默认/确认动作复用。
#[allow(clippy::too_many_arguments)]
pub fn primary_button_at(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    x: f32,
    y: f32,
    width: f32,
    enabled: bool,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let id: SharedString = id.into();
    let label: SharedString = label.into();
    div()
        .id(id)
        .aria_label(label.clone())
        .test_support()
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(width))
        .h(px(CONTROL_HEIGHT))
        .rounded(px(4.))
        .flex()
        .items_center()
        .justify_center()
        .bg(if enabled {
            s.accent
        } else {
            s.control_disabled_bg
        })
        .text_size(px(TEXT_SIZE))
        .line_height(px(TEXT_LINE_HEIGHT))
        .text_color(if enabled {
            s.accent_foreground
        } else {
            s.text_disabled
        })
        .whitespace_nowrap()
        .when(enabled, |this| {
            this.cursor_pointer()
                .hover(|style| style.bg(s.accent_hover))
                .on_click(on_click)
        })
        .child(label)
        .into_any_element()
}

/// 对话框按钮声明：`id` 为最终元素 id，`primary=true` 使用强调填充样式，否则描边样式。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DialogButtonSpec {
    pub id: String,
    pub label: String,
    pub enabled: bool,
    pub primary: bool,
}

impl DialogButtonSpec {
    pub fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        enabled: bool,
        primary: bool,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            enabled,
            primary,
        }
    }
}

/// 标准对话框底部动作条：右下角 `取消(76px) + 确定(125px)`（间距 8、右/下边距 16），
/// 可带左侧错误消息行。返回的 children 直接传给 [`dialog_shell`]（面板相对坐标）。
#[allow(clippy::too_many_arguments)]
pub fn dialog_footer(
    panel_width: f32,
    panel_height: f32,
    error: Option<&str>,
    ok: DialogButtonSpec,
    cancel: DialogButtonSpec,
    s: &Settings,
    on_ok: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_cancel: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Vec<AnyElement> {
    let mut children = Vec::new();
    if let Some(text) = error {
        children.push(
            div()
                .id(SharedString::from(format!("{}-error", ok.id)))
                .test_support()
                .aria_label(text.to_string())
                .absolute()
                .left(px(16.))
                .top(px((panel_height - 66.).max(0.)))
                .w(px((panel_width - 32.).max(0.)))
                .h(px(SMALL_LINE_HEIGHT))
                .text_size(px(SMALL_TEXT_SIZE))
                .line_height(px(SMALL_LINE_HEIGHT))
                .text_color(s.error)
                .whitespace_nowrap()
                .child(text.to_string())
                .into_any_element(),
        );
    }
    let y = panel_height - 16. - CONTROL_HEIGHT;
    let cancel_x = panel_width - 16. - 76.;
    let ok_x = cancel_x - 8. - 125.;
    let cancel_el = if cancel.primary {
        primary_button_at(
            cancel.id.clone(),
            cancel.label.clone(),
            cancel_x,
            y,
            76.,
            cancel.enabled,
            s,
            on_cancel,
        )
    } else {
        outline_button_at(
            cancel.id.clone(),
            cancel.label.clone(),
            cancel_x,
            y,
            76.,
            cancel.enabled,
            s,
            on_cancel,
        )
    };
    let ok_el = if ok.primary {
        primary_button_at(
            ok.id.clone(),
            ok.label.clone(),
            ok_x,
            y,
            125.,
            ok.enabled,
            s,
            on_ok,
        )
    } else {
        outline_button_at(
            ok.id.clone(),
            ok.label.clone(),
            ok_x,
            y,
            125.,
            ok.enabled,
            s,
            on_ok,
        )
    };
    children.push(ok_el);
    children.push(cancel_el);
    children
}

/// 模态对话框外壳：全页透明遮罩 + 绝对面板，面板内可带 (16,12) 标题；children 按面板
/// 相对坐标绝对定位。
#[allow(clippy::too_many_arguments)]
pub fn dialog_shell(
    layer_id: impl Into<SharedString>,
    panel_id: impl Into<SharedString>,
    page_w: f32,
    page_h: f32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    title: Option<&'static str>,
    s: &Settings,
    on_backdrop: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    children: Vec<AnyElement>,
) -> AnyElement {
    let layer_id: SharedString = layer_id.into();
    let backdrop_id = SharedString::from(format!("{layer_id}-backdrop"));
    let panel_id: SharedString = panel_id.into();

    let backdrop = div()
        .id(backdrop_id)
        .test_support()
        .absolute()
        .left(px(0.))
        .top(px(0.))
        .w(px(page_w))
        .h(px(page_h))
        .occlude()
        .on_click(on_backdrop)
        .into_any_element();

    let mut panel = div()
        .id(panel_id.clone())
        .test_support()
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(w))
        .h(px(h))
        .rounded(px(4.))
        .border_1()
        .border_color(s.menu_border)
        .bg(s.menu_bg)
        .occlude();
    if let Some(title_text) = title {
        panel = panel.child(label_box(
            SharedString::from(format!("{panel_id}-title")),
            title_text,
            16.0,
            12.0,
            (w - 32.0).max(0.0),
            TEXT_LINE_HEIGHT,
            s,
            s.text,
            TEXT_SIZE,
        ));
    }
    let panel = panel.children(children).into_any_element();

    div()
        .id(layer_id)
        .test_support()
        .absolute()
        .left(px(0.))
        .top(px(0.))
        .w(px(page_w))
        .h(px(page_h))
        .child(backdrop)
        .child(panel)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_state_rule_and_color_helper() {
        // 上 1/3 槽位规则：path-variables 等既有页面实测 body y51 h427 → empty top 188。
        assert_eq!(empty_state_top(51., 427.), 188.);
        assert_eq!(empty_state_top(0., 16.), 0.);
        let rgba = Rgba::from(hsla(0x191A1C));
        assert_eq!(
            [
                (rgba.r * 255.0).round() as u32,
                (rgba.g * 255.0).round() as u32,
                (rgba.b * 255.0).round() as u32,
                (rgba.a * 255.0).round() as u32,
            ],
            [0x19, 0x1A, 0x1C, 0xFF]
        );
    }
}
