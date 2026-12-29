//! dnd 落点计算与反馈回归测试。

use super::drop_label;
use super::*;
use gpui_kit::component::dock::DockPlacement;
use gpui_kit::{Bounds, Pixels, Point, TestAppContext, px, size};
use keyide_platform::ui::host::HostWindowId;
use keyide_ui::api::tool_windows::dock::layout_state as tool_windows;

fn bounds() -> Bounds<Pixels> {
    Bounds::new(Point::new(px(0.), px(0.)), size(px(41.), px(400.)))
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
