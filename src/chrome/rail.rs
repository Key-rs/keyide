//! 边缘竖条：CLion 的工具窗口按钮条（主题里叫 stripe）。
//!
//! gpui-kit 没有这个部件——`Sidebar` 是"整条侧栏收成图标宽"的应用导航，而 CLion 的竖条
//! 永远在，收起的是它旁边那块工具窗口，归 `DockArea` 管（PLAN §2.2）。尺寸与配色全部取自
//! `theme::rail`，点击一律发 [`FocusToolWindow`]，与快捷键共用同一个处理函数。
//!
//! 竖条**只有左右两条**：底部工具窗口的按钮排在左竖条末端，不是一条独立横条。依据是
//! platform 源码 `ToolWindowPaneNewButtonManager.getStripeFor`
//! （`BOTTOM -> if (isSplit) right else left`），并用 2026-12-14 的 CLion 截图实测复核：
//! 左竖条 y768..1047 有 7 个按钮、间距 40，而底部工具窗口左侧没有横条。

use gpui_kit::component::Selectable as _;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dock::{DockArea, DockPlacement};
use gpui_kit::{
    App, ClickEvent, Div, ElementId, Entity, IntoElement, ParentElement as _, SharedString,
    Styled as _, Window, div,
};

use crate::dock::{FocusToolWindow, layout, locator, panels::PanelKind};
use crate::theme::rail;

/// 左竖条：上组是左侧工具窗口，下组是底部工具窗口。
pub fn left_rail(area: &Entity<DockArea>, cx: &App) -> impl IntoElement {
    column(area, DockPlacement::Left, Some(DockPlacement::Bottom), cx)
}

/// 右竖条：只有右侧工具窗口，全部顶对齐。
pub fn right_rail(area: &Entity<DockArea>, cx: &App) -> impl IntoElement {
    column(area, DockPlacement::Right, None, cx)
}

fn column(
    area: &Entity<DockArea>,
    top: DockPlacement,
    bottom: Option<DockPlacement>,
    cx: &App,
) -> impl IntoElement {
    let state = area.read(cx);
    let strip = match top {
        DockPlacement::Left => div().flex().flex_col().border_r_1(),
        DockPlacement::Right => div().flex().flex_col().border_l_1(),
        // 中心区没有竖条，底部区归左竖条；走到这一支说明调用方把区域填错了。
        DockPlacement::Bottom | DockPlacement::Center => div().flex().flex_col(),
    }
    .bg(rail::BACKGROUND)
    .border_color(rail::SEPARATOR);

    let strip = buttons(strip, layout::panels_of(top), state, cx);
    match bottom {
        // 中间那根弹簧把下组顶到竖条末端，CLion 的底部按钮贴着状态栏上沿排。
        Some(bottom) => buttons(
            strip.child(div().flex_1()),
            layout::panels_of(bottom),
            state,
            cx,
        ),
        None => strip,
    }
}

fn buttons(strip: Div, kinds: &[PanelKind], area: &DockArea, cx: &App) -> Div {
    kinds
        .iter()
        .fold(strip, |strip, kind| match button(*kind, area, cx) {
            Some(child) => strip.child(child),
            None => strip,
        })
}

fn button(kind: PanelKind, area: &DockArea, cx: &App) -> Option<impl IntoElement> {
    let icon = kind.icon()?;
    let shown = locator::is_shown(area, kind, cx);
    Some(
        Button::new(ElementId::Name(SharedString::from(kind.name())))
            .ghost()
            .w(rail::WIDTH)
            .h(rail::CELL_HEIGHT)
            .with_size(rail::ICON_TOKEN)
            .icon(icon)
            .tooltip(kind.title())
            .selected(shown)
            .text_color(if shown {
                rail::ICON_SELECTED
            } else {
                rail::ICON
            })
            .on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                window.dispatch_action(Box::new(FocusToolWindow(kind)), cx);
            }),
    )
}
