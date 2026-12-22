//! 边缘竖条（工具窗口按钮条 / stripe）：左侧上组为左侧工具窗（主组+split），
//! 下组为底部主组；右侧上组为右侧工具窗，下组为底部 split 组。

use std::rc::Rc;

use gpui_kit::base::{A11yDisabledExt as _, TestSupportExt as _};
use gpui_kit::component::Disableable as _;
use gpui_kit::component::Icon;
use gpui_kit::component::Selectable as _;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants as _};
use gpui_kit::component::dock::{DockArea, DockPlacement};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, ClickEvent, Div, ElementId, Entity, Global, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, ReadGlobal as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, point, px,
};
use keyide_platform::ui::host::HostWindowId;

use crate::actions::builtin::FocusToolWindow;
use crate::design::{DragPreview, Stripe, button_icon_token, current_icon, current_ide_theme};
use crate::panels::PanelName;
use crate::tool_windows::dock::dnd::{self, ToolWindowDrag, ToolWindowDragPreview};
use crate::tool_windows::dock::layout_state as tool_windows;
use crate::tool_windows::dock::locator;
use crate::tool_windows::dock::window_id;
use crate::tool_windows::registry::Registry;

mod drop;
mod more;
pub use drop::{drop_placeholder_cell, separator, with_drop_preview};
pub use more::{RailMoreEvent, RailMoreItem, RailMoreMenu};

/// 竖条按钮可用性（禁用态）：宿主/产品可按条件禁用某个工具窗口按钮；未安装时全部可用。
pub trait RailAvailability: 'static {
    fn is_enabled(&self, name: PanelName, cx: &App) -> bool;
}

struct RailAvailabilityState(Option<Rc<dyn RailAvailability>>);

impl Global for RailAvailabilityState {}

/// 安装竖条按钮可用性提供者（覆盖已有）。
pub fn install_rail_availability(cx: &mut App, availability: Rc<dyn RailAvailability>) {
    cx.set_global(RailAvailabilityState(Some(availability)));
}

/// 清除竖条按钮可用性提供者（恢复全部可用）。
pub fn clear_rail_availability(cx: &mut App) {
    cx.set_global(RailAvailabilityState(None));
}

/// 该竖条面板当前是否可用（默认 true）。
pub fn rail_panel_enabled(name: PanelName, cx: &App) -> bool {
    cx.try_global::<RailAvailabilityState>()
        .and_then(|state| state.0.clone())
        .is_none_or(|availability| availability.is_enabled(name, cx))
}

fn slot_height(slot: &Slot, rail: &Stripe) -> Pixels {
    match slot {
        Slot::Separator => rail.separator_box_height,
        Slot::Panel(_) | Slot::DropPlaceholder => rail.cell_height,
    }
}

fn slots_height(slots: &[Slot], rail: &Stripe) -> Pixels {
    let mut height = px(0.);
    for slot in slots {
        height += slot_height(slot, rail);
    }
    height
}

/// 竖条溢出模型：总高超出可用高度时保留能放下的前段格子，预留一格给“更多”按钮，
/// 其余面板收入溢出列表（单一分隔线随之丢弃）。
pub fn layout_slots(
    slots: Vec<Slot>,
    available: Option<Pixels>,
    rail: &Stripe,
) -> (Vec<Slot>, Vec<PanelName>) {
    let Some(available) = available else {
        return (slots, Vec::new());
    };
    if slots_height(&slots, rail) <= available {
        return (slots, Vec::new());
    }
    let budget = available - rail.cell_height;
    if f32::from(budget) <= 0.0 {
        let hidden = slots
            .into_iter()
            .filter_map(|slot| match slot {
                Slot::Panel(name) => Some(name),
                Slot::Separator | Slot::DropPlaceholder => None,
            })
            .collect();
        return (Vec::new(), hidden);
    }
    let mut visible = Vec::new();
    let mut hidden = Vec::new();
    let mut used = px(0.);
    let mut overflowed = false;
    for slot in slots {
        let height = slot_height(&slot, rail);
        if !overflowed && used + height <= budget {
            used += height;
            visible.push(slot);
        } else {
            overflowed = true;
            if let Slot::Panel(name) = slot {
                hidden.push(name);
            }
        }
    }
    while matches!(visible.last(), Some(Slot::Separator)) {
        visible.pop();
    }
    (visible, hidden)
}

/// 左竖条：上组是左侧工具窗口（主组 + split 上下），下组是底部工具窗口主组。
pub fn left_rail(
    area: &Entity<DockArea>,
    more: &Entity<RailMoreMenu>,
    window: &Window,
    cx: &App,
) -> impl IntoElement {
    column(
        area,
        DockPlacement::Left,
        Some((DockPlacement::Bottom, false)),
        more,
        window,
        cx,
    )
}

/// 右竖条：上组是右侧工具窗口（主组 + split 上下），下组是底部工具窗口 split 组。
pub fn right_rail(
    area: &Entity<DockArea>,
    more: &Entity<RailMoreMenu>,
    window: &Window,
    cx: &App,
) -> impl IntoElement {
    column(
        area,
        DockPlacement::Right,
        Some((DockPlacement::Bottom, true)),
        more,
        window,
        cx,
    )
}

pub const RAIL_LEFT_ID: &str = "keyide-rail-left";
pub const RAIL_RIGHT_ID: &str = "keyide-rail-right";

fn column(
    area: &Entity<DockArea>,
    top: DockPlacement,
    bottom: Option<(DockPlacement, bool)>,
    more: &Entity<RailMoreMenu>,
    window: &Window,
    cx: &App,
) -> AnyElement {
    let Some(theme) = current_ide_theme(cx) else {
        return div().into_any_element();
    };
    let rail = &theme.active.stripe;
    let drag = &theme.active.drag;
    let state = area.read(cx);
    let strip = div().h_full().flex().flex_col();
    let host_window = window_id(window);
    let content_height = (window.viewport_size().height
        - theme.active.chrome.title_bar_height
        - theme.active.chrome.status_bar_height)
        .max(px(0.));
    let bottom_slots =
        bottom.map(|(placement, fixed)| slots_in_group(host_window, cx, placement, fixed));
    let bottom_height = bottom_slots
        .as_ref()
        .map_or(px(0.), |slots| slots_height(slots, rail));
    let top_budget = (content_height - bottom_height).max(px(0.));
    let (top_visible, top_hidden) =
        layout_slots(slots_in(host_window, cx, top), Some(top_budget), rail);

    let top_section = section(
        area,
        top,
        None,
        top_visible,
        top_hidden,
        more,
        rail,
        drag,
        state,
        window,
        cx,
    )
    .flex_1();
    let strip = match bottom {
        Some((bottom, fixed_split)) => {
            let (bottom_visible, bottom_hidden) =
                layout_slots(bottom_slots.unwrap_or_default(), Some(content_height), rail);
            strip.child(top_section).child(section(
                area,
                bottom,
                Some(fixed_split),
                bottom_visible,
                bottom_hidden,
                more,
                rail,
                drag,
                state,
                window,
                cx,
            ))
        }
        None => strip.child(top_section),
    };
    strip
        .id(match top {
            DockPlacement::Left => RAIL_LEFT_ID,
            DockPlacement::Right => RAIL_RIGHT_ID,
            DockPlacement::Bottom | DockPlacement::Center => RAIL_LEFT_ID,
        })
        .test_support()
        .into_any_element()
}

/// 竖条上一格画什么：按钮格子、分隔线格子，或拖拽时插入的图标落点占位格。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Panel(PanelName),
    Separator,
    DropPlaceholder,
}

/// 一条竖条的格子序列 = 注册表按 `order` 排好的顺序 + 分隔线按 `split` 插进去。
pub fn slots_from(entries: impl IntoIterator<Item = (PanelName, bool)>) -> Vec<Slot> {
    let mut out = Vec::new();
    let mut split_started = false;
    for (name, is_split) in entries {
        if is_split && !split_started {
            out.push(Slot::Separator);
            split_started = true;
        }
        out.push(Slot::Panel(name));
    }
    out
}

fn slots_in(window: HostWindowId, cx: &App, anchor: DockPlacement) -> Vec<Slot> {
    slots_from(tool_windows::rail_slots_for(window, cx, anchor))
}

fn slots_in_group(
    window: HostWindowId,
    cx: &App,
    anchor: DockPlacement,
    is_split: bool,
) -> Vec<Slot> {
    let entries = tool_windows::rail_slots_for(window, cx, anchor);
    slots_in_group_from(entries, is_split)
}

pub fn slots_in_group_from(
    entries: impl IntoIterator<Item = (PanelName, bool)>,
    is_split: bool,
) -> Vec<Slot> {
    entries
        .into_iter()
        .filter(|(_, split)| *split == is_split)
        .map(|(name, _)| Slot::Panel(name))
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn section(
    area: &Entity<DockArea>,
    anchor: DockPlacement,
    fixed_split: Option<bool>,
    slots: Vec<Slot>,
    hidden: Vec<PanelName>,
    more: &Entity<RailMoreMenu>,
    rail: &Stripe,
    drag: &DragPreview,
    state: &DockArea,
    window: &Window,
    cx: &App,
) -> gpui_kit::Stateful<Div> {
    let matches_target = move |target: dnd::DropTarget| {
        target.anchor == anchor && fixed_split.is_none_or(|fixed| target.is_split == fixed)
    };
    let active_target = dnd::feedback(cx)
        .map(|(target, _)| target)
        .filter(|target| matches_target(*target));
    let slots = match active_target {
        Some(target) => with_drop_preview(slots, target, fixed_split),
        None => slots,
    };
    let section_ix = anchor as usize * 2 + usize::from(fixed_split == Some(true));
    let mut section = div()
        .id(("rail-section", section_ix))
        .relative()
        .flex()
        .flex_col();
    for slot in slots {
        match slot {
            Slot::Separator => {
                section = section.child(separator(rail, active_target.is_some(), drag))
            }
            Slot::DropPlaceholder => {
                section = section.child(drop_placeholder_cell(rail, drag, fixed_split.is_none()));
            }
            Slot::Panel(name) => {
                if let Some(cell) = cell(name, rail, state, window, cx) {
                    section = section.child(cell);
                }
            }
        }
    }
    if !hidden.is_empty() {
        let items: Vec<RailMoreItem> = hidden
            .into_iter()
            .map(|name| {
                let title = Registry::global(cx)
                    .find(name)
                    .map_or_else(|| name.0.to_string(), |c| c.title.to_string());
                let shown = locator::is_shown_for(state, name, window_id(window), cx);
                let enabled = rail_panel_enabled(name, cx);
                RailMoreItem::new(name, title)
                    .shown(shown)
                    .disabled(!enabled, "当前不可用")
            })
            .collect();
        section = section.child(more_cell(anchor, rail, more, items, cx));
    }
    let drop_area = area.clone();
    section
        .on_drag_move::<ToolWindowDrag>(move |drag, window, cx| {
            let id = crate::tool_windows::dock::window_id(window);
            dnd::update_rail_section_feedback(
                id,
                cx,
                anchor,
                fixed_split,
                drag.bounds,
                drag.event.position,
            );
        })
        .on_drop::<ToolWindowDrag>(move |drag, window, cx| {
            let target = dnd::feedback(cx)
                .map(|(target, _)| target)
                .filter(|target| matches_target(*target))
                .unwrap_or_else(|| {
                    let is_split = fixed_split.unwrap_or(false);
                    let order = if fixed_split.is_some() {
                        let id = crate::tool_windows::dock::window_id(window);
                        tool_windows::group_entries_for(id, cx, anchor, is_split).len() as u32
                    } else {
                        0
                    };
                    dnd::DropTarget {
                        anchor,
                        is_split,
                        order,
                    }
                });
            dnd::commit_move(&drop_area, drag.name, target, window, cx);
        })
}

fn more_cell(
    placement: DockPlacement,
    rail: &Stripe,
    more: &Entity<RailMoreMenu>,
    items: Vec<RailMoreItem>,
    cx: &App,
) -> impl IntoElement {
    let id = match placement {
        DockPlacement::Left => "rail-more-left",
        DockPlacement::Right => "rail-more-right",
        DockPlacement::Bottom => "rail-more-bottom",
        DockPlacement::Center => "rail-more",
    };
    let inset = rail.highlight_inset;
    let block = rail.highlight_size;
    let pad_right = px(f32::from(rail.width) - f32::from(inset) - f32::from(block));
    let pad_bottom = px(f32::from(rail.cell_height) - f32::from(inset) - f32::from(block));
    let fg = rail.icon;
    let rail_width = rail.width;
    let more = more.clone();
    let icon_bytes = current_icon(cx, "moreVertical");
    div().w(rail.width).h(rail.cell_height).relative().child(
        Button::new(id)
            .custom(
                ButtonCustomVariant::new(cx)
                    .foreground(fg)
                    .hover_foreground(fg),
            )
            .absolute()
            .top_0()
            .left_0()
            .w(rail.width)
            .h(rail.cell_height)
            .pt(inset)
            .pb(pad_bottom)
            .pl(inset)
            .pr(pad_right)
            .with_size(button_icon_token(rail.icon_size))
            .icon(Icon::default().data(&icon_bytes).text_color(fg))
            .tooltip("更多工具窗口")
            .text_color(fg)
            .on_click(
                move |event: &ClickEvent, window: &mut Window, cx: &mut App| {
                    let viewport = window.viewport_size();
                    let x = match placement {
                        DockPlacement::Right => viewport.width - rail_width - px(228.),
                        _ => rail_width + px(6.),
                    };
                    let y = (event.position().y - px(12.)).max(px(8.));
                    let items = items.clone();
                    more.update(cx, |menu, cx| {
                        menu.open(placement, point(x, y), items, window, cx);
                    });
                },
            ),
    )
}

fn cell(
    name: PanelName,
    rail: &Stripe,
    area: &DockArea,
    window: &Window,
    cx: &App,
) -> Option<AnyElement> {
    let contribution = Registry::global(cx).find(name)?;
    let icon = Icon::default().data(contribution.icon?);
    let host_window = window_id(window);
    let enabled = rail_panel_enabled(name, cx);
    let shown = locator::is_shown_for(area, name, host_window, cx);
    let focused = shown && locator::is_focused(area, name, window, cx);
    let group = SharedString::from(format!("rail-{}", name.0));
    let fg = if !enabled {
        rail.icon.opacity(0.4)
    } else if shown {
        rail.icon_selected
    } else {
        rail.icon
    };
    let block_bg = if !enabled {
        Hsla::transparent_black()
    } else if focused {
        rail.focused_bg
    } else if shown {
        rail.highlight
    } else {
        Hsla::transparent_black()
    };
    let inset = rail.highlight_inset;
    let block = rail.highlight_size;
    let pad_right = px(f32::from(rail.width) - f32::from(inset) - f32::from(block));
    let pad_bottom = px(f32::from(rail.cell_height) - f32::from(inset) - f32::from(block));
    let drag = ToolWindowDrag { name };
    let cell_id = SharedString::from(format!("rail-cell-{}", name.0));
    let body = div()
        .id(cell_id)
        .aria_label(contribution.title)
        .test_support()
        .relative()
        .w(rail.width)
        .h(rail.cell_height)
        .group(group.clone())
        .when(enabled, |this| {
            this.on_drag(drag, move |_, offset, _, cx| {
                dnd::clear_feedback(cx);
                dnd::set_drag_offset(cx, offset);
                cx.new(|_| ToolWindowDragPreview::new(name))
            })
        })
        .child(
            div()
                .absolute()
                .top(inset)
                .left(inset)
                .w(block)
                .h(block)
                .rounded(rail.highlight_radius)
                .bg(block_bg)
                .when(enabled && !shown, |this| {
                    this.group_hover(&group, |this| this.bg(rail.highlight_hover))
                }),
        )
        .child(
            Button::new(ElementId::Name(SharedString::from(name.0)))
                .custom(
                    ButtonCustomVariant::new(cx)
                        .foreground(fg)
                        .hover_foreground(fg),
                )
                .disabled(!enabled)
                .absolute()
                .top_0()
                .left_0()
                .w(rail.width)
                .h(rail.cell_height)
                .pt(inset)
                .pb(pad_bottom)
                .pl(inset)
                .pr(pad_right)
                .with_size(button_icon_token(rail.icon_size))
                .icon(icon)
                .tooltip(contribution.title)
                .selected(shown)
                .text_color(fg)
                .on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                    if enabled {
                        window.dispatch_action(Box::new(FocusToolWindow(name)), cx);
                    }
                }),
        );
    Some(body.a11y_disabled(!enabled).into_any_element())
}
