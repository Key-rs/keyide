use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::dock::{
    BasePanelView, DockArea, DockPlacement, NodeId, PanelHandle, TabGroupContext,
};
use gpui_kit::component::{Icon, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Empty, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    WeakEntity, Window, div, px,
};

use crate::theme::Header;

/// 面板头右侧 `⋮`（更多）与 `−`（隐藏）：CLion 2026.3 `expui/actions/moreVertical_dark.svg` / `expui/actions/minimize_dark.svg`。
const MORE_VERTICAL_ICON: &[u8] = include_bytes!("../../../assets/icons/moreVertical_dark.svg");
const MINIMIZE_ICON: &[u8] = include_bytes!("../../../assets/icons/minimize_dark.svg");

/// Islands 圆角 10px 的四个反角遮罩（GPUI 的 `overflow_hidden` 只做矩形裁剪，
/// 不会按圆角裁剪子树；在角上盖一块窗口底色的反圆角 SVG，露出岛内内容）。
pub(super) const CORNER_TL: &[u8] = br##"<svg width="10" height="10" viewBox="0 0 10 10" xmlns="http://www.w3.org/2000/svg"><path d="M0 0 H10 A10 10 0 0 0 0 10 Z" fill="#000000"/></svg>"##;
pub(super) const CORNER_TR: &[u8] = br##"<svg width="10" height="10" viewBox="0 0 10 10" xmlns="http://www.w3.org/2000/svg"><path d="M10 0 V10 A10 10 0 0 0 0 0 Z" fill="#000000"/></svg>"##;
pub(super) const CORNER_BR: &[u8] = br##"<svg width="10" height="10" viewBox="0 0 10 10" xmlns="http://www.w3.org/2000/svg"><path d="M10 10 H0 A10 10 0 0 0 10 0 Z" fill="#000000"/></svg>"##;
pub(super) const CORNER_BL: &[u8] = br##"<svg width="10" height="10" viewBox="0 0 10 10" xmlns="http://www.w3.org/2000/svg"><path d="M0 10 V0 A10 10 0 0 0 10 10 Z" fill="#000000"/></svg>"##;

pub(super) fn render_tab_bar(
    area: &WeakEntity<DockArea>,
    group: &TabGroupContext,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let tokens = crate::theme::header(cx).clone();
    let action_fg = crate::theme::stripe(cx).icon;
    let visible: Vec<usize> = group
        .panels()
        .iter()
        .enumerate()
        .filter(|(_, panel)| panel.visible(cx))
        .map(|(ix, _)| ix)
        .collect();
    let anchor = anchor_of(area, group.node(), cx);
    let group = Rc::new(group.clone());

    let radius = crate::theme::chrome(cx).island_radius;
    let window_bg = crate::theme::title_bar(cx).background;
    let band = div()
        .id(HEADER_ID)
        .relative()
        .w_full()
        .h(tokens.height)
        .flex()
        .items_center()
        .bg(tokens.background)
        .pb(HAIRLINE);
    let band = if draws_bottom_line(anchor, visible.len()) {
        band.child(bottom_line(&tokens))
    } else {
        band
    };

    match visible.as_slice() {
        [] => Empty.into_any_element(),
        [ix] => {
            if PanelHandle::of(&group.panels()[*ix]).is_some_and(|handle| !handle.title_bar(cx)) {
                return Empty.into_any_element();
            }
            let panel = group.panels()[*ix].clone();
            let actions = header_actions(&group, &tokens, action_fg);
            band.pl(tokens.label_insets.left)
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
                .child(actions)
                .child(corner_mask(CORNER_TL, radius, window_bg, true, true))
                .child(corner_mask(CORNER_TR, radius, window_bg, true, false))
                .test_support()
                .into_any_element()
        }
        _ => {
            let actions = header_actions(&group, &tokens, action_fg);
            band.pl(tokens.tab_left)
                .gap(tokens.tab_gap)
                .children(
                    visible
                        .iter()
                        .map(|&ix| tab(&group, ix, &tokens, window, cx)),
                )
                .child(actions)
                .child(corner_mask(CORNER_TL, radius, window_bg, true, true))
                .child(corner_mask(CORNER_TR, radius, window_bg, true, false))
                .test_support()
                .into_any_element()
        }
    }
}

/// 标签条里的一格。
///
/// **不画下划线**：新 UI 的标签绘制器是 `IslandsTabPainter`，它的 `paintUnderline` 是空函数
/// （`IslandsTabPainter.kt:152-153`），选中标签只画圆角矩形填充加描边（`:170-201`）；会画线的
/// `JBDefaultTabPainter.paintUnderline`（`:73-86`）只有旧 UI 走得到。实测印证：CLion 无损图里
/// `#4A88C7` 在面板头带零命中。所以 `ToolWindow.HeaderTab.underlineColor` /
/// `.inactiveUnderlineColor` / `.underlineHeight` / `.underlineArc` 四个键在本主题一个像素都不画，
/// 出处与判据见 PLAN 缺口 15。
///
/// 拖拽照库的接线重新接一遍（`is_draggable` 这道守卫在 `TabGroupContext::drag_panel` 之外，
/// 忘了问就会把"无处可去"的组画成可拖），但**不接**库的 drag-over 描边：那条蓝色 2 像素边框
/// 读的是 `cx.theme().drag_border`，CLion 悬停时是什么样子还没取证，宁可没有反馈也不造。
pub(super) fn tab(
    group: &Rc<TabGroupContext>,
    ix: usize,
    tokens: &Header,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let panel = group.panels()[ix].clone();
    let selected = group.active_ix() == ix;
    let drag = group
        .is_draggable()
        .then(|| group.drag_panel(ix, cx))
        .flatten();

    div()
        .id((TAB_ID, ix))
        .relative()
        .h(tokens.tab_height)
        .flex()
        .items_center()
        .px(tokens.tab_padding)
        .rounded(tokens.tab_radius)
        .border_1()
        .border_color(Hsla::transparent_black())
        .when(selected, |this| {
            this.bg(tokens.tab_selected_bg)
                .border_color(tokens.tab_selected_border)
        })
        .when(!selected, |this| {
            this.hover(|this| this.bg(tokens.tab_hover))
        })
        .text_size(tokens.font_size)
        .text_color(tokens.foreground)
        .cursor_pointer()
        .overflow_hidden()
        .whitespace_nowrap()
        .child(tab_label(&panel, window, cx))
        .on_click({
            let group = group.clone();
            move |_, window, cx| group.select_tab(ix, window, cx)
        })
        .when_some(drag.clone(), |this, drag| {
            let panel = panel.clone();
            this.on_drag(drag, move |drag, offset, _, cx| {
                cx.stop_propagation();
                drag.set_drag_offset(offset);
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

pub(super) fn group_has_header(group: &TabGroupContext, cx: &App) -> bool {
    let visible: Vec<_> = group
        .panels()
        .iter()
        .filter(|panel| panel.visible(cx))
        .collect();
    match visible.as_slice() {
        [] => false,
        [panel] => PanelHandle::of(panel).is_none_or(|handle| handle.title_bar(cx)),
        _ => true,
    }
}

pub(super) fn corner_mask(
    icon: &'static [u8],
    radius: Pixels,
    color: Hsla,
    top: bool,
    left: bool,
) -> AnyElement {
    let icon = Icon::default()
        .data(icon)
        .with_size(radius)
        .text_color(color)
        .absolute();
    let icon = if top { icon.top_0() } else { icon.bottom_0() };
    let icon = if left { icon.left_0() } else { icon.right_0() };
    icon.into_any_element()
}

/// 面板头右侧动作：`⋮` 与 `−`（隐藏当前面板）。布局按 CLion 2026.3 截图实测：
/// 两个 24×24 的图标盒、间距 4、右侧留 8（均复用 `tab-*` 令牌）。
pub(super) fn header_actions(
    group: &Rc<TabGroupContext>,
    tokens: &Header,
    foreground: Hsla,
) -> AnyElement {
    let action_box = tokens.tab_height - tokens.tab_gap;
    let hover = tokens.tab_hover;
    let group_for_hide = group.clone();
    let hide = div()
        .id(HEADER_HIDE_ID)
        .aria_label("隐藏面板")
        .test_support()
        .size(action_box)
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .cursor_pointer()
        .hover(move |this| this.bg(hover))
        .on_click(move |_, window, cx| {
            let Some(panel) = group_for_hide.active_panel() else {
                return;
            };
            let id = panel.panel_id(cx);
            group_for_hide.close(id, window, cx);
        })
        .child(
            Icon::default()
                .data(MINIMIZE_ICON)
                .size(px(16.))
                .text_color(foreground),
        )
        .into_any_element();
    let more = div()
        .id(HEADER_MORE_ID)
        .aria_label("更多")
        .test_support()
        .size(action_box)
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .child(
            Icon::default()
                .data(MORE_VERTICAL_ICON)
                .size(px(16.))
                .text_color(foreground),
        )
        .into_any_element();
    div()
        .id(HEADER_ACTIONS_ID)
        .test_support()
        .ml_auto()
        .pr(tokens.tab_left)
        .flex()
        .items_center()
        .gap(tokens.tab_gap)
        .child(more)
        .child(hide)
        .into_any_element()
}

/// `BasePanelView::panel_name` 是唯一不欠作者解释的取值。
pub(super) fn header_title(
    panel: &Arc<dyn BasePanelView>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    match PanelHandle::of(panel) {
        Some(handle) => handle.title(window, cx),
        None => SharedString::from(panel.panel_name(cx)).into_any_element(),
    }
}

/// 标签上的文字：先 `Panel::tab_name`，没有再退回面板标题。与库的取值顺序一致。
pub(super) fn tab_label(
    panel: &Arc<dyn BasePanelView>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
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
        let tokens = crate::theme::header(cx).clone();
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
pub(super) fn bottom_line(tokens: &Header) -> impl IntoElement {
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
pub(super) fn anchor_of(
    area: &WeakEntity<DockArea>,
    node: NodeId,
    cx: &App,
) -> Option<DockPlacement> {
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
pub(super) fn draws_bottom_line(anchor: Option<DockPlacement>, visible: usize) -> bool {
    match anchor {
        Some(DockPlacement::Bottom) => true,
        Some(DockPlacement::Left) | Some(DockPlacement::Right) => visible > 1,
        Some(DockPlacement::Center) | None => true,
    }
}

/// 面板头那条带的元素 id，测试与外层都按这个名字找它。
pub const HEADER_ID: &str = "panel-header";
pub const HEADER_ACTIONS_ID: &str = "panel-header-actions";
pub const HEADER_MORE_ID: &str = "panel-header-more";
pub const HEADER_HIDE_ID: &str = "panel-header-hide";
/// 带的最后一行那条底线。有条件才存在，所以"元素在不在"就是平台那句 `drawBottomLine` 的投影。
pub const HEADER_LINE_ID: &str = "panel-header-bottom-line";
/// 单面板时的标题文字。
pub const HEADER_TITLE_ID: &str = "panel-header-title";
/// 下划线的 id。新 UI 不画下划线（`IslandsTabPainter.paintUnderline` 是空函数），生产代码
/// 不再挂这个元素；id 留着是给测试断言"选中格里没有冒出一条线"用的挂钩，别当成活键。
/// 只给测试用，所以 `cfg(test)` 门起来——生产构建里它没有出处，留着就是死码。
#[cfg(test)]
pub const HEADER_UNDERLINE_ID: &str = "panel-header-underline";
/// 标签格子：第 `ix` 格是 `(TAB_ID, ix)`。
pub const TAB_ID: &str = "panel-header-tab";
