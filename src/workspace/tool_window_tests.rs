//! 工具窗口交互回归：隐藏/恢复/快速连点与空 dock 释放空间。

use super::tests::open_fresh_workspace;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, TestAppContext};

#[gpui_kit::test]
fn rapid_repeated_tool_window_toggles_keep_working(cx: &mut TestAppContext) {
    use crate::dock::locator;
    use crate::dock::tool_windows::is_visible;
    use crate::plugin::PanelName;
    use gpui_kit::component::dock::DockPlacement;

    let (handle, view, base) = open_fresh_workspace(cx, "rapid-probe");
    for round in 0..8 {
        for name in [PanelName("structure"), PanelName("build")] {
            cx.update_window(handle, |_, window, cx| {
                window.dispatch_action(Box::new(crate::dock::FocusToolWindow(name)), cx);
                window.render_frame(cx);
                if let Some(focused) = window.focused(cx) {
                    assert!(
                        focused.is_rendered(window),
                        "round {round} {} 之后焦点不能悬在已被移除的节点上",
                        name.0
                    );
                }
            })
            .unwrap();
            cx.read(|cx| {
                let area = view.read(cx).dock_area.read(cx);
                let placement = if name.0 == "structure" {
                    DockPlacement::Left
                } else {
                    DockPlacement::Bottom
                };
                let shown_now = round % 2 == 1;
                assert_eq!(
                    is_visible(cx, name),
                    shown_now,
                    "round {round} {} 可见性应在反复点击后保持交替",
                    name.0
                );
                assert_eq!(
                    locator::is_shown(area, name, cx),
                    shown_now,
                    "round {round} {} shown 应保持交替",
                    name.0
                );
                if name.0 == "build" {
                    assert_eq!(
                        area.is_dock_open(placement),
                        shown_now,
                        "round {round} 底部栏隐藏后必须能再次打开"
                    );
                }
            });
        }
    }
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn hiding_and_revealing_panels_repaints_groups_and_empty_dock_releases_space(
    cx: &mut TestAppContext,
) {
    use crate::dock::locator;
    use crate::dock::tool_windows::is_visible;
    use crate::plugin::PanelName;

    let (handle, view, base) = open_fresh_workspace(cx, "hide-reveal-refresh");
    let content_bounds = |cx: &mut TestAppContext| -> gpui_kit::Bounds<gpui_kit::Pixels> {
        let mut bounds = None;
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            bounds = window
                .try_find(crate::dock::editor::CONTENT_ID)
                .map(|handle| handle.bounds());
        })
        .unwrap();
        bounds.expect("中心编辑区内容应始终渲染")
    };
    let initial = content_bounds(cx);
    let left = cx.read(|cx| view.read(cx).dock_area.clone());
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find(("tree-row", 0usize)).is_some(),
            "初始项目树应已渲染"
        );
        left.update(cx, |area, cx| {
            locator::hide(area, PanelName("structure"), window, cx);
        });
        window.render_frame(cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find(("tree-row", 0usize)).is_some(),
            "隐藏结构后项目树仍在"
        );
    })
    .unwrap();

    let left = cx.read(|cx| view.read(cx).dock_area.clone());
    cx.update_window(handle, |_, window, cx| {
        left.update(cx, |area, cx| {
            locator::hide(area, PanelName("project"), window, cx);
        });
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert!(
            !view
                .read(cx)
                .dock_area
                .read(cx)
                .is_dock_open(gpui_kit::component::dock::DockPlacement::Left),
            "左栏全部隐藏后应关闭 dock 让中间区域填满"
        );
        assert!(!is_visible(cx, PanelName("project")));
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find(("tree-row", 0usize)).is_none(),
            "隐藏的项目树不应残留在渲染帧里"
        );
    })
    .unwrap();
    let left_hidden = content_bounds(cx);
    assert!(
        f32::from(left_hidden.size.width) > f32::from(initial.size.width) + 100.,
        "左栏全隐藏后中心区应吃掉空出来的宽度: {} -> {}",
        f32::from(initial.size.width),
        f32::from(left_hidden.size.width)
    );
    assert!(
        f32::from(left_hidden.origin.x) < f32::from(initial.origin.x),
        "左栏关闭后中心区左缘应左移"
    );

    let left = cx.read(|cx| view.read(cx).dock_area.clone());
    cx.update_window(handle, |_, window, cx| {
        left.update(cx, |area, cx| {
            locator::reveal(area, PanelName("project"), window, cx);
        });
        window.render_frame(cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find(("tree-row", 0usize)).is_some(),
            "再次显示项目后树必须重绘且可交互"
        );
    })
    .unwrap();
    cx.read(|cx| {
        let area = view.read(cx).dock_area.read(cx);
        assert!(area.is_dock_open(gpui_kit::component::dock::DockPlacement::Left));
        assert!(is_visible(cx, PanelName("project")));
        assert!(locator::is_shown(area, PanelName("project"), cx));
    });
    let left_restored = content_bounds(cx);
    assert!(
        f32::from(left_restored.size.width) < f32::from(initial.size.width) + 1.,
        "重新显示左栏后中心区应收回原来的宽度"
    );

    let area = cx.read(|cx| view.read(cx).dock_area.clone());
    cx.update_window(handle, |_, window, cx| {
        area.update(cx, |area, cx| {
            locator::hide(area, PanelName("build"), window, cx);
        });
    })
    .unwrap();
    let bottom_hidden = content_bounds(cx);
    assert!(
        f32::from(bottom_hidden.size.height) > f32::from(initial.size.height) + 100.,
        "底栏隐藏后中心区应吃掉空出来的高度: {} -> {}",
        f32::from(initial.size.height),
        f32::from(bottom_hidden.size.height)
    );
    cx.update_window(handle, |_, window, cx| {
        area.update(cx, |area, cx| {
            locator::reveal(area, PanelName("build"), window, cx);
        });
    })
    .unwrap();
    let bottom_restored = content_bounds(cx);
    assert!(
        f32::from(bottom_restored.size.height) < f32::from(initial.size.height) + 1.,
        "重新显示底栏后中心区应收回原来的高度"
    );
    std::fs::remove_dir_all(&base).ok();
}
