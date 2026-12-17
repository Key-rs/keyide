//! P8.3：Workspace 启用底栏跨左右工具窗的 opt-in 布局。

use super::*;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{TestAppContext, px, size};

#[gpui_kit::test]
fn the_workspace_enables_the_spanning_bottom_dock(cx: &mut TestAppContext) {
    let base = std::env::temp_dir().join(format!(
        "keyide-workspace-spanning-dock-{}",
        std::process::id()
    ));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    let config = base.join("config");
    std::fs::create_dir_all(&root).expect("创建临时工程");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("装入工作区");
    });
    cx.run_until_parked();

    let mut slot = None;
    let handle: gpui_kit::AnyWindowHandle = cx
        .open_window(size(px(1384.), px(992.)), |window, cx| {
            let view = cx.new(|cx| Workspace::new(window, cx));
            slot = Some(view.clone());
            gpui_kit::base::Root::new(view, window, cx)
        })
        .into();
    let view = slot.expect("Workspace 实体");
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
    })
    .expect("渲染主窗口");

    // Workspace 构造时把 DockArea 切到 P8.3 的 opt-in 模式：底栏横跨左右工具窗下方。
    assert!(
        cx.read(|cx| view.read(cx).dock_area.read(cx).bottom_dock_spans_sides()),
        "Workspace 应启用 bottom_dock_spans_sides"
    );
    std::fs::remove_dir_all(&base).ok();
}

fn open_fresh_workspace(
    cx: &mut TestAppContext,
    tag: &str,
) -> (
    gpui_kit::AnyWindowHandle,
    Entity<Workspace>,
    std::path::PathBuf,
) {
    let base = std::env::temp_dir().join(format!("keyide-workspace-{tag}-{}", std::process::id()));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    let config = base.join("config");
    std::fs::create_dir_all(&root).expect("创建临时工程");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("装入工作区");
    });
    cx.run_until_parked();
    let mut slot = None;
    let handle: gpui_kit::AnyWindowHandle = cx
        .open_window(size(px(1384.), px(992.)), |window, cx| {
            let view = cx.new(|cx| Workspace::new(window, cx));
            slot = Some(view.clone());
            gpui_kit::base::Root::new(view, window, cx)
        })
        .into();
    let view = slot.expect("Workspace 实体");
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
    })
    .expect("渲染主窗口");
    (handle, view, base)
}

#[gpui_kit::test]
fn hiding_and_revealing_panels_repaints_groups_and_empty_dock_releases_space(
    cx: &mut TestAppContext,
) {
    use crate::dock::locator;
    use crate::dock::tool_windows::is_visible;
    use crate::plugin::PanelName;

    let (handle, view, base) = open_fresh_workspace(cx, "hide-reveal-refresh");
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
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn project_tree_rows_keep_fixed_height_when_structure_opens_or_closes(cx: &mut TestAppContext) {
    use crate::dock::locator;
    use crate::plugin::PanelName;

    let base =
        std::env::temp_dir().join(format!("keyide-workspace-tree-rows-{}", std::process::id()));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    let config = base.join("config");
    std::fs::create_dir_all(&root).expect("创建临时工程");
    for index in 0..30 {
        std::fs::write(root.join(format!("file{index:02}.txt")), "x\n").expect("写测试文件");
    }
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("装入工作区");
    });
    cx.run_until_parked();
    let mut slot = None;
    let handle: gpui_kit::AnyWindowHandle = cx
        .open_window(size(px(1384.), px(992.)), |window, cx| {
            let view = cx.new(|cx| Workspace::new(window, cx));
            slot = Some(view.clone());
            gpui_kit::base::Root::new(view, window, cx)
        })
        .into();
    let view = slot.expect("Workspace 实体");
    cx.run_until_parked();

    let check_rows = |cx: &mut gpui_kit::TestAppContext, stage: &str| {
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let first = window.find(("tree-row", 0usize)).bounds();
            let second = window.find(("tree-row", 1usize)).bounds();
            let last = window.find(("tree-row", 10usize)).bounds();
            assert_eq!(f32::from(first.size.height), 24., "{stage}: 行高必须是 24");
            assert_eq!(f32::from(second.size.height), 24., "{stage}: 行高必须是 24");
            assert_eq!(
                f32::from(second.origin.y - first.origin.y),
                24.,
                "{stage}: 相邻行间距必须保持 24"
            );
            assert_eq!(
                f32::from(last.origin.y - first.origin.y),
                240.,
                "{stage}: 第 10 行间距必须保持 10×24"
            );
        })
        .unwrap();
    };
    check_rows(cx, "结构展开");
    cx.update_window(handle, |_, window, cx| {
        let area = view.read(cx).dock_area.clone();
        area.update(cx, |area, cx| {
            locator::hide(area, PanelName("structure"), window, cx);
        });
        window.render_frame(cx);
    })
    .unwrap();
    check_rows(cx, "结构收起");
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn fresh_layout_shows_project_and_structure_as_two_left_groups(cx: &mut TestAppContext) {
    use crate::dock::locator;
    use crate::dock::tool_windows::is_visible;
    use crate::plugin::PanelName;

    let (handle, view, base) = open_fresh_workspace(cx, "split");
    cx.read(|cx| {
        assert!(is_visible(cx, PanelName("project")));
        assert!(is_visible(cx, PanelName("structure")));
        assert!(is_visible(cx, PanelName("build")));
        assert!(is_visible(cx, PanelName("targets")));
        assert!(!is_visible(cx, PanelName("commit")));
        assert!(!is_visible(cx, PanelName("database")));
        let area = view.read(cx).dock_area.read(cx);
        assert!(locator::is_shown(area, PanelName("project"), cx));
        assert!(locator::is_shown(area, PanelName("structure"), cx));
        assert!(!locator::is_shown(area, PanelName("commit"), cx));
        let tree = area.layout(gpui_kit::component::dock::DockPlacement::Left);
        let tree = tree.expect("左 dock 布局");
        assert!(
            matches!(
                tree.root().kind(),
                gpui_kit::component::dock::PaneRef::Split { .. }
            ),
            "左侧应为上下 split 两组"
        );
    });
    cx.update_window(handle, |_, window, cx| {
        let area = view.read(cx).dock_area.clone();
        area.update(cx, |area, cx| {
            locator::reveal(area, PanelName("commit"), window, cx);
        });
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert!(is_visible(cx, PanelName("commit")));
        assert!(!is_visible(cx, PanelName("project")));
        assert!(is_visible(cx, PanelName("structure")));
        let area = view.read(cx).dock_area.read(cx);
        assert!(locator::is_shown(area, PanelName("commit"), cx));
        assert!(locator::is_shown(area, PanelName("structure"), cx));
        assert!(!locator::is_shown(area, PanelName("project"), cx));
    });
    cx.update_window(handle, |_, window, cx| {
        let area = view.read(cx).dock_area.clone();
        area.update(cx, |area, cx| {
            locator::hide(area, PanelName("structure"), window, cx);
            locator::hide(area, PanelName("commit"), window, cx);
            locator::reveal(area, PanelName("project"), window, cx);
        });
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert!(is_visible(cx, PanelName("project")));
        assert!(!is_visible(cx, PanelName("commit")));
        assert!(!is_visible(cx, PanelName("structure")));
        let area = view.read(cx).dock_area.read(cx);
        assert!(locator::is_shown(area, PanelName("project"), cx));
        assert!(!locator::is_shown(area, PanelName("structure"), cx));
    });
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn dragging_structure_to_the_right_rail_rebuilds_anchors_and_visibility(cx: &mut TestAppContext) {
    use crate::dock::dnd::{DropTarget, commit_move};
    use crate::dock::locator;
    use crate::dock::tool_windows::is_visible;
    use crate::plugin::PanelName;
    use gpui_kit::component::dock::DockPlacement;

    let (handle, view, base) = open_fresh_workspace(cx, "drag-move");
    cx.update_window(handle, |_, window, cx| {
        let area = view.read(cx).dock_area.clone();
        commit_move(
            &area,
            PanelName("structure"),
            DropTarget {
                anchor: DockPlacement::Right,
                is_split: false,
                order: 1,
            },
            window,
            cx,
        );
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert!(is_visible(cx, PanelName("structure")));
        assert!(is_visible(cx, PanelName("project")));
        assert!(!is_visible(cx, PanelName("targets")));
        let area = view.read(cx).dock_area.read(cx);
        assert!(locator::is_shown(area, PanelName("structure"), cx));
        assert!(!locator::is_shown(area, PanelName("targets"), cx));
        assert!(area.layout(DockPlacement::Right).is_some());
        assert!(area.layout(DockPlacement::Left).is_some());
    });

    cx.update_window(handle, |_, window, cx| {
        window.dispatch_action(Box::new(crate::dock::ResetToolWindowLayoutAction), cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert!(is_visible(cx, PanelName("structure")));
        assert!(is_visible(cx, PanelName("project")));
        assert!(is_visible(cx, PanelName("targets")));
        let area = view.read(cx).dock_area.read(cx);
        assert!(locator::is_shown(area, PanelName("structure"), cx));
        assert!(locator::is_shown(area, PanelName("targets"), cx));
        let left = area.layout(DockPlacement::Left).expect("左 dock");
        assert!(matches!(
            left.root().kind(),
            gpui_kit::component::dock::PaneRef::Split { .. }
        ));
    });
    std::fs::remove_dir_all(&base).ok();
}
