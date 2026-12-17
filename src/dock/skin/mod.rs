//! 停靠区皮肤：把库的 `DockSkin` 包一层，只换面板头那一条带的画法。
//!
//! 为什么必须接管：CLion 的面板头是 41 高的一条带（`ToolWindow.Header.height`），库里
//! `tab_panel.rs:473` 的标题行写死 `.h(px(30.))`，`refine_style` 顶不到它——那是组件
//! `render` 内部构的 div，不经过调用点的样式链。而标签下划线（3 高 × arcWidth 4）在库的
//! `Tab` 组件里是 `rems(...)` 的硬编码，同样接不住令牌。所以走库留的公开接缝
//! `DockArea::with_renderer` / `TabGroupRenderer::render_tab_bar`，其余全部原样转发。
//!
//! 转发而不是重写：`DockSkin` 的其余七条钩子里那些没有可抄出处的细节（缩放手柄、折叠条、
//! 占位面板）留给它，本项目只声明自己有证据的那一条带。

use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::base::ResizeHandleContext;
use gpui_kit::component::dock::{
    BasePanelView, DockArea, DockAreaRenderer, DockContext, DockPlacement, DockSkin, NodeId,
    PanelState, TabGroupRenderer,
};
use gpui_kit::{
    AnyElement, App, Axis, Div, IntoElement, ParentElement as _, Pixels, Stateful, Styled as _,
    WeakEntity, Window, div,
};

mod chrome;

#[cfg(test)]
pub use chrome::HEADER_ID;

/// 装在 `DockArea` 上的渲染器：`skin` 是除面板头以外的绘制者。
///
/// 实例只建一个（`Workspace::new` 里跟着 `DockArea` 构造），`DockAreaRenderer` 的方法都按
/// `&self` 调，所以不需要对外再露句柄——库 `DockSkin` 上那些 `set_*` 开关的读点全在被接管
/// 掉的 `render_tabs`/`render_title` 里，露出去也只剩空转，取证见 `Workspace::new` 那条注释。
pub struct KeyideDock {
    skin: Rc<DockSkin>,
    /// 只为问一句"这个标签组落在哪块区域"——底线是条件画的，而条件里的第一条就是区域
    /// （见 [`draws_bottom_line`]）。库里那句同名的 `placement_of_node` 是私有的，
    /// `DockSkin` 里的 area 弱句柄也是 `pub(crate)`，所以只能自己从构造点带一份进来。
    area: WeakEntity<DockArea>,
}

impl KeyideDock {
    /// `area` 取自已戴本皮肤的 `DockArea` 自身：在 `cx.new` 的构造闭包里
    /// `cx.weak_entity()` 已经可用，而这时候还没有强句柄可给。
    pub fn new(skin: Rc<DockSkin>, area: WeakEntity<DockArea>) -> Self {
        Self { skin, area }
    }
}

impl DockAreaRenderer for KeyideDock {
    fn frame(&self, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        let background = crate::theme::title_bar(cx).background;
        self.skin.frame(window, cx).bg(background)
    }

    fn center_frame(&self, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        self.skin.center_frame(window, cx)
    }

    fn split_frame(
        &self,
        node: NodeId,
        axis: Axis,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        let background = crate::theme::title_bar(cx).background;
        self.skin.split_frame(node, axis, window, cx).bg(background)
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
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let chrome = self.skin.render_dock(dock, content, window, cx);
        let gap = crate::theme::chrome(cx).island_gap;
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
        Rc::new(chrome::KeyideTabGroup {
            inner: self.skin.tab_group_renderer(),
            area: self.area.clone(),
        })
    }
}
