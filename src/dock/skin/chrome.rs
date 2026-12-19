use std::rc::Rc;

use gpui_kit::base::ElementExt as _;
use gpui_kit::component::dock::{
    DockArea, DockPlacement, DropIndicator, NodeId, PaneRef, TabGroupContext, TabGroupRenderer,
};
use gpui_kit::{
    AnyElement, App, Div, InteractiveElement as _, IntoElement, ParentElement as _, Stateful,
    Styled as _, WeakEntity, Window, div,
};

use crate::dock::dnd::{self, ToolWindowDrag};
use crate::theme;

mod header;
#[cfg(test)]
pub use header::HEADER_ID;
#[cfg(test)]
mod tests;

/// 标签组的渲染器：除 `render_tab_bar` 外全部转给库的 `TabGroupSkin`。
///
/// `frame` 尤其不能省——`ToggleZoom` 与 `ClosePanel` 两个 action 挂在库的 `tab-panel` 上
/// （`tab_panel.rs:841`），接管面板头不等于接管这两条快捷键。
pub(super) struct KeyideTabGroup {
    pub(super) inner: Rc<dyn TabGroupRenderer>,
    pub(super) area: WeakEntity<DockArea>,
}

impl TabGroupRenderer for KeyideTabGroup {
    /// 面板体的底色改读 `ToolWindow.background`。
    ///
    /// 库在这条钩子上铺的是它自己的 `tokens.background`（`tab_panel.rs:848`，暗色档 =
    /// neutral-950 `#0A0A0A`），而 CLion 无损抓图里这块占屏幕八成像素的区域是 `#191A1C`
    /// （PLAN §2.5 第 13 档）。底色由 `render` 里这一层的 `style.background` 决定，
    /// `Styled::bg` 是直接赋值（gpui `styled.rs:490` `self.style().background = Some(..)`），
    /// 所以转发之后叠一次就顶得掉，不必改库，也不该去动全局 token——那个 token 同时喂着
    /// list / sidebar / accordion，覆盖它会把没有取证的其他区域一起改掉。
    fn frame(&self, group: &TabGroupContext, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        let radius = crate::theme::chrome(cx).island_radius;
        let placement = placement_and_split(&self.area, group.node(), cx);
        let area = self.area.clone();
        let frame = self
            .inner
            .frame(group, window, cx)
            .bg(theme::header(cx).panel_background)
            .rounded(radius)
            .relative();
        let Some((placement, split)) = placement.filter(|(p, _)| *p != DockPlacement::Center)
        else {
            return frame;
        };
        frame
            .on_prepaint(move |bounds, _, cx| {
                dnd::record_group_bounds(cx, placement, split, bounds);
            })
            .on_drag_move::<ToolWindowDrag>(move |drag, window, cx| {
                let handle = crate::workspace_runtime::handle_for_window(window, cx);
                dnd::update_pane_feedback(
                    handle.as_ref(),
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

    /// 面板头这条带全部交给 `header` 子模块：单面板画标题，多面板画 chip 标签条，
    /// 两者共用 41 高带、hairline 底线、右侧 `⋮`/`−` 动作与 Islands 圆角遮罩。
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

/// 这块标签组落在哪块区域。`NodeId` 是全局分配而不是每棵树各一套，所以逐棵树问一遍就能定，
/// 与库里那句私有的 `placement_of_node`（`dock_area.rs:1448-1456`）同法。
pub(super) fn anchor_of(
    area: &WeakEntity<DockArea>,
    node: NodeId,
    cx: &App,
) -> Option<DockPlacement> {
    placement_and_split(area, node, cx).map(|(placement, _)| placement)
}

/// 标签组所在区域及 split 身份：`None` = 该侧只有这一个组；`Some(false)` 主组；
/// `Some(true)` split 组。区域预览与面板落点都按它判断。
pub(super) fn placement_and_split(
    area: &WeakEntity<DockArea>,
    node: NodeId,
    cx: &App,
) -> Option<(DockPlacement, Option<bool>)> {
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
        let split = match tree.root().kind() {
            PaneRef::Split { children, .. } => children
                .iter()
                .position(|child| child.id() == node)
                .map(|index| index > 0),
            _ => None,
        };
        return Some((placement, split));
    }
    None
}
