//! 拖拽落点与反馈的通用单测（不依赖产品注册表）。

use super::preview::drop_label;
use super::*;
use gpui_kit::component::dock::DockPlacement;
use gpui_kit::{Bounds, Point, TestAppContext, px, size};

#[test]
fn drop_labels_cover_every_placement_and_split() {
    let label = |anchor, is_split| {
        drop_label(DropTarget {
            anchor,
            is_split,
            order: 0,
        })
    };
    assert_eq!(label(DockPlacement::Left, false), "移至 左侧 顶部");
    assert_eq!(label(DockPlacement::Left, true), "移至 左侧 底部");
    assert_eq!(label(DockPlacement::Right, false), "移至 右侧 顶部");
    assert_eq!(label(DockPlacement::Right, true), "移至 右侧 底部");
    assert_eq!(label(DockPlacement::Bottom, false), "移至 底部 左侧");
    assert_eq!(label(DockPlacement::Bottom, true), "移至 底部 右侧");
    assert_eq!(label(DockPlacement::Center, false), "移至 编辑区");
}

#[gpui_kit::test]
fn region_bounds_follow_existing_groups_or_split_single_group(cx: &mut TestAppContext) {
    cx.update(|cx| {
        clear_group_bounds(cx);
        let left_group = Bounds::new(Point::new(px(10.), px(20.)), size(px(200.), px(120.)));
        let right_single = Bounds::new(Point::new(px(400.), px(40.)), size(px(200.), px(400.)));
        let bottom_left = Bounds::new(Point::new(px(0.), px(600.)), size(px(300.), px(200.)));
        let bottom_right = Bounds::new(Point::new(px(300.), px(600.)), size(px(300.), px(200.)));
        record_group_bounds(cx, DockPlacement::Left, Some(false), left_group);
        record_group_bounds(cx, DockPlacement::Right, None, right_single);
        record_group_bounds(cx, DockPlacement::Bottom, Some(false), bottom_left);
        record_group_bounds(cx, DockPlacement::Bottom, Some(true), bottom_right);

        let target = |anchor, is_split| DropTarget {
            anchor,
            is_split,
            order: 0,
        };
        assert_eq!(
            target_bounds(cx, target(DockPlacement::Left, false)),
            Some(left_group)
        );
        let right_top = target_bounds(cx, target(DockPlacement::Right, false)).expect("right top");
        assert_eq!(f32::from(right_top.origin.y), 40.);
        assert_eq!(f32::from(right_top.size.height), 200.);
        let right_bottom =
            target_bounds(cx, target(DockPlacement::Right, true)).expect("right bottom");
        assert_eq!(f32::from(right_bottom.origin.y), 240.);
        assert_eq!(f32::from(right_bottom.size.height), 200.);
        assert_eq!(
            target_bounds(cx, target(DockPlacement::Bottom, true)),
            Some(bottom_right)
        );
    });
}

#[gpui_kit::test]
fn stale_feedback_is_cleared_when_pointer_moves(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let target = DropTarget {
            anchor: DockPlacement::Left,
            is_split: false,
            order: 0,
        };
        let at = Point::new(px(10.), px(10.));
        set_feedback(target, at, cx);
        assert_eq!(feedback(cx).map(|(target, _)| target), Some(target));
        clear_stale_feedback(cx, Point::new(px(20.), px(20.)));
        assert!(feedback(cx).is_none());
        set_feedback(target, at, cx);
        clear_stale_feedback(cx, at);
        assert!(feedback(cx).is_some());
    });
}
