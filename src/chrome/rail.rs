//! 边缘竖条：CLion 的工具窗口按钮条（主题里叫 stripe）。
//!
//! gpui-kit 没有这个部件——`Sidebar` 是"整条侧栏收成图标宽"的应用导航，而 CLion 的竖条
//! 永远在，收起的是它旁边那块工具窗口，归 `DockArea` 管（PLAN §2.2）。尺寸与配色全部取自
//! `theme::stripe`，点击一律发 [`FocusToolWindow`]，与快捷键共用同一个处理函数。
//! 格子内容读**注册表** `plugin::Registry::rail`，不是"当前打开了哪些面板"——CLion 下组摆了 7 枚
//! 按钮，底下同时打开的工具窗口并没有 7 块。
//!
//! 竖条**只有左右两条**，不是一条独立横条：底部工具窗口主组的按钮排在左竖条末端，
//! split 组（底部右半区）的按钮排在右竖条末端。依据是 platform 源码
//! `ToolWindowPaneNewButtonManager.getStripeFor`
//! （`BOTTOM -> if (isSplit) right else left`）。

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::Icon;
use gpui_kit::component::Selectable as _;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants as _};
use gpui_kit::component::dock::{DockArea, DockPlacement};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, ClickEvent, Div, ElementId, Entity, Hsla, InteractiveElement as _,
    IntoElement, ParentElement as _, ReadGlobal as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use crate::dock::dnd::{self, ToolWindowDrag, ToolWindowDragPreview};
use crate::dock::{FocusToolWindow, locator, tool_windows};
use crate::plugin::{PanelName, Registry};
use crate::theme::{self, Stripe};

mod drop;
use drop::{drop_placeholder_cell, separator, with_drop_preview};

/// 左竖条：上组是左侧工具窗口（主组 + split 上下），下组是底部工具窗口主组。
pub fn left_rail(area: &Entity<DockArea>, window: &Window, cx: &App) -> impl IntoElement {
    column(
        area,
        DockPlacement::Left,
        Some((DockPlacement::Bottom, false)),
        window,
        cx,
    )
}

/// 右竖条：上组是右侧工具窗口（主组 + split 上下），下组是底部工具窗口 split 组。
pub fn right_rail(area: &Entity<DockArea>, window: &Window, cx: &App) -> impl IntoElement {
    column(
        area,
        DockPlacement::Right,
        Some((DockPlacement::Bottom, true)),
        window,
        cx,
    )
}

/// 竖条盒自己的元素 id。渲染路径用不上，是给测试量盒宽留的落点
/// （见 `the_rail_box_is_exactly_the_stripe_width`）。
const RAIL_LEFT_ID: &str = "keyide-rail-left";
const RAIL_RIGHT_ID: &str = "keyide-rail-right";

fn column(
    area: &Entity<DockArea>,
    top: DockPlacement,
    bottom: Option<(DockPlacement, bool)>,
    window: &Window,
    cx: &App,
) -> impl IntoElement {
    let rail = theme::stripe(cx);
    let state = area.read(cx);
    let strip = div().h_full().flex().flex_col();
    let handle = crate::workspace_runtime::handle_for_window(window, cx);

    let top_section = section(
        area,
        top,
        None,
        slots_in(handle.as_ref(), cx, top),
        rail,
        state,
        window,
        cx,
    )
    .flex_1();
    let strip = match bottom {
        Some((bottom, fixed_split)) => strip.child(top_section).child(section(
            area,
            bottom,
            Some(fixed_split),
            slots_in_group(handle.as_ref(), cx, bottom, fixed_split),
            rail,
            state,
            window,
            cx,
        )),
        None => strip.child(top_section),
    };
    strip
        .id(match top {
            DockPlacement::Left => RAIL_LEFT_ID,
            DockPlacement::Right => RAIL_RIGHT_ID,
            DockPlacement::Bottom | DockPlacement::Center => RAIL_LEFT_ID,
        })
        .test_support()
}

/// 竖条上一格画什么：按钮格子、分隔线格子，或拖拽时插入的图标落点占位格。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    Panel(PanelName),
    Separator,
    DropPlaceholder,
}

/// 一条竖条的格子序列 = 注册表按 `order` 排好的顺序 + 分隔线按 `split` 插进去。
///
/// 分隔线在平台侧是**占一格高度的组件**，不是叠在按钮上画一线：`StripeButtonSeparator`
/// 的首选尺寸就是 32×11，它后面的格子整体下移（PLAN §2.5 第 6 档）。所以这里把它排进序列，
/// 而不是在画按钮时顺手画一笔——那样算不出真实的累计偏移。
fn slots_from(entries: impl IntoIterator<Item = (PanelName, bool)>) -> Vec<Slot> {
    let mut out = Vec::new();
    let mut split_started = false;
    for (name, is_split) in entries {
        if is_split && !split_started {
            out.push(Slot::Separator);
            split_started = true;
        }
        out.push(Slot::Panel(name));
    }
    out
}

#[cfg(test)]
fn slots(registry: &Registry, anchor: DockPlacement) -> Vec<Slot> {
    let mut entries: Vec<_> = registry
        .rail(anchor)
        .into_iter()
        .map(|contribution| (contribution.name, contribution.split))
        .collect();
    entries.sort_by_key(|(name, is_split)| {
        (
            *is_split,
            registry.find(*name).map_or(u32::MAX, |c| c.order),
        )
    });
    slots_from(entries)
}

fn slots_in(
    handle: Option<&crate::workspace_runtime::WorkspaceHandle>,
    cx: &App,
    anchor: DockPlacement,
) -> Vec<Slot> {
    let entries = match handle {
        Some(handle) => tool_windows::rail_slots_for(handle, cx, anchor),
        None => tool_windows::rail_slots(cx, anchor),
    };
    slots_from(entries)
}

fn slots_in_group(
    handle: Option<&crate::workspace_runtime::WorkspaceHandle>,
    cx: &App,
    anchor: DockPlacement,
    is_split: bool,
) -> Vec<Slot> {
    let entries = match handle {
        Some(handle) => tool_windows::rail_slots_for(handle, cx, anchor),
        None => tool_windows::rail_slots(cx, anchor),
    };
    slots_in_group_from(entries, is_split)
}

fn slots_in_group_from(
    entries: impl IntoIterator<Item = (PanelName, bool)>,
    is_split: bool,
) -> Vec<Slot> {
    entries
        .into_iter()
        .filter(|(_, split)| *split == is_split)
        .map(|(name, _)| Slot::Panel(name))
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn section(
    area: &Entity<DockArea>,
    anchor: DockPlacement,
    fixed_split: Option<bool>,
    slots: Vec<Slot>,
    rail: &Stripe,
    state: &DockArea,
    window: &Window,
    cx: &App,
) -> gpui_kit::Stateful<Div> {
    let matches_target = move |target: dnd::DropTarget| {
        target.anchor == anchor && fixed_split.is_none_or(|fixed| target.is_split == fixed)
    };
    let active_target = dnd::feedback(cx)
        .map(|(target, _)| target)
        .filter(|target| matches_target(*target));
    let slots = match active_target {
        Some(target) => with_drop_preview(slots, target, fixed_split),
        None => slots,
    };
    let drag = theme::drag(cx);
    let section_ix = anchor as usize * 2 + usize::from(fixed_split == Some(true));
    let mut section = div()
        .id(("rail-section", section_ix))
        .relative()
        .flex()
        .flex_col();
    for slot in slots {
        match slot {
            Slot::Separator => {
                section = section.child(separator(rail, active_target.is_some(), drag))
            }
            Slot::DropPlaceholder => {
                section = section.child(drop_placeholder_cell(rail, drag, fixed_split.is_none()));
            }
            Slot::Panel(name) => {
                if let Some(cell) = cell(name, rail, state, window, cx) {
                    section = section.child(cell);
                }
            }
        }
    }
    let drop_area = area.clone();
    section
        .on_drag_move::<ToolWindowDrag>(move |drag, window, cx| {
            let handle = crate::workspace_runtime::handle_for_window(window, cx);
            dnd::update_rail_section_feedback_for(
                handle.as_ref(),
                cx,
                anchor,
                fixed_split,
                drag.bounds,
                drag.event.position,
            );
        })
        .on_drop::<ToolWindowDrag>(move |drag, window, cx| {
            let target = dnd::feedback(cx)
                .map(|(target, _)| target)
                .filter(|target| matches_target(*target))
                .unwrap_or_else(|| {
                    let is_split = fixed_split.unwrap_or(false);
                    let order = if fixed_split.is_some() {
                        let handle = crate::workspace_runtime::handle_for_window(window, cx);
                        let count = match handle.as_ref() {
                            Some(handle) => {
                                tool_windows::group_entries_for(handle, cx, anchor, is_split).len()
                            }
                            None => tool_windows::group_entries(cx, anchor, is_split).len(),
                        };
                        count as u32
                    } else {
                        0
                    };
                    dnd::DropTarget {
                        anchor,
                        is_split,
                        order,
                    }
                });
            dnd::commit_move(&drop_area, drag.name, target, window, cx);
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
    name: PanelName,
    rail: &Stripe,
    area: &DockArea,
    window: &Window,
    cx: &App,
) -> Option<impl IntoElement> {
    let contribution = Registry::global(cx).find(name)?;
    // 图标是 CLion 安装包里逐字节提出的 SVG（出处见各插件单元的 `icon` 字段）。GPUI 只取
    // alpha 掩模再按 text_color 单色染——竖条字形正好是单色资产，染色即原效果；
    // 前景色仍走按钮的 foreground/text_color，selected 与 hover 不变。
    let icon = Icon::default().data(contribution.icon?);
    let handle = crate::workspace_runtime::handle_for_window(window, cx);
    let shown = locator::is_shown_for(area, name, handle.as_ref(), cx);
    let focused = shown && locator::is_focused(area, name, window, cx);
    let group = SharedString::from(format!("rail-{}", name.0));
    let fg = if shown { rail.icon_selected } else { rail.icon };
    let block_bg = if focused {
        rail.focused_bg
    } else if shown {
        rail.highlight
    } else {
        Hsla::transparent_black()
    };
    // 块在 41 宽的格里是左 5 右 6，不是左右均分，所以右边距从令牌算而不能照抄内缩。
    let inset = rail.highlight_inset;
    let block = rail.highlight_size;
    let pad_right = px(f32::from(rail.width) - f32::from(inset) - f32::from(block));
    let pad_bottom = px(f32::from(rail.cell_height) - f32::from(inset) - f32::from(block));

    let drag = ToolWindowDrag { name };
    Some(
        div()
            .id(("rail-cell", name.0.as_ptr() as usize))
            .relative()
            .w(rail.width)
            .h(rail.cell_height)
            .group(group.clone())
            .on_drag(drag, move |_, offset, _, cx| {
                dnd::clear_feedback(cx);
                dnd::set_drag_offset(cx, offset);
                cx.new(|_| ToolWindowDragPreview::new(name))
            })
            .child(
                div()
                    .absolute()
                    .top(inset)
                    .left(inset)
                    .w(block)
                    .h(block)
                    .rounded(rail.highlight_radius)
                    .bg(block_bg)
                    .when(!shown, |this| {
                        this.group_hover(&group, |this| this.bg(rail.highlight_hover))
                    }),
            )
            .child(
                Button::new(ElementId::Name(SharedString::from(name.0)))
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
                    .tooltip(contribution.title)
                    .selected(shown)
                    .text_color(fg)
                    .on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                        if crate::debug_log::enabled() {
                            let focused = window.focused(cx).map(|handle| {
                                format!("{handle:?} rendered={}", handle.is_rendered(window))
                            });
                            crate::debug_log!("rail click name={} focused={focused:?}", name.0);
                        }
                        window.dispatch_action(Box::new(FocusToolWindow(name)), cx);
                    }),
            ),
    )
}

#[cfg(test)]
mod tests;
