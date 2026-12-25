use std::rc::Rc;

use gpui_kit::base::ElementExt as _;
use gpui_kit::component::dock::{
    DockArea, DockPlacement, DropIndicator, NodeId, PaneRef, TabGroupContext, TabGroupRenderer,
};
use gpui_kit::{
    AnyElement, App, Axis, Div, InteractiveElement as _, IntoElement, ParentElement as _, Stateful,
    Styled as _, WeakEntity, Window, div,
};

use crate::tool_windows::dock::dnd::{self, ToolWindowDrag};
use crate::tool_windows::dock::window_id;

pub mod header;

/// 标签组的渲染器：除 `render_tab_bar` 外全部转发给库的 `TabGroupSkin`。
pub(super) struct KeyideTabGroup {
    pub(super) inner: Rc<dyn TabGroupRenderer>,
    pub(super) area: WeakEntity<DockArea>,
}

impl KeyideTabGroup {
    pub(crate) fn from_skin(inner: Rc<dyn TabGroupRenderer>, area: WeakEntity<DockArea>) -> Self {
        Self { inner, area }
    }
}

impl TabGroupRenderer for KeyideTabGroup {
    fn frame(&self, group: &TabGroupContext, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        let radius = crate::design::current_chrome(cx)
            .map(|chrome| chrome.island_radius)
            .unwrap_or_default();
        let gap = crate::design::current_chrome(cx)
            .map(|chrome| chrome.island_gap)
            .unwrap_or_default();
        let placement = placement_and_split(&self.area, group.node(), cx);
        let area = self.area.clone();
        let frame = self
            .inner
            .frame(group, window, cx)
            .bg(crate::design::current_header(cx)
                .map(|header| header.panel_background)
                .unwrap_or_default())
            .rounded(radius)
            .relative();
        let frame = match placement {
            Some((_, Some(true), Some(Axis::Horizontal))) => frame.ml(gap),
            Some((_, Some(true), Some(Axis::Vertical))) => frame.mt(gap),
            _ => frame,
        };
        let Some((placement, split, _)) = placement.filter(|(p, _, _)| *p != DockPlacement::Center)
        else {
            return frame;
        };
        frame
            .on_prepaint(move |bounds, _, cx| {
                dnd::record_group_bounds(cx, placement, split, bounds);
            })
            .on_drag_move::<ToolWindowDrag>(move |drag, window, cx| {
                dnd::update_pane_feedback(
                    window_id(window),
                    cx,
                    placement,
                    split,
                    drag.bounds,
                    drag.event.position,
                );
            })
            .on_drop::<ToolWindowDrag>(move |drag, window, cx| {
                let Some(target) = dnd::feedback(cx).map(|(target, _)| target) else {
                    return;
                };
                if let Some(area) = area.upgrade() {
                    dnd::commit_move(&area, drag.name, target, window, cx);
                }
            })
    }

    fn content_frame(
        &self,
        group: &TabGroupContext,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        self.inner.content_frame(group, window, cx)
    }

    fn render_tab_bar(
        &self,
        group: &TabGroupContext,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        header::render_tab_bar(&self.area, group, window, cx)
    }

    fn render_active_panel(
        &self,
        panel: gpui_kit::AnyView,
        group: &TabGroupContext,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let inner = self.inner.render_active_panel(panel, group, window, cx);
        div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .child(inner)
            .into_any_element()
    }

    fn render_drop_indicator(
        &self,
        indicator: DropIndicator,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        self.inner.render_drop_indicator(indicator, window, cx)
    }

    fn render_empty(
        &self,
        group: &TabGroupContext,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        self.inner.render_empty(group, window, cx)
    }
}

/// 标签组所在的区域及 split 身份。
pub(super) fn anchor_of(
    area: &WeakEntity<DockArea>,
    node: NodeId,
    cx: &App,
) -> Option<DockPlacement> {
    placement_and_split(area, node, cx).map(|(placement, _, _)| placement)
}

pub(super) fn placement_and_split(
    area: &WeakEntity<DockArea>,
    node: NodeId,
    cx: &App,
) -> Option<(DockPlacement, Option<bool>, Option<Axis>)> {
    let entity = area.upgrade()?;
    let area = entity.read(cx);
    for placement in [
        DockPlacement::Bottom,
        DockPlacement::Left,
        DockPlacement::Right,
        DockPlacement::Center,
    ] {
        let Some(tree) = area.layout(placement) else {
            continue;
        };
        if tree.find_node(node).is_none() {
            continue;
        }
        let (split, axis) = match tree.root().kind() {
            PaneRef::Split { axis, children, .. } => (
                children
                    .iter()
                    .position(|child| child.id() == node)
                    .map(|index| index > 0),
                Some(axis),
            ),
            _ => (None, None),
        };
        return Some((placement, split, axis));
    }
    None
}
