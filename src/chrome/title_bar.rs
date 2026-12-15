//! 标题栏：应用名 + 当前工程名 + 常驻菜单栏。窗口装饰，不参与布局。
//!
//! 高度必须在调用点给：gpui-kit 的 `TITLE_BAR_HEIGHT = px(34.)` 是 crate 常量，写死在
//! `TitleBar::render` 里，但同一处末尾调了 `refine_style`，所以这里 `.h()` 给的值盖得住它。

use gpui_kit::component::TitleBar;
use gpui_kit::component::menu::AppMenuBar;
use gpui_kit::{
    App, Entity, FontWeight, IntoElement, ParentElement as _, SharedString, Styled as _, div,
};

use crate::theme;

pub fn title_bar(
    project: Option<&str>,
    menu_bar: Entity<AppMenuBar>,
    cx: &App,
) -> impl IntoElement {
    TitleBar::new().h(theme::chrome(cx).title_bar_height).child(
        div()
            .flex()
            .items_center()
            .gap_2()
            .text_sm()
            .child(div().font_weight(FontWeight::SEMIBOLD).child("keyide"))
            .child(div().child(SharedString::from(project.unwrap_or("未打开工程"))))
            // 常驻菜单栏：CLion 合并态就是 12 个中文标题排在这条 43px 带里（spec §2 第 7 条）。
            // kit 自己管横排、左右键移动与悬停切换，这里只给位置。
            .child(div().flex_1().size_full().child(menu_bar)),
    )
}
