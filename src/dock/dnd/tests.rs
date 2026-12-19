//! dnd 落点计算与反馈回归测试。

use super::drop_label;
use super::*;
use gpui_kit::component::dock::DockPlacement;
use gpui_kit::{Bounds, Pixels, Point, TestAppContext, px, size};
use keyide_platform::ui::host::HostWindowId;
use keyide_ui::tool_windows::dock::layout_state as tool_windows;

fn bounds() -> Bounds<Pixels> {
    Bounds::new(Point::new(px(0.), px(0.)), size(px(41.), px(400.)))
}

#[gpui_kit::test]
fn rail_drop_halves_map_to_primary_and_split_groups(cx: &mut TestAppContext) {
    cx.update(crate::app::init);
    let registry = crate::plugins::full_registry();
    cx.update(|cx| tool_windows::install_default_layout_for(HostWindowId::new(0), &registry, cx));
    cx.read(|cx| {
        let top = rail_drop_target(
            HostWindowId::new(0),
            cx,
            DockPlacement::Left,
            bounds(),
            Point::new(px(20.), px(20.)),
        );
        assert_eq!(top.anchor, DockPlacement::Left);
        assert!(!top.is_split);
        assert_eq!(top.order, 0);
        let bottom = rail_drop_target(
            HostWindowId::new(0),
            cx,
            DockPlacement::Left,
            bounds(),
            Point::new(px(20.), px(320.)),
        );
        assert_eq!(bottom.anchor, DockPlacement::Left);
        assert!(bottom.is_split);
        assert_eq!(
            bottom.order, 1,
            "底部半区只有一个 split 槽位，插入位置夹到组长度"
        );
    });
}

#[gpui_kit::test]
fn pane_drop_halves_follow_split_axis(cx: &mut TestAppContext) {
    cx.update(crate::app::init);
    let registry = crate::plugins::full_registry();
    cx.update(|cx| tool_windows::install_default_layout_for(HostWindowId::new(0), &registry, cx));
    cx.read(|cx| {
        let left_top = pane_drop_target(
            HostWindowId::new(0),
            cx,
            DockPlacement::Left,
            bounds(),
            Point::new(px(20.), px(50.)),
        );
        assert!(!left_top.is_split);
        let left_bottom = pane_drop_target(
            HostWindowId::new(0),
            cx,
            DockPlacement::Left,
            bounds(),
            Point::new(px(20.), px(350.)),
        );
        assert!(left_bottom.is_split);
        let bottom_bounds = Bounds::new(Point::new(px(0.), px(0.)), size(px(400.), px(200.)));
        let bottom_left = pane_drop_target(
            HostWindowId::new(0),
            cx,
            DockPlacement::Bottom,
            bottom_bounds,
            Point::new(px(50.), px(100.)),
        );
        assert!(!bottom_left.is_split);
        let bottom_right = pane_drop_target(
            HostWindowId::new(0),
            cx,
            DockPlacement::Bottom,
            bottom_bounds,
            Point::new(px(350.), px(100.)),
        );
        assert!(bottom_right.is_split);
    });
}

#[test]
fn drop_labels_match_idea_move_targets() {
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
}

#[gpui_kit::test]
fn region_bounds_follow_existing_groups_or_split_single_group(cx: &mut TestAppContext) {
    cx.update(crate::app::init);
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
fn drag_feedback_ignores_regions_not_under_the_pointer(cx: &mut TestAppContext) {
    cx.update(crate::app::init);
    let registry = crate::plugins::full_registry();
    cx.update(|cx| tool_windows::install_default_layout_for(HostWindowId::new(0), &registry, cx));
    let right_rail = Bounds::new(Point::new(px(1343.), px(40.)), size(px(41.), px(920.)));
    let left_target = DropTarget {
        anchor: DockPlacement::Left,
        is_split: false,
        order: 0,
    };
    let left_pos = Point::new(px(200.), px(200.));
    cx.update(|cx| set_feedback(left_target, left_pos, cx));

    // 从右侧竖条起拖后，指针进入左面板；右侧竖条的 on_drag_move 仍会被
    // 全局调用，但它必须因为指针不在自身 bounds 内而忽略本次更新。
    cx.update(|cx| {
        assert_eq!(
            update_rail_section_feedback(
                HostWindowId::new(0),
                cx,
                DockPlacement::Right,
                None,
                right_rail,
                Point::new(px(200.), px(200.))
            ),
            None
        );
        assert_eq!(
            feedback(cx).map(|(target, _)| target),
            Some(left_target),
            "源竖条不能覆盖指针下左侧目标"
        );
        let hit = update_rail_section_feedback(
            HostWindowId::new(0),
            cx,
            DockPlacement::Right,
            None,
            right_rail,
            Point::new(px(1363.), px(200.)),
        )
        .expect("指针在右竖条内应命中");
        assert_eq!(hit.anchor, DockPlacement::Right);
        assert_eq!(feedback(cx).map(|(target, _)| target), Some(hit));
    });
}
