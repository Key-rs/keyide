//! 工具窗口拖拽：竖条按图标槽位停靠，面板按分栏几何停靠。
//! 预览按 IntelliJ `ToolWindowDragHelper` / `AbstractDroppableStripe`：目标区域半透明填充、
//! 竖条 24×1 分隔线 + 30×30 虚线占位块、图标缩略图与落点提示。

use std::cell::RefCell;

use gpui_kit::component::dock::{DockArea, DockPlacement};
use gpui_kit::{App, Bounds, Entity, Global, Pixels, Point, Window, px};
use keyide_platform::ui::host::HostWindowId;

use crate::panels::PanelName;
use crate::tool_windows::dock::layout;
use crate::tool_windows::dock::layout_state as tool_windows;

mod geometry;
mod preview;
pub use geometry::{
    clear_group_bounds, clear_placement_bounds, record_group_bounds, target_bounds,
};
pub use preview::{ToolWindowDragPreview, drop_label, region_highlight, tooltip};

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
    unopened_bounds: Option<Bounds<Pixels>>,
}

#[derive(Default)]
struct DragFeedback(Option<Feedback>);

impl Global for DragFeedback {}

#[derive(Default)]
struct DragStart(RefCell<Point<Pixels>>);

impl Global for DragStart {}

pub fn feedback(cx: &App) -> Option<(DropTarget, Point<Pixels>)> {
    cx.try_global::<DragFeedback>()
        .and_then(|state| state.0)
        .map(|feedback| (feedback.target, feedback.position))
}

pub fn set_feedback(target: DropTarget, position: Point<Pixels>, cx: &mut App) {
    set_rail_feedback(target, position, None, cx);
}

pub(crate) fn set_rail_feedback(
    target: DropTarget,
    position: Point<Pixels>,
    unopened_bounds: Option<Bounds<Pixels>>,
    cx: &mut App,
) {
    let next = Feedback {
        target,
        position,
        unopened_bounds,
    };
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

/// 所有 `on_drag_move` 监听器都会收到每次拖拽移动，所以落到无效区域时必须按位置清掉残留目标。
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

pub fn set_drag_offset(cx: &mut App, offset: Point<Pixels>) {
    if cx.try_global::<DragStart>().is_none() {
        cx.set_global(DragStart::default());
    }
    if let Some(start) = cx.try_global::<DragStart>() {
        *start.0.borrow_mut() = offset;
    }
}

pub fn drag_offset(cx: &App) -> Point<Pixels> {
    cx.try_global::<DragStart>()
        .map(|start| *start.0.borrow())
        .unwrap_or_else(|| Point::new(px(20.), px(20.)))
}

/// 落在工具窗面板上：按 `ToolWindowDropArea` 的两半判定主组 / split 组。
pub fn pane_drop_target(
    window: HostWindowId,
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
    let order = tool_windows::group_entries_for(window, cx, anchor, is_split).len() as u32;
    DropTarget {
        anchor,
        is_split,
        order,
    }
}

/// 面板拖拽移动：只有指针真的落在该面板上才更新落点。
pub fn update_pane_feedback(
    window: HostWindowId,
    cx: &mut App,
    anchor: DockPlacement,
    group_split: Option<bool>,
    bounds: Bounds<Pixels>,
    position: Point<Pixels>,
) -> Option<DropTarget> {
    if anchor == DockPlacement::Center || !bounds.contains(&position) {
        return None;
    }
    let is_split = match group_split {
        Some(split) => split,
        None => pane_drop_target(window, cx, anchor, bounds, position).is_split,
    };
    let order = tool_windows::group_entries_for(window, cx, anchor, is_split).len() as u32;
    let target = DropTarget {
        anchor,
        is_split,
        order,
    };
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
    let window_id = crate::tool_windows::dock::window_id(window);
    let changed = tool_windows::move_tool_window_for(
        window_id,
        name,
        target.anchor,
        target.order,
        target.is_split,
        cx,
    );
    if !changed {
        return;
    }
    area.update(cx, |area, cx| {
        layout::rebuild(area, window, cx);
    });
    crate::actions::state::bump(cx);
    cx.refresh_windows();
}

#[cfg(test)]
mod tests;
