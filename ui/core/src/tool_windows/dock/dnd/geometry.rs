//! 各侧栏分组最近一帧的窗口 bounds 与落点区域折算。

use std::cell::RefCell;
use std::collections::HashMap;

use gpui_kit::component::dock::DockPlacement;
use gpui_kit::{App, Bounds, Global, Pixels, Point, Size};

use super::DropTarget;

/// 各侧栏分组（`split: None` 单组 / `Some(false)` 主组 / `Some(true)` split 组）最近一帧画出的
/// 窗口坐标 bounds；区域预览据此盖在真正会被占用的面板范围上。
#[derive(Default)]
struct GroupBounds {
    entries: RefCell<HashMap<(u8, u8), Bounds<Pixels>>>,
}

impl Global for GroupBounds {}

fn placement_index(placement: DockPlacement) -> u8 {
    match placement {
        DockPlacement::Left => 0,
        DockPlacement::Right => 1,
        DockPlacement::Bottom => 2,
        DockPlacement::Center => 3,
    }
}

fn split_index(split: Option<bool>) -> u8 {
    match split {
        None => 2,
        Some(false) => 0,
        Some(true) => 1,
    }
}

pub fn record_group_bounds(
    cx: &mut App,
    placement: DockPlacement,
    split: Option<bool>,
    bounds: Bounds<Pixels>,
) {
    if cx.try_global::<GroupBounds>().is_none() {
        cx.set_global(GroupBounds::default());
    }
    if let Some(store) = cx.try_global::<GroupBounds>() {
        store
            .entries
            .borrow_mut()
            .insert((placement_index(placement), split_index(split)), bounds);
    }
}

pub fn clear_group_bounds(cx: &mut App) {
    if let Some(store) = cx.try_global::<GroupBounds>() {
        store.entries.borrow_mut().clear();
    }
}

pub fn clear_placement_bounds(cx: &mut App, placement: DockPlacement) {
    if let Some(store) = cx.try_global::<GroupBounds>() {
        let key = placement_index(placement);
        store.entries.borrow_mut().retain(|(p, _), _| *p != key);
    }
}

/// 目标落点会占据的窗口区域：两组都存在时取该组真实 bounds；只有单组时按轴切一半。
pub fn target_bounds(cx: &App, target: DropTarget) -> Option<Bounds<Pixels>> {
    if target.anchor == DockPlacement::Center {
        return None;
    }
    let store = cx.try_global::<GroupBounds>()?;
    let entries = store.entries.borrow();
    let placement = placement_index(target.anchor);
    if let Some(bounds) = entries.get(&(placement, split_index(Some(target.is_split)))) {
        return Some(*bounds);
    }
    let base = entries
        .get(&(placement, split_index(None)))
        .or_else(|| {
            entries
                .iter()
                .find(|((p, _), _)| *p == placement)
                .map(|(_, bounds)| bounds)
        })
        .copied()?;
    let half_w = base.size.width / 2.0;
    let half_h = base.size.height / 2.0;
    if target.anchor == DockPlacement::Bottom {
        let origin = if target.is_split {
            Point::new(base.origin.x + half_w, base.origin.y)
        } else {
            base.origin
        };
        let size = Size {
            width: base.size.width - half_w,
            height: base.size.height,
        };
        Some(Bounds::new(origin, size))
    } else {
        let origin = if target.is_split {
            Point::new(base.origin.x, base.origin.y + half_h)
        } else {
            base.origin
        };
        let size = Size {
            width: base.size.width,
            height: base.size.height - half_h,
        };
        Some(Bounds::new(origin, size))
    }
}
