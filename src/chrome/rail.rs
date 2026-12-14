//! 边缘竖条：CLion 的工具窗口按钮条（主题里叫 stripe）。
//!
//! gpui-kit 没有这个部件——`Sidebar` 是"整条侧栏收成图标宽"的应用导航，而 CLion 的竖条
//! 永远在，收起的是它旁边那块工具窗口，归 `DockArea` 管（PLAN §2.2）。尺寸与配色全部取自
//! `theme::stripe`，点击一律发 [`FocusToolWindow`]，与快捷键共用同一个处理函数。
//!
//! 竖条**只有左右两条**：底部工具窗口的按钮排在左竖条末端，不是一条独立横条。依据是
//! platform 源码 `ToolWindowPaneNewButtonManager.getStripeFor`
//! （`BOTTOM -> if (isSplit) right else left`），并用 2026-12-14 的 CLion 截图实测复核：
//! 左竖条 y768..1047 有 7 个按钮、间距 40，而底部工具窗口左侧没有横条。

use gpui_kit::component::Selectable as _;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants as _};
use gpui_kit::component::dock::{DockArea, DockPlacement};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, ClickEvent, Div, ElementId, Entity, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, Styled as _, Window, div, px,
};

use crate::dock::{FocusToolWindow, layout, locator, panels::PanelKind};
use crate::theme;

/// 左竖条：上组是左侧工具窗口，下组是底部工具窗口。`window_active` = 窗口有没有焦点。
pub fn left_rail(area: &Entity<DockArea>, window_active: bool, cx: &App) -> impl IntoElement {
    column(
        area,
        DockPlacement::Left,
        Some(DockPlacement::Bottom),
        window_active,
        cx,
    )
}

/// 右竖条：只有右侧工具窗口，全部顶对齐。
pub fn right_rail(area: &Entity<DockArea>, window_active: bool, cx: &App) -> impl IntoElement {
    column(area, DockPlacement::Right, None, window_active, cx)
}

fn column(
    area: &Entity<DockArea>,
    top: DockPlacement,
    bottom: Option<DockPlacement>,
    window_active: bool,
    cx: &App,
) -> impl IntoElement {
    let rail = theme::stripe(cx, window_active);
    let state = area.read(cx);
    let strip = match top {
        DockPlacement::Left => div().flex().flex_col().border_r_1(),
        DockPlacement::Right => div().flex().flex_col().border_l_1(),
        // 中心区没有竖条，底部区归左竖条；走到这一支说明调用方把区域填错了。
        DockPlacement::Bottom | DockPlacement::Center => div().flex().flex_col(),
    }
    .bg(rail.background)
    .border_color(rail.separator);

    let strip = buttons(strip, layout::panels_of(top), state, window_active, cx);
    match bottom {
        // 中间那根弹簧把下组顶到竖条末端，CLion 的底部按钮贴着状态栏上沿排。
        Some(bottom) => buttons(
            strip.child(div().flex_1()),
            layout::panels_of(bottom),
            state,
            window_active,
            cx,
        ),
        None => strip,
    }
}

fn buttons(strip: Div, kinds: &[PanelKind], area: &DockArea, window_active: bool, cx: &App) -> Div {
    kinds.iter().fold(strip, |strip, kind| {
        match cell(*kind, area, window_active, cx) {
            Some(child) => strip.child(child),
            None => strip,
        }
    })
}

/// 一格竖条按钮：整格接受点击，高亮是格内一枚 30×30 的圆角块（PLAN §2.5 第 5 档）。
///
/// 拆成「块 + 透明按钮」两层是不得已：gpui-kit 把按钮的状态底色铺满整个按钮盒，改颜色改不出
/// 内缩的形状。块由这里画，点击、焦点、tooltip 仍然只有 `Button` 一份，不重复派发。
///
/// 用 `custom` 而不是 `ghost`：ghost 的 hover 底色写在**状态样式**里，调用点的 `.bg()` 只进
/// base 层，顶得住 selected（selected 状态末尾会 replay 调用方样式）顶不住 hover。
/// `custom` 变体的 normal/hover/pressed 三档底色默认全是透明，形状才轮得到我们说话。
///
/// 图标落点靠内缩 padding 对齐：内容盒就是那块 30×30，`Button` 把图标在内容盒居中，
/// 于是字形中心落在格内 (20, 20)，与 CLion 实测的 x10..29 一致。
fn cell(
    kind: PanelKind,
    area: &DockArea,
    window_active: bool,
    cx: &App,
) -> Option<impl IntoElement> {
    let rail = theme::stripe(cx, window_active);
    let icon = kind.icon()?;
    let shown = locator::is_shown(area, kind, cx);
    let group = SharedString::from(format!("rail-{}", kind.name()));
    let fg = if shown { rail.icon_selected } else { rail.icon };
    // 块在 41 宽的格里是左 5 右 6，不是左右均分，所以右边距从令牌算而不能照抄内缩。
    let inset = rail.highlight_inset;
    let block = rail.highlight_size;
    let pad_right = px(f32::from(rail.width) - f32::from(inset) - f32::from(block));
    let pad_bottom = px(f32::from(rail.cell_height) - f32::from(inset) - f32::from(block));

    Some(
        div()
            .relative()
            .w(rail.width)
            .h(rail.cell_height)
            .group(group.clone())
            .child(
                div()
                    .absolute()
                    .top(inset)
                    .left(inset)
                    .w(block)
                    .h(block)
                    .rounded(rail.highlight_radius)
                    .bg(if shown {
                        rail.highlight
                    } else {
                        Hsla::transparent_black()
                    })
                    .when(!shown, |this| {
                        this.group_hover(&group, |this| this.bg(rail.highlight_hover))
                    }),
            )
            .child(
                Button::new(ElementId::Name(SharedString::from(kind.name())))
                    .custom(
                        ButtonCustomVariant::new(cx)
                            .foreground(fg)
                            .hover_foreground(fg),
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .w(rail.width)
                    .h(rail.cell_height)
                    .pt(inset)
                    .pb(pad_bottom)
                    .pl(inset)
                    .pr(pad_right)
                    .with_size(theme::button_icon_token(rail.icon_size))
                    .icon(icon)
                    .tooltip(kind.title())
                    .selected(shown)
                    .text_color(fg)
                    .on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                        window.dispatch_action(Box::new(FocusToolWindow(kind)), cx);
                    }),
            ),
    )
}
