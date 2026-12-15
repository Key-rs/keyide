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

use gpui_kit::base::{ResizeHandleContext, TestSupportExt as _};
use gpui_kit::component::dock::{
    BasePanelView, DockArea, DockAreaRenderer, DockContext, DockPlacement, DockSkin, DropIndicator,
    NodeId, PanelHandle, PanelState, TabGroupContext, TabGroupRenderer,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Axis, Context, Div, Empty, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Render, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, WeakEntity, Window, div, px,
};

use crate::theme::{self, Header};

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
        self.skin.frame(window, cx)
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
        self.skin.split_frame(node, axis, window, cx)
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
        self.skin.render_dock(dock, content, window, cx)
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
        Rc::new(KeyideTabGroup {
            inner: self.skin.tab_group_renderer(),
            area: self.area.clone(),
        })
    }
}

/// 标签组的渲染器：除 `render_tab_bar` 外全部转给库的 `TabGroupSkin`。
///
/// `frame` 尤其不能省——`ToggleZoom` 与 `ClosePanel` 两个 action 挂在库的 `tab-panel` 上
/// （`tab_panel.rs:841`），接管面板头不等于接管这两条快捷键。
struct KeyideTabGroup {
    inner: Rc<dyn TabGroupRenderer>,
    area: WeakEntity<DockArea>,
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
        self.inner
            .frame(group, window, cx)
            .bg(theme::header(cx, window.is_window_active()).panel_background)
    }

    fn content_frame(
        &self,
        group: &TabGroupContext,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        self.inner.content_frame(group, window, cx)
    }

    /// 面板头这一条带整条自绘：单面板画标题，多面板画标签条，两者共用同一条带的高度与描边。
    ///
    /// 为什么不复用库的标签条（结案，免得下次再问一遍）：
    /// - 库的标题行写死 `.h(px(30.))`（`tab_panel.rs:473`）。那是 `TabBar` 组件 `render` 内部
    ///   构的 div，不经过调用点的样式链，`refine_style` 顶不到；
    /// - 下划线在 `Tab` 组件里是 `rems(...)` 硬编码 + `bottom border` 画线，接不住
    ///   `ToolWindow.HeaderTab.underlineHeight` / `.underlineArc`；
    /// - `render_tabs` / `render_title` 是 `TabGroupSkin` 的 inherent 私有方法，向下转型拿不到。
    fn render_tab_bar(
        &self,
        group: &TabGroupContext,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        // 令牌拷一份再往下走：`theme::header` 借的是 `cx`，而标签的点击回调要把 `&mut App`
        // 塞进 `'static` 闭包，借位带不进去。`Header` 全是 `Pixels`/`Hsla`，拷贝是这一层的代价。
        let window_active = window.is_window_active();
        let tokens = crate::theme::header(cx, window_active).clone();
        let visible: Vec<usize> = group
            .panels()
            .iter()
            .enumerate()
            .filter(|(_, panel)| panel.visible(cx))
            .map(|(ix, _)| ix)
            .collect();
        let anchor = anchor_of(&self.area, group.node(), cx);
        let group = Rc::new(group.clone());

        // 标题带与标签条是同一条带的两种画法：`ToolWindowHeader` 在组里只剩一块面板时只画
        // label。库用 `panel_style() == TabBar` 这个开关反过来决定，本项目没有开关，按实测写死。
        let band = div()
            .id(HEADER_ID)
            .w_full()
            .h(tokens.height)
            .flex()
            .items_center()
            .bg(tokens.background)
            // 底线从前是 `border_b_1`，现在改成"内容区让出一行 + 覆盖在这一行的元素"。理由是
            // border 那一行**关不掉**：平台侧这条线是条件画（见 [`draws_bottom_line`]），而这条
            // 带的几何已经逐像素验过（带高 41、下划线 y80..82 = 内容区底沿），让步的方式必须
            // 与 border 完全等价。`.pb(HAIRLINE)` 让内容区仍是上面 40 行，绝对定位的子元素落在
            // 第 41 行——padding box 含 padding，所以线与旧 border 占同一行，一个像素都没挪。
            .pb(HAIRLINE);
        let band = if draws_bottom_line(anchor, visible.len()) {
            band.child(bottom_line(&tokens))
        } else {
            band
        };

        match visible.as_slice() {
            [] => Empty.into_any_element(),
            [ix] => {
                // 自带外壳的面板不接标题带（`Panel::title_bar` 返回 false）。
                if PanelHandle::of(&group.panels()[*ix]).is_some_and(|handle| !handle.title_bar(cx))
                {
                    return Empty.into_any_element();
                }
                let panel = group.panels()[*ix].clone();
                band.pl(tokens.label_insets.left)
                    .pr(tokens.label_insets.right)
                    .text_size(tokens.font_size)
                    .text_color(tokens.foreground)
                    .child(
                        div()
                            .id(HEADER_TITLE_ID)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .child(header_title(&panel, window, cx))
                            .test_support(),
                    )
                    .test_support()
                    .into_any_element()
            }
            _ => band
                .children(
                    visible
                        .iter()
                        .map(|&ix| tab(&group, ix, &tokens, window_active, window, cx)),
                )
                .test_support()
                .into_any_element(),
        }
    }

    fn render_active_panel(
        &self,
        panel: gpui_kit::AnyView,
        group: &TabGroupContext,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        self.inner.render_active_panel(panel, group, window, cx)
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

/// 标签条里的一格。
///
/// 下划线的画法照 `JBDefaultTabPainter.paintUnderline`（`:73-86`）：矩形取**整个标签格**——
/// `underlineRectangle` 用的是 tab rect 的 x 与 width，`HeaderTab.leftRightInsets` 只缩文字
/// 不缩线；贴底、高 = `underlineHeight`；四角全圆——`RectanglePainter2D.java:210` 走的是
/// `new RoundRectangle2D.Double(.., arc, arc, ..)`，没有"只圆上面两角"的分支；半径
/// = `underlineArc / 2`，直径口径由 [`theme::underline_radius`] 换算。
///
/// 拖拽照库的接线重新接一遍（`is_draggable` 这道守卫在 `TabGroupContext::drag_panel` 之外，
/// 忘了问就会把"无处可去"的组画成可拖），但**不接**库的 drag-over 描边：那条蓝色 2 像素边框
/// 读的是 `cx.theme().drag_border`，CLion 悬停时是什么样子还没取证，宁可没有反馈也不造。
fn tab(
    group: &Rc<TabGroupContext>,
    ix: usize,
    tokens: &Header,
    window_active: bool,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let panel = group.panels()[ix].clone();
    let panel_id = panel.panel_id(cx);
    // 判定打在"当前显示的那一块"上而不是 `active_ix`：被隐藏的显示标签会退回第一格，
    // 与库同一条判断（`tab_panel.rs:694`）。折叠的组是一排没有内容的标签，没有选中态。
    let selected = !group.is_collapsed()
        && group
            .active_panel()
            .is_some_and(|active| active.panel_id(cx) == panel_id);
    let underline = if window_active {
        tokens.underline
    } else {
        tokens.underline_inactive
    };
    let drag = group
        .is_draggable()
        .then(|| group.drag_panel(ix, cx))
        .flatten();

    div()
        .id((TAB_ID, ix))
        .relative()
        .h_full()
        .flex()
        .items_center()
        .pl(tokens.tab_insets.left)
        .pr(tokens.tab_insets.right)
        .text_size(tokens.font_size)
        .text_color(tokens.foreground)
        .cursor_pointer()
        .overflow_hidden()
        .whitespace_nowrap()
        .hover(|this| this.bg(tokens.tab_hover))
        .child(tab_label(&panel, window, cx))
        .when(selected, |this| {
            this.child(
                div()
                    .id((HEADER_UNDERLINE_ID, ix))
                    .absolute()
                    .left_0()
                    .bottom_0()
                    .w_full()
                    .h(tokens.underline_height)
                    .rounded(theme::underline_radius(tokens.underline_arc))
                    .bg(underline)
                    .test_support(),
            )
        })
        .on_click({
            let group = group.clone();
            move |_, window, cx| group.select_tab(ix, window, cx)
        })
        .when_some(drag.clone(), |this, drag| {
            let panel = panel.clone();
            this.on_drag(drag, move |drag, offset, _, cx| {
                cx.stop_propagation();
                drag.set_drag_offset(offset);
                // 不报 `set_preview_size`：库报的是它那块牌子的 96×30，而本项目的预览宽由文字
                // 自适应，起手时量不出来。这个值只喂给落点占位块的飞入起点，留默认零尺寸。
                cx.new(|_| TabDragPreview {
                    panel: panel.clone(),
                })
            })
        })
        .when(group.is_droppable(), |this| {
            let group = group.clone();
            this.on_drop(
                move |drag: &gpui_kit::component::dock::DragPanel, window, cx| {
                    group.drop_panel(drag.clone(), Some(ix), true, window, cx);
                },
            )
        })
        .when(group.is_droppable(), |this| {
            let group = group.clone();
            this.on_drop(
                move |item: &gpui_kit::component::dock::AnyDrag, window, cx| {
                    group.drop_item(item.clone(), None, window, cx);
                },
            )
        })
        .test_support()
        .into_any_element()
}

/// 标题带上的文字：面板标题，转不出本项目句柄时退回注册名。
///
/// 这条退路是 `PanelHandle::of` 的文档指定的——面板没经过 `panel_handle` 包过时，
/// `BasePanelView::panel_name` 是唯一不欠作者解释的取值。
fn header_title(panel: &Arc<dyn BasePanelView>, window: &mut Window, cx: &mut App) -> AnyElement {
    match PanelHandle::of(panel) {
        Some(handle) => handle.title(window, cx),
        None => SharedString::from(panel.panel_name(cx)).into_any_element(),
    }
}

/// 标签上的文字：先 `Panel::tab_name`，没有再退回面板标题。与库的取值顺序一致。
fn tab_label(panel: &Arc<dyn BasePanelView>, window: &mut Window, cx: &mut App) -> AnyElement {
    match PanelHandle::of(panel) {
        Some(handle) => match handle.tab_name(cx) {
            Some(name) => name.into_any_element(),
            None => handle.title(window, cx),
        },
        None => SharedString::from(panel.panel_name(cx)).into_any_element(),
    }
}

/// 拖标签时跟着光标的那块牌子。
///
/// 库在这条接缝上留了自己的 `DragPanelPreview`，但它的字段私有、没有公开构造器，接管之后
/// 拿不到——而那块牌子本身（96×30 + 圆角 + 0.75 透明度）是 gpui-kit 的发明，不是 CLion 的
/// 样子。这里按 IntelliJ 的做法画：拖曳图像就是标签本来的样子（`JBTabs` 拖的是 tab rect 的
/// 快照），所以用面板头同款字号、同款底色、同款左右内缩，宽度由文字定。
/// 圆角与描边没有出处，一律不加（PLAN §2.5 缺口清单已记这条）。
struct TabDragPreview {
    panel: Arc<dyn BasePanelView>,
}

impl Render for TabDragPreview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // 先取文字再读令牌：`header` 借 `cx`，而 `tab_label` 要 `&mut cx`，顺序反过来编译不过。
        let label = tab_label(&self.panel, window, cx);
        let tokens = crate::theme::header(cx, window.is_window_active()).clone();
        div()
            .id("panel-header-drag")
            .flex()
            .items_center()
            .h(tokens.height)
            .pl(tokens.tab_insets.left)
            .pr(tokens.tab_insets.right)
            .bg(tokens.background)
            .text_size(tokens.font_size)
            .text_color(tokens.foreground)
            .child(label)
    }
}

/// 头部那条底线粗 1 像素。出处是绘制点而不是主题键：`UIUtil.drawHeader:1489` 画的是
/// `LinePainter2D.paint(g, x, height - 1, width, height - 1)`——单像素线在一倍缩放下就是一行，
/// Java2D 侧没有"header 边框宽度"这类可配键。
const HAIRLINE: Pixels = px(1.);

/// 带的最后一行。画不画由 [`draws_bottom_line`] 决定；颜色是 `ToolWindow.Header.borderColor`。
fn bottom_line(tokens: &Header) -> impl IntoElement {
    div()
        .id(HEADER_LINE_ID)
        .absolute()
        .left_0()
        .bottom_0()
        .w_full()
        .h(HAIRLINE)
        .bg(tokens.border)
        .test_support()
}

/// 这块标签组落在哪块区域。`NodeId` 是全局分配而不是每棵树各一套，所以逐棵树问一遍就能定，
/// 与库里那句私有的 `placement_of_node`（`dock_area.rs:1448-1456`）同法。
fn anchor_of(area: &WeakEntity<DockArea>, node: NodeId, cx: &App) -> Option<DockPlacement> {
    let entity = area.upgrade()?;
    let area = entity.read(cx);
    [
        DockPlacement::Bottom,
        DockPlacement::Left,
        DockPlacement::Right,
        DockPlacement::Center,
    ]
    .into_iter()
    .find(|&placement| {
        area.layout(placement)
            .is_some_and(|tree| tree.find_node(node).is_some())
    })
}

/// 面板头那条底线画不画。出处是 `ToolWindowHeader.paintComponent:342-353`——新 UI 下
/// `drawBottomLine = anchor == BOTTOM || (contentUiType == TABBED && contentManager.contentCount > 1)
/// || toolWindow.hasTopToolbar() || scrolled`，还能被选中内容的 `HideHeaderBottomLine` 一票否决。
///
/// M4 对应得上的只有前两条：`hasTopToolbar()` 与 `SCROLLED_STATE` 是"内容自带工具条 / 内容已滚动"
/// 这两个我们还没有的概念，按不成立处理；`HideHeaderBottomLine` 只能把真改成假，不接它不会多出线条。
/// 中心区**不走**这道门：`ToolWindowHeader` 只管工具窗口，而编辑区那条带的下沿在 CLion 无损图里
/// 量得到线（PLAN §2.5 切片 6b 对旧实测的那处更正正是靠这条线认出来的）。查不到归属（`None`）
/// 同样维持画线，也就是改动前的行为——宁可保留一处存疑的描边，也不要未经取证的删除。
fn draws_bottom_line(anchor: Option<DockPlacement>, visible: usize) -> bool {
    match anchor {
        Some(DockPlacement::Bottom) => true,
        Some(DockPlacement::Left) | Some(DockPlacement::Right) => visible > 1,
        Some(DockPlacement::Center) | None => true,
    }
}

/// 面板头那条带的元素 id，测试与外层都按这个名字找它。
pub const HEADER_ID: &str = "panel-header";
/// 带的最后一行那条底线。有条件才存在，所以"元素在不在"就是平台那句 `drawBottomLine` 的投影。
pub const HEADER_LINE_ID: &str = "panel-header-bottom-line";
/// 单面板时的标题文字。
pub const HEADER_TITLE_ID: &str = "panel-header-title";
/// 下划线：选中态标签底部那条 3 高的圆角带，第 `ix` 格是 `(id, ix)`——未选中的格子没有这个元素。
pub const HEADER_UNDERLINE_ID: &str = "panel-header-underline";
/// 标签格子：第 `ix` 格是 `(TAB_ID, ix)`。
pub const TAB_ID: &str = "panel-header-tab";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dock::panels;
    use gpui_kit::component::dock::{DockArea, DockLayout, DockSkin};
    use gpui_kit::test::TestWindowExt;
    use gpui_kit::{
        AnyWindowHandle, Context, Entity, ParentElement, Render, Styled, TestAppContext, px, size,
    };

    /// 只装停靠区的最小窗口。生产入口是 `Workspace`，但它要读存档、建 OS 窗口，
    /// 渲染契约只需要"一个戴着本皮肤的 DockArea 在窗口里画过一帧"。
    struct Harness {
        area: Entity<DockArea>,
    }

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(self.area.clone())
        }
    }

    /// 开一扇 900×600 的无头窗口，把 `kinds` 排进**指定区域**的一个标签组。
    ///
    /// 底线那条契约按区域分叉（`anchor == BOTTOM` 是第一条件），所以夹具必须能把面板放进
    /// 左栏、右栏和下栏，而不只是中心区。`set_dock` 自己会把 `Center` 转给 `set_center`。
    fn open_in(
        cx: &mut TestAppContext,
        placement: DockPlacement,
        kinds: &[panels::PanelKind],
    ) -> AnyWindowHandle {
        cx.update(crate::app::init);
        let mut area = None;
        let window = cx.open_window(size(px(900.), px(600.)), |window, cx| {
            let this = cx.new(|cx| {
                let skin = DockSkin::new(cx);
                let weak = cx.weak_entity();
                DockArea::new(
                    "main",
                    Some(crate::dock::persistence::LAYOUT_VERSION),
                    window,
                    cx,
                )
                .with_renderer(Rc::new(KeyideDock::new(skin, weak)))
            });
            let layout = kinds.iter().fold(DockLayout::tabs(), |layout, kind| {
                layout.panel_view(panels::handle(*kind, cx), cx)
            });
            this.update(cx, |this, cx| this.set_dock(placement, layout, window, cx));
            area = Some(this);
            Harness {
                area: area.take().expect("上面刚建好"),
            }
        });
        window.into()
    }

    /// 面板放进中心区，其余同 [`open_in`]。
    fn open(cx: &mut TestAppContext, kinds: &[panels::PanelKind]) -> AnyWindowHandle {
        open_in(cx, DockPlacement::Center, kinds)
    }

    #[gpui_kit::test]
    fn the_header_band_takes_the_theme_height_not_the_library_thirty(cx: &mut TestAppContext) {
        let handle = open(cx, &[panels::PanelKind::Project]);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let want = f32::from(crate::theme::header(cx, window.is_window_active()).height);
            let band = f32::from(window.find(HEADER_ID).bounds().size.height);
            assert_eq!(band, want, "面板头高度该来自令牌，而不是库内写死的 30");
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn the_title_starts_at_the_header_label_inset(cx: &mut TestAppContext) {
        let handle = open(cx, &[panels::PanelKind::Project]);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let want = f32::from(
                crate::theme::header(cx, window.is_window_active())
                    .label_insets
                    .left,
            );
            let band = window.find(HEADER_ID).bounds();
            let title = window.find(HEADER_TITLE_ID).bounds();
            // 实测锚点：CLion 的「项目」文字起点 x53 = 竖条 41 + 12，也就是带内 12。
            assert_eq!(
                f32::from(title.origin.x - band.origin.x),
                want,
                "标题起点的内缩该读 ToolWindow.Header.labelLeftRightInsets"
            );
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn two_panels_turn_the_band_into_tabs_with_an_underlined_selection(cx: &mut TestAppContext) {
        let handle = open(cx, &[panels::PanelKind::Project, panels::PanelKind::Commit]);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let tokens = crate::theme::header(cx, window.is_window_active()).clone();
            let band = window.find(HEADER_ID).bounds();
            let first = window.find((TAB_ID, 0usize)).bounds();
            let second = window.find((TAB_ID, 1usize)).bounds();
            let line = window.find((HEADER_UNDERLINE_ID, 0usize)).bounds();

            assert_eq!(
                f32::from(line.size.height),
                f32::from(tokens.underline_height)
            );
            // 线在整格底沿、与整格同宽：`underlineRectangle` 用的是 tab rect 的 x 与 width。
            assert_eq!(
                f32::from(line.origin.y + line.size.height),
                f32::from(first.origin.y + first.size.height)
            );
            assert_eq!(f32::from(line.size.width), f32::from(first.size.width));
            // 两格不重叠，所以"线贴第一格左沿"就等于"选中态落在第一格"——这同时锁住了
            // 默认布局里显出来的是先入组的那块面板。
            assert_eq!(f32::from(line.origin.x), f32::from(first.origin.x));
            assert_eq!(f32::from(first.origin.x), f32::from(band.origin.x));
            assert!(
                f32::from(second.origin.x) > f32::from(first.origin.x),
                "第二格没有排在第一格右边"
            );
            // 只有选中那一格有线：`JBDefaultTabPainter.paintSelectedTab` 才会调
            // `paintUnderline`（:62-71），未选中的格子压根不画。下划线的 id 带格序就是为这条断言。
            assert!(
                window.try_find((HEADER_UNDERLINE_ID, 1usize)).is_none(),
                "未选中的标签也画了下划线"
            );
            // 文字内缩不缩线：格子比线宽出左右两份 `HeaderTab.leftRightInsets` 里的文字部分。
            assert!(
                f32::from(first.size.width) > f32::from(tokens.tab_insets.left),
                "标签格子连内缩都放不下"
            );
        })
        .unwrap();
    }

    #[test]
    fn the_gate_keeps_only_the_two_conditions_m4_can_model() {
        // 四条件里 M4 只对应得上前两条：`anchor == BOTTOM` 与 `TABBED && contentCount > 1`。
        // 逐条摆开，是为了让"把门写成恒真/恒假"这种变异有地方咬。
        assert!(draws_bottom_line(Some(DockPlacement::Bottom), 1));
        assert!(draws_bottom_line(Some(DockPlacement::Left), 2));
        assert!(draws_bottom_line(Some(DockPlacement::Right), 3));
        assert!(!draws_bottom_line(Some(DockPlacement::Right), 1));
        assert!(!draws_bottom_line(Some(DockPlacement::Left), 0));
        // 中心区不是工具窗口；查不到归属维持改动前的行为。
        assert!(draws_bottom_line(Some(DockPlacement::Center), 1));
        assert!(draws_bottom_line(None, 1));
    }

    /// 底线落在带的最后一行：贴底、满宽、1 像素高。这几条断言同时钉住"线改成元素"之后
    /// 内容区仍是上面 40 行——带高与下划线锚点由另两条测试守。
    fn assert_line_hugs_the_band_bottom(window: &gpui_kit::Window) {
        let band = window.find(HEADER_ID).bounds();
        let line = window.find(HEADER_LINE_ID).bounds();
        assert_eq!(
            f32::from(line.size.height),
            1.,
            "底线宽出一行就不再是 hairline"
        );
        assert_eq!(f32::from(line.origin.x), f32::from(band.origin.x));
        assert_eq!(f32::from(line.size.width), f32::from(band.size.width));
        assert_eq!(
            f32::from(line.origin.y + line.size.height),
            f32::from(band.origin.y + band.size.height),
            "底线没有贴在带的下沿"
        );
    }

    #[gpui_kit::test]
    fn a_single_panel_in_a_side_dock_draws_no_bottom_line(cx: &mut TestAppContext) {
        // 平台把 `drawBottomLine` 收成四条 OR（`ToolWindowHeader.paintComponent:342-353`）：
        // 右栏这一块既不是 BOTTOM、组里又只有一块内容，另两条 M4 还没有概念 ⇒ 一条都不成立。
        // CLion 无损图同结论：带下沿连续多列零墨迹（PLAN §2.5「CLion 无损复核」那张表的
        // "头部下沿有无描边"行）。关掉线只换掉最后一行的颜色，带高必须不动。
        let handle = open_in(cx, DockPlacement::Right, &[panels::PanelKind::Targets]);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let want = f32::from(crate::theme::header(cx, window.is_window_active()).height);
            let band = f32::from(window.find(HEADER_ID).bounds().size.height);
            assert_eq!(band, want, "少画一条线不该把带子撑矮或长高");
            assert!(
                window.try_find(HEADER_LINE_ID).is_none(),
                "侧栏单面板画了平台条件下不成立的底线"
            );
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn a_tabbed_group_in_a_side_dock_draws_the_bottom_line(cx: &mut TestAppContext) {
        // 第二条件：`contentUiType == TABBED && contentCount > 1`。两块面板进同一组就成立。
        let handle = open_in(
            cx,
            DockPlacement::Left,
            &[panels::PanelKind::Project, panels::PanelKind::Commit],
        );
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert_line_hugs_the_band_bottom(window);
            // 内容区让出最后一行：改成"覆盖式的一行"之后，标签格仍然只占上面 40 行，
            // 这条带子的下划线锚点才与切片 6 逐像素验过的 y80..82 保持同一个口径。
            let band = window.find(HEADER_ID).bounds();
            let tab = window.find((TAB_ID, 0usize)).bounds();
            assert_eq!(
                f32::from(tab.origin.y + tab.size.height),
                f32::from(band.origin.y + band.size.height) - 1.,
                "标签盖住了底线那一行"
            );
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn the_bottom_dock_draws_the_bottom_line_even_with_one_panel(cx: &mut TestAppContext) {
        // 第一条件：`toolWindow.anchor == ToolWindowAnchor.BOTTOM`，它单独就够，不看内容数。
        let handle = open_in(cx, DockPlacement::Bottom, &[panels::PanelKind::Build]);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert_line_hugs_the_band_bottom(window);
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn a_dropped_in_theme_moves_the_band_without_recompiling(cx: &mut TestAppContext) {
        // PLAN §5 的验收点：41 这条线归数据不归代码。同名主题的 `components` 会盖在内置那份
        // 之上解析（`loader::load_file` 传 `builtin_section()` 当回退作用域），所以这里只写
        // 一条键也解得开——其余令牌照旧，画面只跟着动这一条。
        let dir = std::env::temp_dir().join(format!("keyide-header-band-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("taller.json"),
            r#"{"name":"CLion Islands","themes":[{"name":"CLion Islands Dark","mode":"dark",
                 "ide":{"components":{"ToolWindow.Header.height":"64"}}}]}"#,
        )
        .unwrap();

        let handle = open(cx, &[panels::PanelKind::Project]);
        let failures = cx.update(|cx| crate::theme::install(&dir, cx));
        assert!(
            failures.is_empty(),
            "塞进去的应当是一份合法主题: {failures:?}"
        );

        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let band = f32::from(window.find(HEADER_ID).bounds().size.height);
            assert_eq!(band, 64., "只改 JSON 不改代码，带高就该跟着动");
        })
        .unwrap();

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
