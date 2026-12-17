//! dnd 落点计算与反馈回归测试。

use super::*;
use gpui_kit::TestAppContext;
use gpui_kit::px;
use gpui_kit::size;

fn bounds() -> Bounds<Pixels> {
    Bounds::new(Point::new(px(0.), px(0.)), size(px(41.), px(400.)))
}

#[gpui_kit::test]
fn rail_drop_halves_map_to_primary_and_split_groups(cx: &mut TestAppContext) {
    cx.update(crate::app::init);
    let registry = crate::plugins::full_registry();
    cx.update(|cx| tool_windows::install_default_layout(&registry, cx));
    cx.read(|cx| {
        let top = rail_drop_target(
            cx,
            DockPlacement::Left,
            bounds(),
            Point::new(px(20.), px(20.)),
        );
        assert_eq!(top.anchor, DockPlacement::Left);
        assert!(!top.is_split);
        assert_eq!(top.order, 0);
        let bottom = rail_drop_target(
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
    cx.update(|cx| tool_windows::install_default_layout(&registry, cx));
    cx.read(|cx| {
        let left_top = pane_drop_target(
            cx,
            DockPlacement::Left,
            bounds(),
            Point::new(px(20.), px(50.)),
        );
        assert!(!left_top.is_split);
        let left_bottom = pane_drop_target(
            cx,
            DockPlacement::Left,
            bounds(),
            Point::new(px(20.), px(350.)),
        );
        assert!(left_bottom.is_split);
        let bottom_bounds = Bounds::new(Point::new(px(0.), px(0.)), size(px(400.), px(200.)));
        let bottom_left = pane_drop_target(
            cx,
            DockPlacement::Bottom,
            bottom_bounds,
            Point::new(px(50.), px(100.)),
        );
        assert!(!bottom_left.is_split);
        let bottom_right = pane_drop_target(
            cx,
            DockPlacement::Bottom,
            bottom_bounds,
            Point::new(px(350.), px(100.)),
        );
        assert!(bottom_right.is_split);
    });
}

#[test]
fn drop_labels_match_clion_move_targets() {
    assert_eq!(
        drop_label(DropTarget {
            anchor: DockPlacement::Left,
            is_split: false,
            order: 0
        }),
        "移动到 左上方"
    );
    assert_eq!(
        drop_label(DropTarget {
            anchor: DockPlacement::Left,
            is_split: true,
            order: 0
        }),
        "移动到 左下方"
    );
    assert_eq!(
        drop_label(DropTarget {
            anchor: DockPlacement::Right,
            is_split: false,
            order: 0
        }),
        "移动到 右上方"
    );
    assert_eq!(
        drop_label(DropTarget {
            anchor: DockPlacement::Bottom,
            is_split: true,
            order: 0
        }),
        "移动到 底部右侧"
    );
}

#[gpui_kit::test]
fn drag_feedback_ignores_regions_not_under_the_pointer(cx: &mut TestAppContext) {
    cx.update(crate::app::init);
    let registry = crate::plugins::full_registry();
    cx.update(|cx| tool_windows::install_default_layout(&registry, cx));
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
