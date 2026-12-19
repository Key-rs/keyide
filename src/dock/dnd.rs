//! 工具窗口拖拽：竖条图标/header 拖动，落到竖条或面板两半决定 anchor、主组/split 组与顺序。
//! 预览完全照 CLion `ToolWindowDragHelper` / `AbstractDroppableStripe`：
//! 目标区域半透明蓝填充、竖条 24×1 蓝色分隔线 + 30×30 虚线占位块、图标缩略图与 HelpTooltip。

use std::cell::RefCell;

use gpui_kit::component::dock::{DockArea, DockPlacement};
use gpui_kit::{App, Bounds, Entity, Global, Pixels, Point, Window, px};

use crate::dock::layout;
use crate::dock::tool_windows::{self, ToolWindowState};
use crate::plugin::PanelName;
use crate::workspace_runtime::WorkspaceHandle;

fn current_handle(cx: &App) -> Option<WorkspaceHandle> {
    crate::workspace_runtime::current_runtime(cx).map(|runtime| runtime.read(cx).handle.clone())
}

fn group_entries_with(
    handle: Option<&WorkspaceHandle>,
    cx: &App,
    anchor: DockPlacement,
    is_split: bool,
) -> Vec<ToolWindowState> {
    match handle {
        Some(handle) => tool_windows::group_entries_for(handle, cx, anchor, is_split),
        None => tool_windows::group_entries(cx, anchor, is_split),
    }
}

mod geometry;
mod preview;
pub use geometry::{
    clear_group_bounds, clear_placement_bounds, record_group_bounds, target_bounds,
};
pub use preview::{ToolWindowDragPreview, region_highlight, tooltip};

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

#[derive(Default)]
struct DragStart(RefCell<Point<Pixels>>);

impl Global for DragStart {}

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

/// 落在竖条上：沿竖条方向两半决定主组 / split 组，按行高估算插入顺序。
#[cfg(test)]
pub fn rail_drop_target(
    cx: &App,
    anchor: DockPlacement,
    bounds: Bounds<Pixels>,
    position: Point<Pixels>,
) -> DropTarget {
    let handle = current_handle(cx);
    rail_drop_target_with(handle.as_ref(), cx, anchor, bounds, position)
}

fn rail_drop_target_with(
    handle: Option<&WorkspaceHandle>,
    cx: &App,
    anchor: DockPlacement,
    bounds: Bounds<Pixels>,
    position: Point<Pixels>,
) -> DropTarget {
    let mid = bounds.origin.y + bounds.size.height / 2.0;
    let is_split = position.y >= mid;
    let group = group_entries_with(handle, cx, anchor, is_split);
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
    let handle = current_handle(cx);
    let order = group_entries_with(handle.as_ref(), cx, anchor, is_split).len() as u32;
    DropTarget {
        anchor,
        is_split,
        order,
    }
}

/// 底部主组/split 组在竖条上各有固定分区（左竖条底部 = 主组，右竖条底部 = split 组），
/// 落在这些分区时不再按上下两半决定 split，顺序仍按格子高度估算。
fn fixed_rail_drop_target(
    handle: Option<&WorkspaceHandle>,
    cx: &App,
    anchor: DockPlacement,
    is_split: bool,
    bounds: Bounds<Pixels>,
    position: Point<Pixels>,
) -> DropTarget {
    let group = group_entries_with(handle, cx, anchor, is_split);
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
#[cfg(test)]
pub fn update_rail_section_feedback(
    cx: &mut App,
    anchor: DockPlacement,
    fixed_split: Option<bool>,
    bounds: Bounds<Pixels>,
    position: Point<Pixels>,
) -> Option<DropTarget> {
    let handle = current_handle(cx);
    update_rail_section_feedback_with(handle.as_ref(), cx, anchor, fixed_split, bounds, position)
}

/// 同上，但按指定窗口句柄的布局算拖拽落点。
pub fn update_rail_section_feedback_for(
    handle: Option<&WorkspaceHandle>,
    cx: &mut App,
    anchor: DockPlacement,
    fixed_split: Option<bool>,
    bounds: Bounds<Pixels>,
    position: Point<Pixels>,
) -> Option<DropTarget> {
    update_rail_section_feedback_with(handle, cx, anchor, fixed_split, bounds, position)
}

fn update_rail_section_feedback_with(
    handle: Option<&WorkspaceHandle>,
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
        Some(is_split) => fixed_rail_drop_target(handle, cx, anchor, is_split, bounds, position),
        None => rail_drop_target_with(handle, cx, anchor, bounds, position),
    };
    set_feedback(target, position, cx);
    Some(target)
}

/// 面板拖拽移动：只有指针真的落在该面板上才更新落点。`group_split` 是当前面板所在组
/// 在 dock 树里的 split 身份（`None` 表示该侧只有一个组，按指针半区决定）。
pub fn update_pane_feedback(
    handle: Option<&WorkspaceHandle>,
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
        None => pane_drop_target(cx, anchor, bounds, position).is_split,
    };
    let order = group_entries_with(handle, cx, anchor, is_split).len() as u32;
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
    let handle = crate::workspace_runtime::handle_for_window(window, cx);
    let changed = match handle.as_ref() {
        Some(handle) => tool_windows::move_tool_window_for(
            handle,
            name,
            target.anchor,
            target.order,
            target.is_split,
            cx,
        ),
        None => {
            tool_windows::move_tool_window(name, target.anchor, target.order, target.is_split, cx)
        }
    };
    if !changed {
        return;
    }
    area.update(cx, |area, cx| {
        layout::rebuild(area, window, cx);
    });
    crate::action::state::bump(cx);
    cx.refresh_windows();
}

#[cfg(test)]
mod tests;
