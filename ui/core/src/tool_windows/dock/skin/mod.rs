//! 停靠区皮肤：把库的 `DockSkin` 包一层，只换面板头与面板体底色。

use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::base::ResizeHandleContext;
use gpui_kit::component::dock::{
    BasePanelView, DockArea, DockAreaRenderer, DockContext, DockPlacement, DockSkin, NodeId,
    PanelState, TabGroupRenderer,
};
use gpui_kit::{
    AnyElement, App, Axis, Div, Hsla, IntoElement, ParentElement as _, Pixels, Stateful,
    Styled as _, WeakEntity, Window, div, px,
};

pub mod chrome;
mod dock_edge;

pub use chrome::header::HEADER_ID;

/// 标头渲染与令牌几何（供测试/皮肤渲染组合）。
pub use chrome::header;

/// 装在 `DockArea` 上的渲染器：`skin` 是除面板头以外的绘制者。
pub struct KeyideDock {
    skin: Rc<DockSkin>,
    area: WeakEntity<DockArea>,
    dock_resize: Rc<dock_edge::DockResizeState>,
}

impl KeyideDock {
    pub fn new(skin: Rc<DockSkin>, area: WeakEntity<DockArea>) -> Self {
        Self {
            skin,
            area,
            dock_resize: dock_edge::DockResizeState::new(),
        }
    }
}

impl DockAreaRenderer for KeyideDock {
    fn frame(&self, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        self.skin.frame(window, cx).bg(Hsla::transparent_black())
    }

    fn center_frame(&self, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        self.skin
            .center_frame(window, cx)
            .bg(Hsla::transparent_black())
    }

    fn split_frame(
        &self,
        node: NodeId,
        axis: Axis,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        self.skin
            .split_frame(node, axis, window, cx)
            .bg(Hsla::transparent_black())
    }

    fn render_split_handle(
        &self,
        handle: &ResizeHandleContext,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        self.skin.render_split_handle(handle, window, cx)
    }

    fn closed_dock_extent(&self, placement: DockPlacement) -> Pixels {
        self.skin.closed_dock_extent(placement)
    }

    fn render_dock(
        &self,
        dock: &DockContext,
        content: AnyElement,
        _window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let chrome = dock_edge::render(dock, content, self.dock_resize.clone(), cx);
        let gap = crate::design::current_chrome(cx)
            .map(|chrome| chrome.island_gap)
            .unwrap_or(px(0.));
        let frame = div().size_full().flex().relative();
        let frame = match dock.placement() {
            DockPlacement::Left => frame.pr(gap),
            DockPlacement::Right => frame.pl(gap),
            DockPlacement::Bottom => frame.pt(gap),
            DockPlacement::Center => frame,
        };
        frame.child(chrome).into_any_element()
    }

    fn build_placeholder(
        &self,
        state: &PanelState,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Arc<dyn BasePanelView>> {
        self.skin.build_placeholder(state, window, cx)
    }

    fn tab_group_renderer(&self) -> Rc<dyn TabGroupRenderer> {
        Rc::new(chrome::KeyideTabGroup::from_skin(
            self.skin.tab_group_renderer(),
            self.area.clone(),
        ))
    }
}
