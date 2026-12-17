//! 工具窗口拖拽：竖条图标/header 拖动，落到竖条或面板两半决定 anchor、主组/split 组与顺序。

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::dock::{DockArea, DockPlacement};
use gpui_kit::{
    AnyElement, App, Bounds, Context, Entity, Global, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Point, Render, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, px,
};

use crate::dock::layout;
use crate::dock::tool_windows;
use crate::plugin::PanelName;

/// 拖拽载荷：被拖动的工具窗口名。
#[derive(Clone, Copy)]
pub struct ToolWindowDrag {
    pub name: PanelName,
}

/// 一次拖拽的落点：目标边、主组/split 组与组内插入顺序（0..=组内数量）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DropTarget {
    pub anchor: DockPlacement,
    pub is_split: bool,
    pub order: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Feedback {
    target: DropTarget,
    position: Point<Pixels>,
}

#[derive(Default)]
struct DragFeedback(Option<Feedback>);

impl Global for DragFeedback {}

pub fn feedback(cx: &App) -> Option<(DropTarget, Point<Pixels>)> {
    cx.try_global::<DragFeedback>()
        .and_then(|state| state.0)
        .map(|feedback| (feedback.target, feedback.position))
}

pub fn set_feedback(target: DropTarget, position: Point<Pixels>, cx: &mut App) {
    let next = Feedback { target, position };
    if cx
        .try_global::<DragFeedback>()
        .and_then(|state| state.0)
        .is_some_and(|current| current == next)
    {
        return;
    }
    cx.set_global(DragFeedback(Some(next)));
    cx.refresh_windows();
}

pub fn clear_feedback(cx: &mut App) {
    let had = cx
        .try_global::<DragFeedback>()
        .is_some_and(|state| state.0.is_some());
    if had {
        cx.set_global(DragFeedback(None));
        cx.refresh_windows();
    }
}

/// 所有 `on_drag_move` 监听器都会收到每次拖拽移动（不只指针下的那个元素），
/// 所以落到无效区域（编辑区/标题栏）时必须按位置清掉上一帧残留的目标高亮。
pub fn clear_stale_feedback(cx: &mut App, position: Point<Pixels>) {
    let stale = cx
        .try_global::<DragFeedback>()
        .and_then(|state| state.0)
        .is_some_and(|feedback| feedback.position != position);
    if stale {
        cx.set_global(DragFeedback(None));
        cx.refresh_windows();
    }
}

pub fn drop_label(target: DropTarget) -> &'static str {
    match (target.anchor, target.is_split) {
        (DockPlacement::Left, false) => "移动到 左上方",
        (DockPlacement::Left, true) => "移动到 左下方",
        (DockPlacement::Right, false) => "移动到 右上方",
        (DockPlacement::Right, true) => "移动到 右下方",
        (DockPlacement::Bottom, false) => "移动到 底部左侧",
        (DockPlacement::Bottom, true) => "移动到 底部右侧",
        (DockPlacement::Center, _) => "移动到 编辑区",
    }
}

/// 落在竖条上：沿竖条方向两半决定主组 / split 组，按行高估算插入顺序。
pub fn rail_drop_target(
    cx: &App,
    anchor: DockPlacement,
    bounds: Bounds<Pixels>,
    position: Point<Pixels>,
) -> DropTarget {
    let mid = bounds.origin.y + bounds.size.height / 2.0;
    let is_split = position.y >= mid;
    let group = tool_windows::group_entries(cx, anchor, is_split);
    let cell = crate::theme::stripe(cx).cell_height;
    let rel_y = (position.y - bounds.origin.y).max(px(0.));
    let slot = if cell > px(0.) {
        (f32::from(rel_y) / f32::from(cell)).floor() as usize
    } else {
        0
    };
    DropTarget {
        anchor,
        is_split,
        order: slot.min(group.len()) as u32,
    }
}

/// 落在工具窗面板上：按 CLion `ToolWindowDropArea` 的两半判定主组 / split 组。
pub fn pane_drop_target(
    cx: &App,
    anchor: DockPlacement,
    bounds: Bounds<Pixels>,
    position: Point<Pixels>,
) -> DropTarget {
    let is_split = if anchor == DockPlacement::Bottom {
        position.x >= bounds.origin.x + bounds.size.width / 2.0
    } else {
        position.y >= bounds.origin.y + bounds.size.height / 2.0
    };
    let order = tool_windows::group_entries(cx, anchor, is_split).len() as u32;
    DropTarget {
        anchor,
        is_split,
        order,
    }
}

/// 底部主组/split 组在竖条上各有固定分区（左竖条底部 = 主组，右竖条底部 = split 组），
/// 落在这些分区时不再按上下两半决定 split，顺序仍按格子高度估算。
fn fixed_rail_drop_target(
    cx: &App,
    anchor: DockPlacement,
    is_split: bool,
    bounds: Bounds<Pixels>,
    position: Point<Pixels>,
) -> DropTarget {
    let group = tool_windows::group_entries(cx, anchor, is_split);
    let cell = crate::theme::stripe(cx).cell_height;
    let rel_y = (position.y - bounds.origin.y).max(px(0.));
    let slot = if cell > px(0.) {
        (f32::from(rel_y) / f32::from(cell)).floor() as usize
    } else {
        0
    };
    DropTarget {
        anchor,
        is_split,
        order: slot.min(group.len()) as u32,
    }
}

/// 竖条拖拽移动：只有指针真的在该竖条范围内才更新落点，避免拖拽源所在竖条
/// 在指针离开后仍把目标覆盖回自己。`fixed_split` 为 `Some` 时该分区只接受固定组。
pub fn update_rail_section_feedback(
    cx: &mut App,
    anchor: DockPlacement,
    fixed_split: Option<bool>,
    bounds: Bounds<Pixels>,
    position: Point<Pixels>,
) -> Option<DropTarget> {
    if !bounds.contains(&position) {
        return None;
    }
    let target = match fixed_split {
        Some(is_split) => fixed_rail_drop_target(cx, anchor, is_split, bounds, position),
        None => rail_drop_target(cx, anchor, bounds, position),
    };
    set_feedback(target, position, cx);
    Some(target)
}

/// 面板拖拽移动：只有指针真的落在该面板上才更新落点。
pub fn update_pane_feedback(
    cx: &mut App,
    anchor: DockPlacement,
    bounds: Bounds<Pixels>,
    position: Point<Pixels>,
) -> Option<DropTarget> {
    if !bounds.contains(&position) {
        return None;
    }
    let target = pane_drop_target(cx, anchor, bounds, position);
    set_feedback(target, position, cx);
    Some(target)
}

pub fn commit_move(
    area: &Entity<DockArea>,
    name: PanelName,
    target: DropTarget,
    window: &mut Window,
    cx: &mut App,
) {
    clear_feedback(cx);
    if target.anchor == DockPlacement::Center {
        return;
    }
    if crate::debug_log::enabled() {
        let focused = window
            .focused(cx)
            .map(|handle| format!("{handle:?} rendered={}", handle.is_rendered(window)));
        crate::debug_log!(
            "commit move name={} target={:?} focused={focused:?}",
            name.0,
            target
        );
    }
    let changed =
        tool_windows::move_tool_window(name, target.anchor, target.order, target.is_split, cx);
    if !changed {
        return;
    }
    area.update(cx, |area, cx| {
        layout::rebuild(area, window, cx);
    });
    crate::action::state::bump(cx);
    cx.refresh_windows();
}

/// 拖动时跟着光标的小牌子。
pub struct ToolWindowDragPreview {
    title: SharedString,
}

impl ToolWindowDragPreview {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
        }
    }
}

impl Render for ToolWindowDragPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = crate::theme::header(cx);
        div()
            .px(px(6.))
            .h(px(26.))
            .flex()
            .items_center()
            .rounded(px(6.))
            .bg(tokens.panel_background)
            .border_1()
            .border_color(tokens.tab_selected_border)
            .text_size(tokens.font_size)
            .text_color(tokens.foreground)
            .child(self.title.clone())
    }
}

/// 光标旁的“移动到 …”提示。
pub fn tooltip(cx: &App) -> Option<AnyElement> {
    let (target, position) = feedback(cx)?;
    let settings = crate::theme::settings(cx);
    Some(
        div()
            .id("tool-window-drop-tooltip")
            .aria_label(drop_label(target))
            .test_support()
            .absolute()
            .left(position.x + px(12.))
            .top(position.y + px(16.))
            .px(px(6.))
            .py(px(2.))
            .rounded(px(4.))
            .bg(settings.menu_bg)
            .border_1()
            .border_color(settings.menu_border)
            .text_size(px(12.))
            .text_color(settings.text)
            .child(drop_label(target))
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests;
