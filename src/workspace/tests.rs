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

#[gpui_kit::test]
fn project_session_restores_layout_state_tabs_recent_files_and_selection(cx: &mut TestAppContext) {
    let base = std::env::temp_dir().join(format!(
        "keyide-workspace-session-restore-{}",
        std::process::id()
    ));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    let config = base.join("config");
    std::fs::create_dir_all(&root).expect("建工程目录");
    let readme = root.join("README.md");
    let notes = root.join("notes.txt");
    std::fs::write(&readme, "# demo\n").expect("写 README");
    std::fs::write(&notes, "note\n").expect("写 notes");

    let open_workspace = |cx: &mut TestAppContext| {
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
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
        })
        .expect("渲染主窗口");
        (handle, slot.expect("Workspace 实体"))
    };

    let (handle, _view) = open_workspace(cx);
    let project = cx.update(|cx| crate::kernel::project(cx).expect("工程").clone());
    assert_eq!(
        cx.update(|cx| Workspace::state_dir(cx)),
        project.state_dir().to_path_buf(),
        "布局/会话应落在工程状态目录"
    );
    let vfs = project.vfs().clone();
    let editor = cx.update(|cx| crate::workspace_session::editor(cx).expect("编辑器会话"));
    cx.update_window(handle, |_, window, cx| {
        editor.update(cx, |session, cx| {
            session
                .open_file(&readme, &vfs, window, cx)
                .expect("开 README");
            session
                .open_file(&notes, &vfs, window, cx)
                .expect("开 notes");
            assert_eq!(
                session.active_tab().map(|tab| tab.name()),
                Some("notes.txt")
            );
            assert_eq!(session.recent_files()[0], notes);
        });
    })
    .expect("打开标签");
    let tree = cx.update(|cx| crate::workspace_session::tree(cx).expect("文件树"));
    cx.update(|cx| {
        tree.update(cx, |tree, cx| tree.select(&notes, cx));
    });

    // 模拟重启：同一配置根与同一工程根重新装配，应拿到同一 ProjectId/状态目录并恢复会话。
    let (handle2, _view2) = open_workspace(cx);
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
    })
    .expect("渲染恢复后的窗口");
    cx.read(|cx| {
        let editor = crate::workspace_session::editor(cx).expect("编辑器会话");
        let session = editor.read(cx);
        let names: Vec<_> = session.tabs().iter().map(|tab| tab.name()).collect();
        assert_eq!(names, ["README.md", "notes.txt"]);
        assert_eq!(
            session.active_tab().map(|tab| tab.name()),
            Some("notes.txt")
        );
        assert_eq!(session.recent_files()[0], notes);
        let tree = crate::workspace_session::tree(cx).expect("文件树");
        assert_eq!(tree.read(cx).selected_path(), Some(notes.as_path()));
    });
    std::fs::remove_dir_all(&base).ok();
}

pub(super) fn open_fresh_workspace(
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
fn build_action_without_external_system_reports_notification(cx: &mut TestAppContext) {
    let (handle, _view, base) = open_fresh_workspace(cx, "build-action");
    cx.update_window(handle, |_, window, cx| {
        window.dispatch_action(Box::new(crate::build_actions::BuildProjectAction), cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        let notifications = crate::kernel::application(cx)
            .expect("应用")
            .notifications();
        assert!(
            notifications.history().iter().any(|record| {
                record.notification.group.as_str() == keyide_platform::notifications::BUILD_GROUP
                    && record.notification.content.contains("外部构建系统")
            }),
            "无外部系统时构建动作应给出构建分组通知: {:?}",
            notifications.history()
        );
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
