//! 默认停靠布局：哪些面板落在哪块区域、占多宽；首次启动、存档损坏或重置都走这里。

use std::sync::Arc;

use gpui_kit::component::dock::{BasePanelView, DockArea, DockLayout, DockPlacement};
use gpui_kit::{App, Context, Entity, Pixels, ReadGlobal as _, Size, Window};

use keyide_platform::ui::host::HostWindowId;

use crate::panels::PanelName;
use crate::tool_windows::dock::dnd;
use crate::tool_windows::dock::layout_state as tool_windows;
use crate::tool_windows::dock::locator;
use crate::tool_windows::dock::panels;
use crate::tool_windows::dock::window_id;
use crate::tool_windows::layout::{DOCK_PLACEMENTS, dock_size_for};
use crate::tool_windows::registry::Registry;

type ExistingViews = [(PanelName, Arc<dyn BasePanelView>)];

/// 收集当前停靠区里已经建出来的面板句柄：拖拽换位/重置布局重建树时按名字复用，
/// 避免销毁带焦点的旧面板实体和面板内部状态。
fn collect_views(area: &DockArea, cx: &App) -> Vec<(PanelName, Arc<dyn BasePanelView>)> {
    let mut views = Vec::new();
    for placement in [
        DockPlacement::Left,
        DockPlacement::Bottom,
        DockPlacement::Right,
        DockPlacement::Center,
    ] {
        let Some(tree) = area.layout(placement) else {
            continue;
        };
        for id in tree.panels() {
            let Some(panel) = area.panel(id) else {
                continue;
            };
            let name = PanelName(panel.panel_name(cx));
            if !views.iter().any(|(existing, _)| *existing == name) {
                views.push((name, panel.clone()));
            }
        }
    }
    views
}

fn view_for(
    name: PanelName,
    existing: &ExistingViews,
    window: &mut Window,
    cx: &mut App,
) -> Option<Arc<dyn BasePanelView>> {
    existing
        .iter()
        .find(|(existing, _)| *existing == name)
        .map(|(_, view)| view.clone())
        .or_else(|| panels::handle(name, window, cx))
}

/// 默认可见的工具窗口。左侧 `project` 在左上主组、`structure` 在左下 split 组同时可见；
/// 底部默认 `build`，右侧默认 `targets`。其余工具窗口由竖条按钮切换显示。
pub const CENTER: [PanelName; 1] = [PanelName("editor")];
pub const LEFT: [PanelName; 2] = [PanelName("project"), PanelName("structure")];
pub const RIGHT: [PanelName; 1] = [PanelName("targets")];
pub const BOTTOM: [PanelName; 1] = [PanelName("build")];

/// 默认布局在某区域打开的面板。
pub fn panels_of(placement: DockPlacement) -> &'static [PanelName] {
    match placement {
        DockPlacement::Center => &CENTER,
        DockPlacement::Left => &LEFT,
        DockPlacement::Right => &RIGHT,
        DockPlacement::Bottom => &BOTTOM,
    }
}

/// 面板归属的竖条/中心区。出处只有注册表一处，这里只是转发。
pub fn placement_of(registry: &Registry, name: PanelName) -> Option<DockPlacement> {
    registry.anchor_of(name)
}

fn center_layout(
    registry: &Registry,
    existing: &ExistingViews,
    window: &mut Window,
    cx: &mut App,
) -> DockLayout {
    let contributions: Vec<_> = registry
        .tool_windows()
        .iter()
        .filter(|contribution| contribution.anchor == DockPlacement::Center)
        .collect();
    let mut views = Vec::new();
    for contribution in contributions {
        if let Some(view) = view_for(contribution.name, existing, window, cx) {
            views.push(view);
        }
    }
    views.into_iter().fold(DockLayout::tabs(), |layout, view| {
        layout.panel_view(view, cx)
    })
}

fn group_layout(
    window_id: HostWindowId,
    cx: &mut App,
    existing: &ExistingViews,
    anchor: DockPlacement,
    is_split: bool,
    window: &mut Window,
) -> Option<DockLayout> {
    let entries = tool_windows::group_entries_for(window_id, cx, anchor, is_split);
    if entries.is_empty() {
        return None;
    }
    let active_entry = entries.iter().position(|entry| entry.visible).unwrap_or(0);
    let mut views = Vec::new();
    let mut active_ix = 0;
    for (index, entry) in entries.into_iter().enumerate() {
        if let Some(view) = view_for(entry.name, existing, window, cx) {
            if index == active_entry {
                active_ix = views.len();
            }
            views.push(view);
        }
    }
    if views.is_empty() {
        return None;
    }
    let layout = views.into_iter().fold(DockLayout::tabs(), |layout, view| {
        layout.panel_view(view, cx)
    });
    Some(layout.active_index(active_ix))
}

fn dock_layout(
    window_id: HostWindowId,
    cx: &mut App,
    existing: &ExistingViews,
    placement: DockPlacement,
    window: &mut Window,
) -> Option<DockLayout> {
    let primary = group_layout(window_id, cx, existing, placement, false, window);
    let split = group_layout(window_id, cx, existing, placement, true, window);
    match (primary, split) {
        (Some(primary), Some(split)) => {
            // 左右边主组/split 组上下分栏；底部主组/split 组左右分栏。
            let layout = if placement == DockPlacement::Bottom {
                DockLayout::h_split()
            } else {
                DockLayout::v_split()
            };
            Some(layout.child(primary, None).child(split, None))
        }
        (Some(primary), None) => Some(primary),
        (None, Some(split)) => Some(split),
        (None, None) => None,
    }
}

/// 让侧栏开合状态与“有没有可见面板”一致。
fn sync_dock_open(area: &mut DockArea, window: &mut Window, cx: &mut Context<DockArea>) {
    for placement in DOCK_PLACEMENTS {
        let open = area.is_dock_open(placement);
        let empty = area.is_empty(placement, cx);
        if open == empty {
            area.toggle_dock(placement, window, cx);
            dnd::clear_placement_bounds(cx, placement);
        }
    }
}

/// 把默认布局写进停靠区。首次启动、存档损坏、用户选择重置都走这里。
///
/// `content` 是算占比时用的那份内容尺寸；默认尺寸由调用方在窗口建好后传入。
pub fn apply_default(
    dock_area: &Entity<DockArea>,
    content: Size<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let registry = Registry::global(cx).clone();
    let focused = locator::focused_tool_window(dock_area.read(cx), window, cx);
    let window_id = window_id(window);
    tool_windows::install_default_layout_for(window_id, &registry, cx);
    dock_area.update(cx, |area, cx| {
        dnd::clear_group_bounds(cx);
        let existing = collect_views(area, cx);
        area.set_center(center_layout(&registry, &existing, window, cx), window, cx);
        for placement in DOCK_PLACEMENTS {
            // 该侧没有任何工具窗口时（例如最小产品没有底部），不建空停靠区。
            let Some(layout) = dock_layout(window_id, cx, &existing, placement, window) else {
                continue;
            };
            area.set_dock(placement, layout, window, cx);
            area.set_dock_size(placement, dock_size_for(placement, content), window, cx);
            // 三块侧栏都要能收起来，否则竖条按钮收起会被停靠区拒绝。
            area.set_dock_collapsible(placement, true, window, cx);
        }
        sync_dock_open(area, window, cx);
        locator::refocus_if_hidden(area, focused, window, cx);
    });
}

/// 工具窗拖放/切换后按当前工具窗口布局重建三块侧栏（中心编辑区不动）。
pub fn rebuild(area: &mut DockArea, window: &mut Window, cx: &mut Context<DockArea>) {
    let focused = locator::focused_tool_window(area, window, cx);
    let previous = area.dump(cx);
    let existing = collect_views(area, cx);
    let window_id = window_id(window);
    dnd::clear_group_bounds(cx);
    for placement in DOCK_PLACEMENTS {
        let old_size = match placement {
            DockPlacement::Left => previous.left_dock.as_ref().map(|d| d.size()),
            DockPlacement::Right => previous.right_dock.as_ref().map(|d| d.size()),
            DockPlacement::Bottom => previous.bottom_dock.as_ref().map(|d| d.size()),
            DockPlacement::Center => None,
        };
        let Some(layout) = dock_layout(window_id, cx, &existing, placement, window) else {
            continue;
        };
        area.set_dock(placement, layout, window, cx);
        if let Some(size) = old_size {
            area.set_dock_size(placement, size, window, cx);
        }
        area.set_dock_collapsible(placement, true, window, cx);
    }
    sync_dock_open(area, window, cx);
    locator::refocus_if_hidden(area, focused, window, cx);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tool_windows::layout::dock_weight;
    use gpui_kit::px;

    #[test]
    fn every_default_open_panel_lands_in_exactly_one_region() {
        let placed = DOCK_PLACEMENTS
            .iter()
            .flat_map(|placement| panels_of(*placement))
            .chain(&CENTER)
            .copied()
            .collect::<Vec<_>>();
        assert!(!placed.is_empty());
        for name in &placed {
            assert_eq!(
                placed.iter().filter(|placed| *placed == name).count(),
                1,
                "{} 在默认布局里出现次数不对",
                name.0
            );
        }
    }

    #[test]
    fn the_center_holds_nothing_but_the_editor() {
        assert_eq!(CENTER, [PanelName("editor")]);
    }

    #[test]
    fn the_anchor_weights_match_the_clion_reference_window() {
        assert_eq!(dock_weight(DockPlacement::Left), 0.1544);
        assert_eq!(dock_weight(DockPlacement::Right), 0.27992);
        assert_eq!(dock_weight(DockPlacement::Bottom), 0.3593);
        assert_eq!(dock_weight(DockPlacement::Center), 0.);
    }

    #[test]
    fn side_docks_take_a_fraction_of_the_matching_window_axis() {
        let content = Size {
            width: px(1200.),
            height: px(900.),
        };
        assert_eq!(dock_size_for(DockPlacement::Left, content), px(185.));
        assert_eq!(dock_size_for(DockPlacement::Right, content), px(335.));
        assert_eq!(dock_size_for(DockPlacement::Bottom, content), px(323.));
        assert_eq!(dock_size_for(DockPlacement::Center, content), px(0.));

        let taller = Size {
            width: px(1200.),
            height: px(905.),
        };
        assert_eq!(dock_size_for(DockPlacement::Bottom, taller), px(325.));
    }

    #[test]
    fn the_reference_window_lands_on_the_clion_dock_extents() {
        let content = Size {
            width: px(1872.),
            height: px(1080.),
        };
        assert_eq!(dock_size_for(DockPlacement::Left, content), px(289.));
        assert_eq!(dock_size_for(DockPlacement::Right, content), px(524.));
        assert_eq!(dock_size_for(DockPlacement::Bottom, content), px(388.));
    }

    #[test]
    fn side_docks_have_a_usable_width() {
        let content = Size {
            width: px(1200.),
            height: px(900.),
        };
        for placement in DOCK_PLACEMENTS {
            assert!(f32::from(dock_size_for(placement, content)) > 100.);
        }
        assert_eq!(f32::from(dock_size_for(DockPlacement::Center, content)), 0.);
    }
}
