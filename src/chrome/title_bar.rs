//! 标题栏：应用名 + 当前工程名。窗口装饰，不参与布局。

use gpui_kit::component::TitleBar;
use gpui_kit::{FontWeight, IntoElement, ParentElement as _, SharedString, Styled as _, div};

pub fn title_bar(project: Option<&str>) -> impl IntoElement {
    TitleBar::new().child(
        div()
            .flex()
            .items_center()
            .gap_2()
            .text_sm()
            .child(div().font_weight(FontWeight::SEMIBOLD).child("keyide"))
            .child(div().child(SharedString::from(project.unwrap_or("未打开工程")))),
    )
}
