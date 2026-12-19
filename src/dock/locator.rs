//! 面板身份：从停靠区的实时状态里查面板名与当前显示项，并执行 reveal/hide。
//! 布局状态按 `HostWindowId` 显式隔离；面板归属查 [`crate::plugin::Registry`]。

use gpui_kit::component::dock::{DockArea, DockPlacement, NodeId, PaneRef, PanelId};
use gpui_kit::{App, Context, Focusable as _, ReadGlobal as _, Window};
use keyide_platform::ui::host::HostWindowId;

use crate::dock::{panels, tool_windows};
use crate::plugin::{PanelName, Registry};

#[cfg(test)]
fn current_handle(cx: &App) -> Option<HostWindowId> {
    crate::workspace_runtime::current_runtime(cx)
        .map(|runtime| crate::workspace_runtime::layout_window_id(&runtime.read(cx).handle))
}

fn handle_of_window(window: &Window, _cx: &App) -> Option<HostWindowId> {
    Some(crate::workspace_runtime::host_window_id(window))
}

fn layout_id(handle: Option<HostWindowId>) -> HostWindowId {
    handle.unwrap_or_else(|| HostWindowId::new(0))
}

fn anchor_of_with(
    handle: Option<HostWindowId>,
    cx: &App,
    registry: &Registry,
    name: PanelName,
) -> Option<DockPlacement> {
    tool_windows::anchor_of_for(layout_id(handle), cx, registry, name)
}

fn is_split_with(
    handle: Option<HostWindowId>,
    cx: &App,
    registry: &Registry,
    name: PanelName,
) -> bool {
    tool_windows::is_split_for(layout_id(handle), cx, registry, name)
}

/// 该面板此刻在布局里的身份；已被关掉或从未建出来则没有。
#[cfg(test)]
pub fn panel_id(area: &DockArea, name: PanelName, cx: &App) -> Option<PanelId> {
    let handle = current_handle(cx);
    panel_id_with(area, name, handle, cx)
}

fn panel_id_with(
    area: &DockArea,
    name: PanelName,
    handle: Option<HostWindowId>,
    cx: &App,
) -> Option<PanelId> {
    let placement = anchor_of_with(handle, cx, Registry::global(cx), name)?;
    let tree = area.layout(placement)?;
    tree.panels()
        .find(|id| panel_name(area, *id, cx) == Some(name.0))
}

/// 某个停靠区当前显示的那一块面板（取第一个标签组，保留给单组调用方）。
#[allow(dead_code)]
pub fn active_panel(area: &DockArea, placement: DockPlacement) -> Option<PanelId> {
    let tree = area.layout(placement)?;
    tree.node_ids().iter().find_map(|node| {
        tree.find_node(*node).and_then(|node| match node.kind() {
            PaneRef::Tabs { panels, active_ix } => panels.get(active_ix).copied(),
            _ => None,
        })
    })
}

fn group_node(
    area: &DockArea,
    name: PanelName,
    handle: Option<HostWindowId>,
    cx: &App,
) -> Option<(NodeId, Vec<PanelId>, usize)> {
    let placement = anchor_of_with(handle, cx, Registry::global(cx), name)?;
    let id = panel_id_with(area, name, handle, cx)?;
    let tree = area.layout(placement)?;
    let node_id = tree.find_panel_node(id)?;
    let node = tree.find_node(node_id)?;
    match node.kind() {
        PaneRef::Tabs { panels, active_ix } => Some((node_id, panels.to_vec(), active_ix)),
        _ => None,
    }
}

fn is_active_with(
    area: &DockArea,
    name: PanelName,
    handle: Option<HostWindowId>,
    cx: &App,
) -> bool {
    let Some((_node, panels, active_ix)) = group_node(area, name, handle, cx) else {
        return false;
    };
    let Some(id) = panels.get(active_ix).copied() else {
        return false;
    };
    panel_name(area, id, cx) == Some(name.0)
        && area.panel(id).is_some_and(|panel| panel.visible(cx))
}

fn is_shown_with(area: &DockArea, name: PanelName, handle: Option<HostWindowId>, cx: &App) -> bool {
    match anchor_of_with(handle, cx, Registry::global(cx), name) {
        Some(placement) => area.is_dock_open(placement) && is_active_with(area, name, handle, cx),
        None => false,
    }
}

/// 竖条按钮该不该画成选中态：面板正在显示且所在侧栏是展开的。
#[cfg(test)]
pub fn is_shown(area: &DockArea, name: PanelName, cx: &App) -> bool {
    let handle = current_handle(cx);
    is_shown_with(area, name, handle, cx)
}

/// 同上，但按指定窗口的布局判定。
pub fn is_shown_for(
    area: &DockArea,
    name: PanelName,
    handle: Option<HostWindowId>,
    cx: &App,
) -> bool {
    is_shown_with(area, name, handle, cx)
}

/// 该工具窗口当前是否持有键盘焦点（竖条选中蓝块 / 聚焦态标签 chip 用）。
pub fn is_focused(area: &DockArea, name: PanelName, window: &Window, cx: &App) -> bool {
    let handle = handle_of_window(window, cx);
    panel_id_with(area, name, handle, cx)
        .and_then(|id| area.panel(id))
        .is_some_and(|panel| panel.focus_handle(cx).contains_focused(window, cx))
}

/// 展开所在侧栏、切到该工具窗口并聚焦；同一组里其他工具窗口自动隐藏。
pub fn reveal(
    area: &mut DockArea,
    name: PanelName,
    window: &mut Window,
    cx: &mut Context<DockArea>,
) {
    let registry = Registry::global(cx).clone();
    let handle = handle_of_window(window, cx);
    let Some(placement) = anchor_of_with(handle, cx, &registry, name) else {
        return;
    };
    let is_split = is_split_with(handle, cx, &registry, name);
    tool_windows::show_in_group_for(layout_id(handle), &registry, placement, is_split, name, cx);
    if placement != DockPlacement::Center && !area.is_dock_open(placement) {
        area.toggle_dock(placement, window, cx);
    }
    if panel_id_with(area, name, handle, cx).is_none()
        && let Some(view) = panels::handle(name, window, cx)
    {
        area.add_panel_view(view, placement, None, window, cx);
    }
    if let Some(id) = panel_id_with(area, name, handle, cx) {
        area.select_panel(id, window, cx);
        if let Some(panel) = area.panel(id) {
            let handle = panel.focus_handle(cx);
            window.focus(&handle, cx);
        }
    }
    cx.notify();
}

/// 隐藏工具窗口，保留它在布局树里的位置和竖条按钮；再次点竖条即可恢复。
/// 该边已经没有任何可见工具窗时关闭 dock，让中间区域填满剩余空间。
pub fn hide(area: &mut DockArea, name: PanelName, window: &mut Window, cx: &mut Context<DockArea>) {
    let was_focused = is_focused(area, name, window, cx);
    let handle = handle_of_window(window, cx);
    let placement = anchor_of_with(handle, cx, Registry::global(cx), name);
    tool_windows::set_hidden_for(layout_id(handle), name, true, cx);
    let mut fallback_focus = None;
    if let Some((_node, panels, _active)) = group_node(area, name, handle, cx) {
        let fallback = panels
            .iter()
            .copied()
            .find(|id| area.panel(*id).is_some_and(|panel| panel.visible(cx)));
        if let Some(id) = fallback {
            area.select_panel(id, window, cx);
            fallback_focus = Some(id);
        }
    }
    if let Some(placement) = placement
        && placement != DockPlacement::Center
        && area.is_dock_open(placement)
        && area.is_empty(placement, cx)
    {
        area.toggle_dock(placement, window, cx);
        crate::dock::dnd::clear_placement_bounds(cx, placement);
    }
    if was_focused {
        let next = fallback_focus
            .and_then(|id| area.panel(id))
            .map(|panel| panel.focus_handle(cx));
        if let Some(handle) = next {
            window.focus(&handle, cx);
        } else {
            window.focus(&area.focus_handle(cx), cx);
        }
    }
    cx.notify();
}

/// 当前持有键盘焦点的侧栏工具窗口（含焦点落在面板内部子节点的情况）。
pub fn focused_tool_window(area: &DockArea, window: &Window, cx: &App) -> Option<PanelName> {
    for placement in [
        DockPlacement::Left,
        DockPlacement::Bottom,
        DockPlacement::Right,
    ] {
        let Some(tree) = area.layout(placement) else {
            continue;
        };
        for id in tree.panels() {
            let Some(panel) = area.panel(id) else {
                continue;
            };
            if panel.focus_handle(cx).contains_focused(window, cx) {
                return Some(PanelName(panel.panel_name(cx)));
            }
        }
    }
    None
}

/// 布局重建后原聚焦工具窗若已不在显示，焦点会悬在移除的节点上导致后续点击动作被丢弃；
/// 这里把焦点移回 DockArea 自身（始终渲染的焦点句柄）。
pub fn refocus_if_hidden(
    area: &mut DockArea,
    focused: Option<PanelName>,
    window: &mut Window,
    cx: &mut Context<DockArea>,
) {
    let Some(name) = focused else {
        return;
    };
    let handle = handle_of_window(window, cx);
    if is_shown_with(area, name, handle, cx) {
        return;
    }
    window.focus(&area.focus_handle(cx), cx);
}

fn panel_name(area: &DockArea, id: PanelId, cx: &App) -> Option<&'static str> {
    area.panel(id).map(|panel| panel.panel_name(cx))
}
