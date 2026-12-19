//! 通用设置表单积木（F-5）：卡片、字段行、段落与文本输入控件。

use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, FontWeight, IntoElement, ParentElement as _, Styled as _, div, px, relative,
};

use super::drafts::TextField;
use crate::design::Settings;

pub fn group_card(
    s: &Settings,
    title: &str,
    description: Option<&str>,
    rows: Vec<AnyElement>,
    footer: Option<&str>,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .w_full()
        .p_4()
        .rounded(px(8.))
        .bg(s.sidebar_bg)
        .border_1()
        .border_color(s.border)
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(s.text)
                        .child(title.to_string()),
                )
                .when_some(description, |this, text| {
                    this.child(
                        div()
                            .text_size(px(12.))
                            .line_height(relative(1.45))
                            .text_color(s.text_muted)
                            .child(text.to_string()),
                    )
                }),
        )
        .children(rows)
        .when_some(footer, |this, text| {
            this.child(
                div()
                    .text_size(px(12.))
                    .line_height(relative(1.45))
                    .text_color(s.text_muted)
                    .child(text.to_string()),
            )
        })
        .into_any_element()
}

pub fn field_row(
    s: &Settings,
    label: &str,
    description: Option<&str>,
    control: AnyElement,
) -> AnyElement {
    div()
        .flex()
        .w_full()
        .items_start()
        .justify_between()
        .gap_6()
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(s.text)
                        .child(label.to_string()),
                )
                .when_some(description, |this, text| {
                    this.child(
                        div()
                            .text_size(px(12.))
                            .line_height(relative(1.45))
                            .text_color(s.text_muted)
                            .child(text.to_string()),
                    )
                }),
        )
        .child(div().w(px(360.)).flex_none().child(control))
        .into_any_element()
}

pub fn input_control(field: &TextField, label: &str, s: &Settings) -> AnyElement {
    Input::new(&field.input)
        .aria_label(label.to_string())
        .focus_bordered(false)
        .w_full()
        .text_size(px(13.))
        .bg(s.input_bg)
        .border_color(s.input_border)
        .text_color(s.text)
        .rounded(px(6.))
        .into_any_element()
}

pub fn paragraph(s: &Settings, text: &str) -> AnyElement {
    div()
        .text_size(px(12.))
        .line_height(relative(1.55))
        .text_color(s.text_muted)
        .child(text.to_string())
        .into_any_element()
}
