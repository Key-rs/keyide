//! 竖条拖拽预览：DropPlaceholder 的插入位置、蓝色分隔线、30×30 填充与 1px 虚线框。

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::dock::{DockArea, DockPlacement};
use gpui_kit::{
    Bounds, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Point, Styled as _,
    div, point, px, size,
};

use super::Slot;
use crate::design::{DragPreview, Stripe};
use crate::tool_windows::dock::dnd;
use crate::tool_windows::layout::dock_size_for;

/// Geometry of the same rows the rail renders, before inserting the drag slot.
#[derive(Clone, Copy)]
pub(super) struct RailDropLayout {
    side: DockPlacement,
    primary_rows: usize,
    split_rows: usize,
    bottom_rows: usize,
    bottom_extra_rows: u8,
    cell: Pixels,
    separator: Pixels,
    island_gap: Pixels,
    preview_in_primary: bool,
}

impl RailDropLayout {
    pub(super) fn new(
        side: DockPlacement,
        side_slots: &[Slot],
        bottom_rows: usize,
        bottom_extra_rows: u8,
        rail: &Stripe,
        island_gap: Pixels,
        preview_in_primary: bool,
    ) -> Self {
        let primary_rows = side_slots
            .iter()
            .take_while(|slot| **slot != Slot::Separator)
            .count();
        let split_rows = side_slots.len().saturating_sub(primary_rows + 1);
        Self {
            side,
            primary_rows,
            split_rows,
            bottom_rows,
            bottom_extra_rows,
            cell: rail.cell_height,
            separator: rail.separator_box_height,
            island_gap,
            preview_in_primary,
        }
    }

    pub(super) fn target(
        self,
        rail: Bounds<Pixels>,
        pointer: Point<Pixels>,
        dock: &DockArea,
    ) -> Option<(dnd::DropTarget, Option<Bounds<Pixels>>)> {
        if !rail.contains(&pointer) {
            return None;
        }
        let dock_bounds = dock.bounds();
        let content = dock_bounds.size;
        let bottom_height = dock
            .dock_size(DockPlacement::Bottom)
            .unwrap_or_else(|| dock_size_for(DockPlacement::Bottom, content))
            .min(content.height);
        let bottom_rows_height =
            self.cell * (self.bottom_rows + usize::from(self.bottom_extra_rows)) as f32;
        let y = pointer.y - rail.origin.y;
        // The dock's extent includes its leading island gap; the drop target
        // starts at the panel edge, where the highlight actually begins.
        let bottom_panel_height = (bottom_height - self.island_gap).max(px(0.));
        let bottom_top = dock_bounds.origin.y + content.height - bottom_panel_height;
        let rows_top = rail.size.height - bottom_rows_height;
        let on_right = self.side == DockPlacement::Right;
        let (anchor, is_split, order) = if pointer.y >= bottom_top || y >= rows_top {
            (
                DockPlacement::Bottom,
                on_right,
                self.slot(y - rows_top, self.bottom_rows),
            )
        } else {
            let primary_height = self.cell * self.primary_rows as f32;
            // A primary preview inserts a row before the blue separator. Compare with
            // the line the user actually sees, not the middle of the whole rail.
            let separator_top = primary_height
                + if self.preview_in_primary {
                    self.cell
                } else {
                    px(0.)
                };
            let is_split = y >= separator_top + self.separator / 2.;
            let order = if is_split {
                self.slot(y - separator_top - self.separator, self.split_rows)
            } else {
                self.slot(y, self.primary_rows)
            };
            (self.side, is_split, order)
        };
        let target = dnd::DropTarget {
            anchor,
            is_split,
            order,
        };
        let unopened_bounds = (!dock.is_dock_open(anchor)).then(|| {
            let dock_left = dock_bounds.origin.x;
            if anchor == DockPlacement::Bottom {
                let half = content.width / 2.;
                Bounds::new(
                    point(dock_left + if is_split { half } else { px(0.) }, bottom_top),
                    size(half, bottom_panel_height),
                )
            } else {
                let width = dock
                    .dock_size(anchor)
                    .unwrap_or_else(|| dock_size_for(anchor, content));
                let height =
                    if dock.is_dock_open(DockPlacement::Bottom) && dock.bottom_dock_spans_sides() {
                        content.height - bottom_height
                    } else {
                        content.height
                    } / 2.;
                let x = if on_right {
                    dock_left + content.width - width
                } else {
                    dock_left
                };
                Bounds::new(
                    point(
                        x,
                        dock_bounds.origin.y + if is_split { height } else { px(0.) },
                    ),
                    size(width, height),
                )
            }
        });
        Some((target, unopened_bounds))
    }

    fn slot(self, y: Pixels, rows: usize) -> u32 {
        ((y / self.cell + 0.5).max(0.) as usize).min(rows) as u32
    }
}

/// 把拖拽占位格插进当前竖条序列：侧边竖条按主组/split 组与分隔线边界定位，
/// 底部固定分区只插在自身组内；分隔线在拖拽态保留并由 `section` 染成蓝色。
pub fn with_drop_preview(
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
pub fn separator(rail: &Stripe, active: bool, drag: &DragPreview) -> impl IntoElement {
    let line = div()
        .w(rail.separator_width)
        .h(rail.separator_height)
        .bg(if active {
            drag.rail_separator
        } else {
            rail.separator
        });
    let line = if active {
        line.id("tool-window-drop-separator")
            .test_support()
            .into_any_element()
    } else {
        line.into_any_element()
    };
    div()
        .w(rail.width)
        .h(rail.separator_box_height)
        .flex()
        .items_center()
        .justify_center()
        .child(line)
}

/// 竖条上的图标落点预览：30×30 圆角块填 `buttonDropBackground`；侧边竖条（有分隔线）
/// 额外画 1px 蓝色虚线框，底部固定分区只画填充，跟 IDEA `AbstractDroppableStripe.paintComponent` 一致。
pub fn drop_placeholder_cell(rail: &Stripe, drag: &DragPreview, dashed: bool) -> impl IntoElement {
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

/// IDEA 用 `BasicStroke(1f, CAP_SQUARE, ..., floatArrayOf(4f, 4f))` 画 30×30 方框：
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
    // 底边与 IDEA 一样从右往左落笔：最后一段贴住右边线，左侧空出半拍。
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
