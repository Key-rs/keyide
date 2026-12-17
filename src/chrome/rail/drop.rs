//! 竖条拖拽预览：DropPlaceholder 的插入位置、蓝色分隔线、30×30 填充与 1px 虚线框。

use gpui_kit::{IntoElement, ParentElement as _, Styled as _, div, px};

use super::Slot;
use crate::dock::dnd;
use crate::theme::{DragPreview, Stripe};

/// 把拖拽占位格插进当前竖条序列：侧边竖条按主组/split 组与分隔线边界定位，
/// 底部固定分区只插在自身组内；分隔线在拖拽态保留并由 `section` 染成蓝色。
pub(super) fn with_drop_preview(
    mut slots: Vec<Slot>,
    target: dnd::DropTarget,
    fixed_split: Option<bool>,
) -> Vec<Slot> {
    if fixed_split.is_some() {
        let count = slots
            .iter()
            .filter(|slot| matches!(slot, Slot::Panel(_)))
            .count();
        let at = (target.order as usize).min(count);
        slots.insert(at, Slot::DropPlaceholder);
        return slots;
    }
    let has_separator = slots.iter().any(|slot| matches!(slot, Slot::Separator));
    if target.is_split {
        if !has_separator {
            slots.push(Slot::Separator);
        }
        let start = slots
            .iter()
            .position(|slot| matches!(slot, Slot::Separator))
            .map_or(slots.len(), |index| index + 1);
        let count = slots[start..]
            .iter()
            .filter(|slot| matches!(slot, Slot::Panel(_)))
            .count();
        let at = start + (target.order as usize).min(count);
        slots.insert(at, Slot::DropPlaceholder);
    } else {
        let boundary = slots
            .iter()
            .position(|slot| matches!(slot, Slot::Separator))
            .unwrap_or(slots.len());
        let count = slots[..boundary]
            .iter()
            .filter(|slot| matches!(slot, Slot::Panel(_)))
            .count();
        let at = (target.order as usize).min(count);
        slots.insert(at, Slot::DropPlaceholder);
        if !has_separator {
            slots.push(Slot::Separator);
        }
    }
    slots
}

/// 一格分隔线：盒宽吃满竖条、盒高取 `separator-box-height`，线段 24×1 在盒内居中。
///
/// 居中跟平台算法等价：源码是 `padding.left + (paintAreaWidth - 24) / 2`，而左右 padding 相等，
/// 所以在整盒里居中得到的仍是 x8.5..32.5（实测 x8..31，PLAN §2.5 第 6 档）。
pub(super) fn separator(rail: &Stripe, active: bool, drag: &DragPreview) -> impl IntoElement {
    div()
        .w(rail.width)
        .h(rail.separator_box_height)
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .w(rail.separator_width)
                .h(rail.separator_height)
                .bg(if active {
                    drag.rail_separator
                } else {
                    rail.separator
                }),
        )
}

/// 竖条上的图标落点预览：30×30 圆角块填 `buttonDropBackground`；侧边竖条（有分隔线）
/// 额外画 1px 蓝色虚线框，底部固定分区只画填充，跟 CLion `AbstractDroppableStripe.paintComponent` 一致。
pub(super) fn drop_placeholder_cell(
    rail: &Stripe,
    drag: &DragPreview,
    dashed: bool,
) -> impl IntoElement {
    let fill = div()
        .absolute()
        .top(rail.highlight_inset)
        .left(rail.highlight_inset)
        .w(rail.highlight_size)
        .h(rail.highlight_size)
        .rounded(rail.highlight_radius)
        .bg(drag.slot_background);
    let cell = div()
        .w(rail.width)
        .h(rail.cell_height)
        .relative()
        .child(fill);
    if dashed {
        cell.child(dashed_outline(rail, drag))
    } else {
        cell
    }
}

/// CLion 用 `BasicStroke(1f, CAP_SQUARE, ..., floatArrayOf(4f, 4f))` 画 30×30 方框：
/// 方头让每段虚线实际占 5px、间隔 3px，框线从填充块左上各偏移 1px 起笔。
/// GPUI 的 `border_dashed` 在当前窗口后端不落像素，所以这里按实测像素手工铺 1px 段。
fn dashed_outline(rail: &Stripe, drag: &DragPreview) -> impl IntoElement {
    let color = drag.slot_border;
    let lw = drag.slot_border_width;
    let visible = drag.slot_dash_length + lw;
    let step = drag.slot_dash_length + drag.slot_dash_gap;
    let span = rail.highlight_size;
    let span_f = f32::from(span);
    let step_f = f32::from(step);
    let mut frame = div()
        .absolute()
        .left(rail.highlight_inset + lw)
        .top(rail.highlight_inset)
        .w(span + lw)
        .h(span + lw);
    let mut offset = 0.0f32;
    while offset < span_f {
        let top = px(offset);
        frame = frame
            .child(
                div()
                    .absolute()
                    .left(top)
                    .top_0()
                    .w(visible)
                    .h(lw)
                    .bg(color),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top(top)
                    .w(lw)
                    .h(visible)
                    .bg(color),
            )
            .child(
                div()
                    .absolute()
                    .left(span)
                    .top(top)
                    .w(lw)
                    .h(visible)
                    .bg(color),
            );
        offset += step_f;
    }
    // 底边与 CLion 一样从右往左落笔：最后一段贴住右边线，左侧空出半拍。
    let mut bottom = step_f / 4.0;
    while bottom < span_f {
        frame = frame.child(
            div()
                .absolute()
                .left(px(bottom))
                .top(span)
                .w(visible)
                .h(lw)
                .bg(color),
        );
        bottom += step_f;
    }
    frame
}
