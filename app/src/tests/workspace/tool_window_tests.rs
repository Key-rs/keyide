//! 工具窗口交互回归：隐藏/恢复/快速连点与空 dock 释放空间。

use super::tests::open_fresh_workspace;
use crate::dock::locator;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, TestAppContext};

#[gpui_kit::test]
fn rapid_repeated_tool_window_toggles_keep_working(cx: &mut TestAppContext) {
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
                    crate::workspace::tests::panel_visible(cx, name),
                    shown_now,
                    "round {round} {} 可见性应在反复点击后保持交替",
                    name.0
                );
                assert_eq!(
                    crate::workspace::tests::shown(cx, area, name),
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
        assert!(!crate::workspace::tests::panel_visible(
            cx,
            PanelName("project")
        ));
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
        assert!(crate::workspace::tests::panel_visible(
            cx,
            PanelName("project")
        ));
        assert!(crate::workspace::tests::shown(
            cx,
            area,
            PanelName("project")
        ));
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

#[gpui_kit::test]
fn drag_rebuild_reuses_panels_and_keeps_focus_and_actions_alive(cx: &mut TestAppContext) {
    use crate::dock::dnd::{DropTarget, commit_move};
    use crate::plugin::PanelName;
    use gpui_kit::component::dock::DockPlacement;

    let (handle, view, base) = open_fresh_workspace(cx, "drag-focus-reuse");
    let area = cx.read(|cx| view.read(cx).dock_area.clone());
    let project_id = cx
        .update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let id = locator::panel_id_for(
                area.read(cx),
                PanelName("project"),
                crate::workspace::tests::layout_window_id(cx),
                cx,
            )
            .expect("project 面板");
            let focus = area
                .read(cx)
                .panel(id)
                .expect("project view")
                .focus_handle(cx);
            window.focus(&focus, cx);
            window.render_frame(cx);
            id
        })
        .unwrap();

    cx.update_window(handle, |_, window, cx| {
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
        assert!(
            window
                .focused(cx)
                .is_some_and(|focused| focused.is_rendered(window)),
            "拖拽换位后焦点必须仍落在渲染帧内"
        );
    })
    .unwrap();
    cx.read(|cx| {
        let area = area.read(cx);
        assert_eq!(
            locator::panel_id_for(
                area,
                PanelName("project"),
                crate::workspace::tests::layout_window_id(cx),
                cx
            ),
            Some(project_id),
            "重建停靠区应按名字复用原面板实体"
        );
        assert!(crate::workspace::tests::shown(
            cx,
            area,
            PanelName("project")
        ));
        assert!(crate::workspace::tests::panel_visible(
            cx,
            PanelName("build")
        ));
    });
    // 拖拽后竖条动作仍必须能派发：旧实现焦点句柄被销毁后这里会被静默丢弃。
    cx.update_window(handle, |_, window, cx| {
        window.dispatch_action(
            Box::new(crate::dock::FocusToolWindow(PanelName("build"))),
            cx,
        );
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        let area = area.read(cx);
        assert!(!crate::workspace::tests::panel_visible(
            cx,
            PanelName("build")
        ));
        assert!(!area.is_dock_open(DockPlacement::Bottom));
    });

    // 把左栏最后一块可见面板也拖走后，左栏不能留下一个空面板占位。
    cx.update_window(handle, |_, window, cx| {
        commit_move(
            &area,
            PanelName("project"),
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
        let area = area.read(cx);
        assert!(
            !area.is_dock_open(DockPlacement::Left),
            "左栏全部工具窗被拖走后应关闭 dock 释放空间"
        );
        assert!(crate::workspace::tests::shown(
            cx,
            area,
            PanelName("project")
        ));
    });

    // 再把面板拖回收起（空）的左栏时，左栏必须重新展开显示它。
    cx.update_window(handle, |_, window, cx| {
        commit_move(
            &area,
            PanelName("structure"),
            DropTarget {
                anchor: DockPlacement::Left,
                is_split: false,
                order: 0,
            },
            window,
            cx,
        );
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        let area = area.read(cx);
        assert!(
            area.is_dock_open(DockPlacement::Left),
            "向原本收起的侧栏拖入面板后应重新展开"
        );
        assert!(crate::workspace::tests::shown(
            cx,
            area,
            PanelName("structure")
        ));
    });
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn drag_onto_a_focused_group_refocuses_when_the_focused_panel_hides(cx: &mut TestAppContext) {
    use crate::dock::dnd::{DropTarget, commit_move};
    use crate::plugin::PanelName;
    use gpui_kit::component::dock::DockPlacement;

    let (handle, view, base) = open_fresh_workspace(cx, "drag-focus-hidden");
    let area = cx.read(|cx| view.read(cx).dock_area.clone());
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let targets = locator::panel_id_for(
            area.read(cx),
            PanelName("targets"),
            crate::workspace::tests::layout_window_id(cx),
            cx,
        )
        .expect("targets");
        let focus = area
            .read(cx)
            .panel(targets)
            .expect("targets view")
            .focus_handle(cx);
        window.focus(&focus, cx);
        window.render_frame(cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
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
        assert!(
            window
                .focused(cx)
                .is_some_and(|focused| focused.is_rendered(window)),
            "被移走组里的原聚焦面板隐藏后，焦点必须交回停靠区"
        );
    })
    .unwrap();
    cx.read(|cx| {
        assert!(!crate::workspace::tests::panel_visible(
            cx,
            PanelName("targets")
        ));
        assert!(crate::workspace::tests::panel_visible(
            cx,
            PanelName("structure")
        ));
    });
    cx.update_window(handle, |_, window, cx| {
        window.dispatch_action(
            Box::new(crate::dock::FocusToolWindow(PanelName("build"))),
            cx,
        );
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert!(!crate::workspace::tests::panel_visible(
            cx,
            PanelName("build")
        ));
        assert!(
            !view
                .read(cx)
                .dock_area
                .read(cx)
                .is_dock_open(DockPlacement::Bottom)
        );
    });
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn revealing_a_hidden_tool_window_repaints_in_the_same_frame(cx: &mut TestAppContext) {
    use crate::plugin::PanelName;

    let (handle, view, base) = open_fresh_workspace(cx, "reveal-first-frame");
    let area = cx.read(|cx| view.read(cx).dock_area.clone());
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find_all("panel-header-title").len(), 4);
        area.update(cx, |area, cx| {
            locator::hide(area, PanelName("structure"), window, cx);
        });
        window.render_frame(cx);
        assert_eq!(
            window.find_all("panel-header-title").len(),
            3,
            "隐藏的拆分面板头必须在同一帧消失"
        );
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        area.update(cx, |area, cx| {
            locator::reveal(area, PanelName("structure"), window, cx);
        });
        window.render_frame(cx);
        assert_eq!(
            window.find_all("panel-header-title").len(),
            4,
            "再次显示拆分面板必须首帧重绘，不能等下一帧或漏掉 refresh 调用"
        );
    })
    .unwrap();
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn find_and_replace_in_files_actions_reveal_the_search_panel_and_render_results(
    cx: &mut TestAppContext,
) {
    use keyide_ui::api::actions::builtin::{FindInPathAction, ReplaceInPathAction};

    use crate::plugin::PanelName;

    let (handle, _view, base) = open_fresh_workspace(cx, "search-in-files-actions");
    let project = base.join("project");
    std::fs::write(project.join("note.txt"), "old value\n").unwrap();
    let host_window = cx.update(|cx| {
        crate::workspace_runtime::active_runtime(cx)
            .map(|runtime| crate::workspace_runtime::layout_window_id(&runtime.read(cx).handle))
            .expect("测试需要已装配的窗口运行时")
    });
    cx.update_window(handle, |_, window, cx| {
        window.dispatch_action(Box::new(FindInPathAction), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            super::tests::panel_visible(cx, PanelName("search")),
            "FindInPath 应把搜索面板写进布局"
        );
        assert!(
            window.try_find("search-in-files-query").is_some(),
            "FindInPath 应展开搜索面板"
        );
        assert!(
            window.try_find("search-in-files-replace").is_none(),
            "查找模式默认不展开替换栏"
        );
        let controller = keyide_ui::api::runtime::workspace::search_controller(cx, host_window)
            .expect("搜索控制器应随窗口运行时装配");
        controller.update(cx, |controller, cx| {
            controller.open_with_query(true, Some("old"), window, cx);
        });
        window.render_frame(cx);
        assert!(window.try_find("search-in-files-replace").is_some());
        assert!(window.try_find("search-replace-all").is_some());
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find(("search-result-file", 0usize)).is_some(),
            "搜索完成后应渲染按文件分组的结果"
        );
        window.dispatch_action(Box::new(ReplaceInPathAction), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("search-in-files-replace").is_some());
    })
    .unwrap();
    std::fs::remove_dir_all(&base).ok();
}
