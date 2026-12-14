//! 标题栏：应用名 + 当前工程名。窗口装饰，不参与布局。
//!
//! 高度必须在调用点给：gpui-kit 的 `TITLE_BAR_HEIGHT = px(34.)` 是 crate 常量，写死在
//! `TitleBar::render` 里，但同一处末尾调了 `refine_style`，所以这里 `.h()` 给的值盖得住它。

use gpui_kit::component::TitleBar;
use gpui_kit::{App, FontWeight, IntoElement, ParentElement as _, SharedString, Styled as _, div};

use crate::theme;

pub fn title_bar(project: Option<&str>, window_active: bool, cx: &App) -> impl IntoElement {
    TitleBar::new()
        .h(theme::chrome(cx, window_active).title_bar_height)
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .text_sm()
                .child(div().font_weight(FontWeight::SEMIBOLD).child("keyide"))
                .child(div().child(SharedString::from(project.unwrap_or("未打开工程")))),
        )
}
