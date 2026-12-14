//! 面板身份：从停靠区的**实时状态**里查"这块面板现在叫什么、当前显示的是哪一块"，
//! 以及把某一块重新显示出来需要动的那些手。
//!
//! 只读不存副本，所以面板被关掉或标签被点走后不会留下过期的映射；`reveal` 是唯一会改
//! 布局的入口，改完仍以实时状态为准。

use gpui_kit::component::dock::{DockArea, DockPlacement, PaneRef, PanelId};
use gpui_kit::{App, Context, Window};

use crate::dock::layout;
use crate::dock::panels::{self, PanelKind};

/// 该面板此刻在布局里的身份；已被关掉或从未建出来则没有。
pub fn panel_id(area: &DockArea, kind: PanelKind, cx: &App) -> Option<PanelId> {
    let tree = area.layout(layout::placement_of(kind))?;
    tree.panels()
        .find(|id| panel_name(area, *id, cx) == Some(kind.name()))
}

/// 某个停靠区当前显示的那一块面板。区内分栏时取第一个标签组（M2 不做区域内分栏）。
pub fn active_panel(area: &DockArea, placement: DockPlacement) -> Option<PanelId> {
    let tree = area.layout(placement)?;
    tree.node_ids().iter().find_map(|node| {
        tree.find_node(*node).and_then(|node| match node.kind() {
            PaneRef::Tabs { panels, active_ix } => panels.get(active_ix).copied(),
            _ => None,
        })
    })
}

/// 这块面板是不是所在区域当前显示的那一块（不管侧栏开没开）。
pub fn is_active(area: &DockArea, kind: PanelKind, cx: &App) -> bool {
    let placement = layout::placement_of(kind);
    match (panel_id(area, kind, cx), active_panel(area, placement)) {
        (Some(id), Some(active)) => id == active,
        _ => false,
    }
}

/// 竖条按钮该不该画成选中态：面板正在显示**且**侧栏是展开的。
pub fn is_shown(area: &DockArea, kind: PanelKind, cx: &App) -> bool {
    area.is_dock_open(layout::placement_of(kind)) && is_active(area, kind, cx)
}

/// 展开所在侧栏、聚焦这一块面板；面板已经被用户关掉时按默认宽度重新加回来。
///
/// 布局存档里没有的东西这里都不碰：尺寸传 `None`，让 `DockArea` 用它自己的当前值。
pub fn reveal(
    area: &mut DockArea,
    kind: PanelKind,
    window: &mut Window,
    cx: &mut Context<DockArea>,
) {
    let placement = layout::placement_of(kind);
    if !area.is_dock_open(placement) {
        area.toggle_dock(placement, window, cx);
    }
    if panel_id(area, kind, cx).is_none() {
        area.add_panel_view(panels::handle(kind, cx), placement, None, window, cx);
    }

    // 加回来之后按实时状态取身份：`add_panel_view` 不返回结果，没落位就不聚焦。
    if let Some(id) = panel_id(area, kind, cx) {
        area.select_panel(id, window, cx);
    }
}

fn panel_name(area: &DockArea, id: PanelId, cx: &App) -> Option<&'static str> {
    area.panel(id).map(|panel| panel.panel_name(cx))
}
