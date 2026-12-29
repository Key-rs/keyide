//! 拖拽预览渲染：图标缩略图、目标区域填充与“移至 …”提示框。

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::Icon;
use gpui_kit::component::dock::DockPlacement;
use gpui_kit::{
    AnyElement, App, Bounds, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    Point, ReadGlobal as _, Render, Size, StatefulInteractiveElement as _, Styled as _, Window,
    div, px,
};

use super::{DropTarget, drag_offset, feedback, target_bounds};
use crate::panels::PanelName;
use crate::tool_windows::registry::Registry;

pub fn drop_label(target: DropTarget) -> &'static str {
    match (target.anchor, target.is_split) {
        (DockPlacement::Left, false) => "移至 左侧 顶部",
        (DockPlacement::Left, true) => "移至 左侧 底部",
        (DockPlacement::Right, false) => "移至 右侧 顶部",
        (DockPlacement::Right, true) => "移至 右侧 底部",
        (DockPlacement::Bottom, false) => "移至 底部 左侧",
        (DockPlacement::Bottom, true) => "移至 底部 右侧",
        (DockPlacement::Center, _) => "移至 编辑区",
    }
}

/// 拖动时跟着光标的图标缩略图。
pub struct ToolWindowDragPreview {
    name: PanelName,
}

impl ToolWindowDragPreview {
    pub fn new(name: PanelName) -> Self {
        Self { name }
    }
}

impl Render for ToolWindowDragPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (Some(drag), Some(stripe)) = (
            crate::design::current_drag(cx),
            crate::design::current_stripe(cx),
        ) else {
            return div().into_any_element();
        };
        let contribution = Registry::global(cx).find(self.name).cloned();
        let title = contribution
            .as_ref()
            .map_or_else(|| self.name.0.to_string(), |c| c.title.to_string());
        let icon = contribution
            .as_ref()
            .and_then(|contribution| contribution.icon)
            .map(|data| {
                Icon::default()
                    .data(data)
                    .size(stripe.icon_size)
                    .text_color(drag.thumbnail_foreground)
            });
        let card = div()
            .size(stripe.highlight_size)
            .flex()
            .items_center()
            .justify_center()
            .rounded(stripe.highlight_radius)
            .bg(drag.thumbnail_background)
            .opacity(drag.thumbnail_opacity);
        if let Some(icon) = icon {
            card.child(icon).into_any_element()
        } else {
            card.child(
                div()
                    .px(px(2.))
                    .text_size(px(11.))
                    .text_color(drag.thumbnail_foreground)
                    .child(title),
            )
            .into_any_element()
        }
    }
}

/// 目标区域半透明覆盖层。
pub fn region_highlight(cx: &App) -> Option<AnyElement> {
    let feedback = cx.try_global::<super::DragFeedback>()?.0?;
    let bounds = feedback
        .unopened_bounds
        .or_else(|| target_bounds(cx, feedback.target))?;
    let drag = crate::design::current_drag(cx)?;
    Some(
        div()
            .id("tool-window-drop-region")
            .test_support()
            .absolute()
            .left(bounds.origin.x)
            .top(bounds.origin.y)
            .w(bounds.size.width)
            .h(bounds.size.height)
            .bg(drag.area_background)
            .into_any_element(),
    )
}

/// 光标旁的“移至 …”提示框。
pub fn tooltip(cx: &App) -> Option<AnyElement> {
    let (target, position) = feedback(cx)?;
    let drag = crate::design::current_drag(cx)?;
    let stripe = crate::design::current_stripe(cx)?;
    let offset = drag_offset(cx);
    let preview = Bounds::new(
        Point::new(position.x - offset.x, position.y - offset.y),
        Size {
            width: stripe.highlight_size,
            height: stripe.highlight_size,
        },
    );
    let on_left = matches!(target.anchor, DockPlacement::Left)
        || (target.anchor == DockPlacement::Bottom && !target.is_split);
    let left = if on_left {
        preview.origin.x + preview.size.width + px(10.)
    } else {
        preview.origin.x - px(10.) - drag.tooltip_width
    };
    let top = preview.origin.y + (preview.size.height - drag.tooltip_height) / 2.0;
    let label = drop_label(target);
    Some(
        div()
            .id("tool-window-drop-tooltip")
            .aria_label(label)
            .test_support()
            .absolute()
            .left(left)
            .top(top)
            .w(drag.tooltip_width)
            .h(drag.tooltip_height)
            .flex()
            .items_center()
            .justify_center()
            .rounded(drag.tooltip_radius)
            .bg(drag.tooltip_background)
            .font_family(crate::design::current_ui_font(cx))
            .text_size(drag.tooltip_font_size)
            .text_color(drag.tooltip_foreground)
            .child(label)
            .into_any_element(),
    )
}
