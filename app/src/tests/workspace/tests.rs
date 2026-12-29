//! P8.3：Workspace 启用底栏跨左右工具窗的 opt-in 布局。

use super::*;
use crate::dock::locator;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, Entity, TestAppContext, point, px, size};
use std::sync::Arc;

/// 测试解析活动运行时的显式停靠布局窗口 id。
pub(super) fn layout_window_id(cx: &gpui_kit::App) -> keyide_platform::ui::host::HostWindowId {
    crate::workspace_runtime::active_runtime(cx)
        .map(|runtime| crate::workspace_runtime::layout_window_id(&runtime.read(cx).handle))
        .expect("测试需要已装配的窗口运行时")
}

/// 测试查询当前窗口布局真源。
pub(super) fn panel_visible(cx: &gpui_kit::App, name: crate::plugin::PanelName) -> bool {
    crate::dock::tool_windows::is_visible_for(layout_window_id(cx), cx, name)
}

/// 测试查询面板是否当前显示。
pub(super) fn shown(
    cx: &gpui_kit::App,
    area: &gpui_kit::component::dock::DockArea,
    name: crate::plugin::PanelName,
) -> bool {
    crate::dock::locator::is_shown_for(area, name, layout_window_id(cx), cx)
}

#[gpui_kit::test]
fn a_clean_start_shows_home_with_project_tools_and_a_separate_action_island(
    cx: &mut TestAppContext,
) {
    let dir = std::env::temp_dir().join(format!("keyide-home-clean-start-{}", std::process::id()));
    cx.update(|cx| {
        crate::app::launch_in(
            cx,
            crate::app::Startup::Restore {
                cli_folder: None,
                env_folder: None,
            },
            dir.clone(),
            &[],
        );
    });
    let handle = cx.open_window(size(px(1384.), px(992.)), |window, cx| {
        let view = cx.new(|cx| Workspace::new(window, cx));
        gpui_kit::base::Root::new(view, window, cx)
    });
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("dock-area").is_none(),
            "the working directory is not a project"
        );
        let projects = window.find("home-projects-panel").bounds();
        let main = window.find("home-main-island").bounds();
        let quick_actions = window.find("home-quick-actions").bounds();
        let footer = window.find("home-shortcuts-footer").bounds();
        assert_eq!(projects.origin.x, px(41.));
        assert_eq!(projects.origin.y, px(43.));
        assert_eq!(
            main.origin.x,
            projects.origin.x + projects.size.width + px(5.)
        );
        assert_eq!(main.origin.y, projects.origin.y);
        assert!(quick_actions.origin.x >= main.origin.x);
        assert!(quick_actions.origin.y + quick_actions.size.height < footer.origin.y);
        assert_eq!(
            footer.origin.y + footer.size.height,
            main.origin.y + main.size.height
        );
    })
    .unwrap();
    std::fs::remove_dir_all(dir).ok();
}

#[gpui_kit::test]
fn home_search_filters_opened_projects_and_reopens_the_match(cx: &mut TestAppContext) {
    let (handle, view, base) = open_fresh_workspace(cx, "home-filter");
    let initial = base.join("project");
    let other = base.join("sample-other");
    std::fs::create_dir_all(&other).unwrap();
    cx.update_window(handle, |_, window, cx| {
        view.update(cx, |frame, cx| frame.switch_folder(&other, window, cx));
        window.render_frame(cx);
        window.dispatch_action(
            Box::new(keyide_ui::api::actions::builtin::CloseProjectAction),
            cx,
        );
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(("home-reopen-project", 1usize)).is_some());
        window.click("home-project-search", cx);
        window.input("project", cx);
        assert!(window.try_find(("home-reopen-project", 1usize)).is_none());
        window.click("home-reopen-project", cx);
        assert_eq!(
            crate::workspace_runtime::active_project(cx).unwrap().root(),
            Some(initial.as_path()),
        );
    })
    .unwrap();
    std::fs::remove_dir_all(base).ok();
}

#[gpui_kit::test]
fn title_bar_home_switcher_matches_idea_sections_and_reopens_a_recent_project(
    cx: &mut TestAppContext,
) {
    let (handle, view, base) = open_fresh_workspace(cx, "home-switcher");
    let initial = base.join("project");
    let other = base.join("other");
    std::fs::create_dir_all(&other).unwrap();
    cx.update_window(handle, |_, window, cx| {
        view.update(cx, |frame, cx| frame.switch_folder(&other, window, cx));
        window.render_frame(cx);
        window.dispatch_action(
            Box::new(keyide_ui::api::actions::builtin::CloseProjectAction),
            cx,
        );
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("titlebar-home", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let panel = window.find("titlebar-dropdown").bounds();
        assert_eq!(panel.size.width, px(307.));
        assert_eq!(panel.origin.x, px(77.));
        assert_eq!(panel.origin.y, px(40.));
        assert_eq!(
            window.find("titlebar-project-menu-new-submenu").label(),
            Some("新建…")
        );
        assert_eq!(
            window.find("titlebar-project-menu-open").label(),
            Some("打开(O)…")
        );
        assert_eq!(
            window.find("titlebar-project-menu-clone").label(),
            Some("克隆仓库")
        );
        assert_eq!(
            window.find("titlebar-project-menu-home").label(),
            Some("IntelliJ IDEA Home")
        );
        // 首项 New… 初始选中；进入子菜单后应出现 New Project… / File / Markdown File。
        window.press("enter", cx);
        window.render_frame(cx);
        assert!(window.try_find("titlebar-project-submenu").is_some());
        assert!(
            window
                .try_find("titlebar-project-submenu-new-project")
                .is_some()
        );
        assert!(
            window
                .try_find("titlebar-project-submenu-new-file")
                .is_some()
        );
        assert!(
            window
                .try_find("titlebar-project-submenu-new-markdown")
                .is_some()
        );
        window.press("left", cx);
        window.render_frame(cx);
        assert!(window.try_find("titlebar-project-submenu").is_none());
        assert!(window.try_find("titlebar-dropdown").is_some());
        // 最近项目按 MRU 排列：other 在前，initial 在后；点击 initial 重新打开。
        let recent = window.find("titlebar-project-entry-8");
        assert!(recent.label().unwrap().contains("project"));
        window.click("titlebar-project-entry-8", cx);
        window.render_frame(cx);
        assert!(window.try_find("titlebar-dropdown").is_none());
    })
    .unwrap();
    cx.run_until_parked();
    let root = cx.read(|cx| {
        crate::workspace_runtime::active_project(cx)
            .unwrap()
            .root()
            .map(std::path::Path::to_path_buf)
    });
    assert_eq!(root.as_deref(), Some(initial.as_path()));
    std::fs::remove_dir_all(base).ok();
}

#[gpui_kit::test]
fn title_bar_project_switcher_lists_open_projects_and_home_from_a_project_window(
    cx: &mut TestAppContext,
) {
    let (handle, _, base) = open_fresh_workspace(cx, "project-switcher");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("titlebar-project", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("titlebar-project-menu-new-project").label(),
            Some("新建项目…")
        );
        assert_eq!(
            window.find("titlebar-project-menu-home").label(),
            Some("IntelliJ IDEA Home")
        );
        let panel = window.find("titlebar-dropdown").bounds();
        assert_eq!(panel.size.width, px(307.));
        assert_eq!(panel.origin.x, px(77.));
        assert_eq!(panel.origin.y, px(40.));
        assert!(window.find("titlebar-project-entry-7").label().is_some());
        assert!(window.try_find("titlebar-project-submenu").is_none());
        window.press("down", cx);
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(window.try_find("titlebar-dropdown").is_none());
    })
    .unwrap();
    std::fs::remove_dir_all(base).ok();
}

#[gpui_kit::test]
fn project_switcher_home_item_opens_home_without_closing_the_project_window(
    cx: &mut TestAppContext,
) {
    let (handle, _, base) = open_fresh_workspace(cx, "project-home-window");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("titlebar-project", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("titlebar-project-menu-home", cx);
    })
    .unwrap();
    cx.run_until_parked();
    let windows = cx.windows();
    assert_eq!(windows.len(), 2, "Home 应作为独立窗口打开");
    let home = windows
        .into_iter()
        .find(|window| *window != handle)
        .expect("新 Home 窗口");
    cx.update_window(home, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("workspace-home").is_some());
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("dock-area").is_some(), "原项目窗口保持打开");
    })
    .unwrap();
    std::fs::remove_dir_all(base).ok();
}

#[gpui_kit::test]
fn closing_the_last_project_from_the_menu_saves_it_and_returns_to_home(cx: &mut TestAppContext) {
    let (handle, _, base) = open_fresh_workspace(cx, "close-project");
    let project = cx.read(|cx| crate::workspace_runtime::active_project(cx).unwrap());
    let folder = project.root().unwrap().to_path_buf();
    let file = folder.join("draft.txt");
    std::fs::write(&file, "old").unwrap();
    let documents = project.documents();
    documents.open(&file).unwrap();
    documents.set_text(&file, "saved on close").unwrap();

    cx.update_window(handle, |_, window, cx| {
        use crate::action::{Place, carrier::to_menus, tree::tree};
        use gpui_kit::MenuItem;
        let file = to_menus(&tree(Place::MainMenu, cx), cx)
            .into_iter()
            .find(|menu| menu.name == "文件(F)")
            .unwrap();
        let action = file.items.into_iter().find_map(|item| match item {
            MenuItem::Action {
                name,
                action,
                disabled: false,
                ..
            } if name == "关闭项目(J)" => Some(action),
            _ => None,
        });
        window.dispatch_action(action.expect("文件菜单必须启用关闭项目"), cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "saved on close");
    assert!(project.is_disposed());
    assert_eq!(cx.windows(), vec![handle], "最后一个项目保留原窗口");

    let application = project.application();
    let saved = application.window_sessions().active_session().unwrap();
    assert!(saved.project_id.is_none());
    assert!(saved.project_root.is_none());
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("workspace-home").is_some());
        assert!(window.try_find("dock-area").is_none());
        let close = crate::action::present(
            crate::action::ActionId::new("CloseProject"),
            crate::action::Place::MainMenu,
            cx,
        );
        assert!(!close.visible && !close.enabled);
    })
    .unwrap();

    cx.update_window(handle, |_, window, _| window.remove_window())
        .unwrap();
    cx.run_until_parked();
    cx.update(|cx| {
        crate::app::launch_in(
            cx,
            crate::app::Startup::Restore {
                cli_folder: None,
                env_folder: None,
            },
            base.join("config"),
            &[],
        );
    });
    let restored = cx.open_window(size(px(1384.), px(992.)), |window, cx| {
        let view = cx.new(|cx| Workspace::new(window, cx));
        gpui_kit::base::Root::new(view, window, cx)
    });
    cx.run_until_parked();
    cx.update_window(restored.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("workspace-home").is_some(),
            "重启不应重开已关闭的项目"
        );
        window.click("home-reopen-project", cx);
        assert!(window.try_find("workspace-home").is_none());
        assert!(window.try_find("dock-area").is_some());
        let project = crate::workspace_runtime::active_project(cx).unwrap();
        assert_eq!(project.root(), Some(folder.as_path()));
    })
    .unwrap();
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn closing_a_project_with_a_save_error_keeps_the_window_and_unsaved_text(cx: &mut TestAppContext) {
    let (handle, _, base) = open_fresh_workspace(cx, "close-project-save-error");
    let project = cx.read(|cx| crate::workspace_runtime::active_project(cx).unwrap());
    let file = project.root().unwrap().join("deleted.txt");
    std::fs::write(&file, "old").unwrap();
    let documents = project.documents();
    documents.open(&file).unwrap();
    documents.set_text(&file, "unsaved").unwrap();
    std::fs::remove_file(&file).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.dispatch_action(
            Box::new(keyide_ui::api::actions::builtin::CloseProjectAction),
            cx,
        );
        window.render_frame(cx);
        assert!(window.try_find("workspace-home").is_none());
        let active = crate::workspace_runtime::active_project(cx).unwrap();
        assert_eq!(active.id(), project.id());
    })
    .unwrap();
    assert!(!project.is_disposed());
    let document = documents.get(&file).unwrap();
    assert!(document.borrow().is_dirty());
    assert_eq!(document.borrow().text(), "unsaved");
    std::fs::remove_dir_all(&base).ok();
}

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

    let (handle, view) = open_workspace(cx);
    let project = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone()
    });
    assert_eq!(
        cx.update(|cx| view.read(cx).state_dir(cx)),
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

#[gpui_kit::test]
fn switching_folder_rebinds_window_session_and_keeps_project_state_dirs_isolated(
    cx: &mut TestAppContext,
) {
    let (handle, view, base) = open_fresh_workspace(cx, "window-rebind");
    let root_a = base.join("project");
    let root_b = base.join("other-project");
    std::fs::create_dir_all(&root_b).expect("建第二个工程");
    std::fs::write(root_b.join("README.md"), "# other\n").expect("写第二个工程文件");
    let application = cx.update(|cx| {
        keyide_ui::api::host::current_application(cx)
            .expect("应用")
            .clone()
    });
    let sessions = application.window_sessions();
    let before = sessions.active_session().expect("初始窗口会话");
    assert_eq!(before.project_root.as_deref(), Some(root_a.as_path()));
    let window_id = before.window_id;
    let project_a_id = before.project_id.expect("工程 A id");
    let project_a_state = application
        .projects()
        .into_iter()
        .find(|project| project.id() == project_a_id)
        .expect("工程 A")
        .state_dir()
        .to_path_buf();

    cx.update_window(handle, |_, window, cx| {
        view.update(cx, |workspace, cx| {
            workspace.switch_folder(&root_b, window, cx);
        });
    })
    .expect("切换工程 B");
    cx.run_until_parked();

    let project_b = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程 B")
            .clone()
    });
    assert_eq!(
        project_b.root().map(std::path::Path::to_path_buf),
        Some(root_b.clone())
    );
    assert_ne!(project_b.id(), project_a_id);
    assert_ne!(project_b.state_dir(), project_a_state);
    let after = sessions.active_session().expect("切换后的窗口会话");
    assert_eq!(
        after.window_id, window_id,
        "同一窗口切换工程保持逻辑窗口 id"
    );
    assert_eq!(after.project_id, Some(project_b.id()));
    assert_eq!(after.project_root.as_deref(), Some(root_b.as_path()));
    assert_eq!(sessions.windows().len(), 1);
    assert!(root_a.exists() && root_b.exists());

    cx.update_window(handle, |_, window, _| window.remove_window())
        .expect("关闭窗口");
    cx.run_until_parked();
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
    open_fresh_workspace_sized(cx, tag, size(px(1384.), px(992.)))
}

fn open_fresh_workspace_sized(
    cx: &mut TestAppContext,
    tag: &str,
    window_size: gpui_kit::Size<gpui_kit::Pixels>,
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
        .open_window(window_size, |window, cx| {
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
fn fresh_layout_matches_clion_reference_geometry_at_1872x1080(cx: &mut TestAppContext) {
    use gpui_kit::component::dock::DockPlacement;

    let (handle, view, base) =
        open_fresh_workspace_sized(cx, "clion-geometry", size(px(1872.), px(1080.)));
    cx.simulate_window_resize(handle, size(px(1872.), px(1080.)));
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        let dock_area_entity = view.read(cx).dock_area.clone();
        crate::dock::layout::apply_default(
            &dock_area_entity,
            size(px(1872.), px(1080.)),
            window,
            cx,
        );
        window.render_frame(cx);
        let area = view.read(cx).dock_area.read(cx);
        assert_eq!(area.dock_size(DockPlacement::Left), Some(px(289.)));
        assert_eq!(area.dock_size(DockPlacement::Right), Some(px(524.)));
        assert_eq!(area.dock_size(DockPlacement::Bottom), Some(px(388.)));

        let dock_area = window.find("dock-area").bounds();
        assert_eq!(
            (
                f32::from(dock_area.origin.x),
                f32::from(dock_area.origin.y),
                f32::from(dock_area.size.width),
                f32::from(dock_area.size.height)
            ),
            (41., 43., 1791., 1005.),
            "标题栏下 3px 顶边、左竖条 41、右竖条 40 后，停靠区应为 1791x1005"
        );

        let mut headers: Vec<(f32, f32, f32)> = window
            .find_all(crate::dock::skin::HEADER_ID)
            .iter()
            .map(|header| {
                let bounds = header.bounds();
                (
                    f32::from(bounds.origin.x),
                    f32::from(bounds.origin.y),
                    f32::from(bounds.size.width),
                )
            })
            .collect();
        headers.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        assert_eq!(
            headers,
            vec![
                (41., 43., 284.),
                (41., 356.5, 284.),
                (41., 665., 1791.),
                (1313., 43., 519.),
            ],
            "CLion 1872x1080 面板几何：左 284 / 中 978 / 右 519 / 底 1791，缝 5，底栏 y665"
        );

        for handle in [
            "keyide-dock-handle-left",
            "keyide-dock-handle-right",
            "keyide-dock-handle-bottom",
        ] {
            assert!(
                window.try_find(handle).is_some(),
                "外沿拖拽手柄 {handle} 必须保留"
            );
        }

        let left_handle = window.find("keyide-dock-handle-left").bounds();
        let start = point(left_handle.origin.x + px(2.), px(300.));
        window.drag(start, point(px(390.), px(300.)), cx);
        window.render_frame(cx);
        let resized = view
            .read(cx)
            .dock_area
            .read(cx)
            .dock_size(DockPlacement::Left)
            .expect("左停靠区尺寸");
        assert!(
            resized > px(289.),
            "无分隔线的外沿拖拽手柄仍须可拖动改变停靠区宽度，实际 {resized:?}"
        );
    })
    .unwrap();
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn project_tree_rows_keep_fixed_height_when_structure_opens_or_closes(cx: &mut TestAppContext) {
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
    use crate::plugin::PanelName;

    let (handle, view, base) = open_fresh_workspace(cx, "split");
    cx.read(|cx| {
        assert!(crate::workspace::tests::panel_visible(
            cx,
            PanelName("project")
        ));
        assert!(crate::workspace::tests::panel_visible(
            cx,
            PanelName("structure")
        ));
        assert!(crate::workspace::tests::panel_visible(
            cx,
            PanelName("build")
        ));
        assert!(crate::workspace::tests::panel_visible(
            cx,
            PanelName("targets")
        ));
        assert!(!crate::workspace::tests::panel_visible(
            cx,
            PanelName("commit")
        ));
        assert!(!crate::workspace::tests::panel_visible(
            cx,
            PanelName("database")
        ));
        let area = view.read(cx).dock_area.read(cx);
        assert!(crate::workspace::tests::shown(
            cx,
            area,
            PanelName("project")
        ));
        assert!(crate::workspace::tests::shown(
            cx,
            area,
            PanelName("structure")
        ));
        assert!(!crate::workspace::tests::shown(
            cx,
            area,
            PanelName("commit")
        ));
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
        assert!(crate::workspace::tests::panel_visible(
            cx,
            PanelName("commit")
        ));
        assert!(!crate::workspace::tests::panel_visible(
            cx,
            PanelName("project")
        ));
        assert!(crate::workspace::tests::panel_visible(
            cx,
            PanelName("structure")
        ));
        let area = view.read(cx).dock_area.read(cx);
        assert!(crate::workspace::tests::shown(
            cx,
            area,
            PanelName("commit")
        ));
        assert!(crate::workspace::tests::shown(
            cx,
            area,
            PanelName("structure")
        ));
        assert!(!crate::workspace::tests::shown(
            cx,
            area,
            PanelName("project")
        ));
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
        assert!(crate::workspace::tests::panel_visible(
            cx,
            PanelName("project")
        ));
        assert!(!crate::workspace::tests::panel_visible(
            cx,
            PanelName("commit")
        ));
        assert!(!crate::workspace::tests::panel_visible(
            cx,
            PanelName("structure")
        ));
        let area = view.read(cx).dock_area.read(cx);
        assert!(crate::workspace::tests::shown(
            cx,
            area,
            PanelName("project")
        ));
        assert!(!crate::workspace::tests::shown(
            cx,
            area,
            PanelName("structure")
        ));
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
        let notifications = keyide_ui::api::host::current_application(cx)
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
fn dragging_along_the_rail_switches_at_the_separator_then_the_bottom_dock(cx: &mut TestAppContext) {
    use crate::plugin::PanelName;
    use gpui_kit::MouseButton::Left;
    use gpui_kit::component::dock::DockPlacement;
    use gpui_kit::test::TestEventExt as _;
    use keyide_ui::api::chrome::rail::{RAIL_LEFT_ID, RAIL_RIGHT_ID};

    let (handle, view, base) = open_fresh_workspace(cx, "drag-rail-zones");
    cx.update_window(handle, |_, window, cx| {
        let area = view.read(cx).dock_area.clone();
        let name = PanelName("database");
        let wid = layout_window_id(cx);
        area.update(cx, |area, cx| {
            for split in [false, true] {
                for panel in crate::dock::tool_windows::group_entries_for(
                    wid,
                    cx,
                    DockPlacement::Bottom,
                    split,
                ) {
                    if panel.visible {
                        locator::hide(area, panel.name, window, cx);
                    }
                }
            }
        });
        window.render_frame(cx);
        assert!(!area.read(cx).is_dock_open(DockPlacement::Bottom));

        let assert_target = |window: &gpui_kit::Window, label| {
            assert_eq!(
                window.find("tool-window-drop-tooltip").label(),
                Some(label),
                "pointer: {:?}",
                window.mouse_position()
            );
        };
        let assert_drop = |cx: &gpui_kit::App, anchor, split| {
            let snapshot = crate::dock::tool_windows::saved_snapshot_for(layout_window_id(cx), cx);
            let panel = snapshot
                .iter()
                .find(|panel| panel.name == "database")
                .unwrap();
            assert_eq!((panel.anchor, panel.is_split), (anchor, split));
            assert!(shown(cx, area.read(cx), name));
        };
        for (rail_id, side, split, side_top, side_bottom, footer_label) in [
            (
                RAIL_RIGHT_ID,
                DockPlacement::Right,
                true,
                "移至 右侧 顶部",
                "移至 右侧 底部",
                "移至 底部 右侧",
            ),
            (
                RAIL_LEFT_ID,
                DockPlacement::Left,
                false,
                "移至 左侧 顶部",
                "移至 左侧 底部",
                "移至 底部 左侧",
            ),
        ] {
            let rail = window.find(rail_id).bounds();
            let near_top = point(rail.center().x, rail.origin.y + px(20.));
            let from = window.find("rail-cell-database").bounds().center();
            window.pointer_move(from, None, cx);
            window.pointer_down(from, Left, cx);
            window.pointer_move(near_top, Some(Left), cx);
            window.pointer_move(near_top, Some(Left), cx);
            assert_target(window, side_top);
            let top_preview = window.find("tool-window-drop-region").bounds();

            let line = window
                .find("tool-window-drop-separator")
                .bounds()
                .center()
                .y;
            let below_line = point(rail.center().x, line + px(3.));
            assert!(below_line.y < rail.center().y, "须在旧竖条中线以上测试");
            window.pointer_move(below_line, Some(Left), cx);
            assert_target(window, side_bottom);
            assert!(
                window.find("tool-window-drop-region").bounds().origin.y > top_preview.origin.y
            );

            let footer = point(rail.center().x, rail.origin.y + rail.size.height * 0.85);
            window.pointer_move(footer, Some(Left), cx);
            assert_target(window, footer_label);
            let bottom_preview = window.find("tool-window-drop-region").bounds();
            assert!(bottom_preview.origin.y > below_line.y);
            let before_footer = point(footer.x, bottom_preview.origin.y - px(3.));
            let after_footer = point(footer.x, bottom_preview.origin.y + px(3.));
            window.pointer_move(before_footer, Some(Left), cx);
            assert_target(window, side_bottom);
            window.pointer_move(after_footer, Some(Left), cx);
            assert_target(window, footer_label);

            // Leave the rail and come back before releasing. An unrelated drop zone
            // must not keep the rail's preview, even if its dock is closed.
            window.pointer_move(
                point(window.viewport_size().width / 2., px(20.)),
                Some(Left),
                cx,
            );
            assert!(window.try_find("tool-window-drop-tooltip").is_none());
            if split {
                window.pointer_move(below_line, Some(Left), cx);
                assert_target(window, side_bottom);
                window.pointer_up(below_line, Left, cx);
                assert_drop(cx, side, true);

                assert!(!area.read(cx).is_dock_open(DockPlacement::Bottom));
                let from = window.find("rail-cell-database").bounds().center();
                window.pointer_move(from, None, cx);
                window.pointer_down(from, Left, cx);
                window.pointer_move(footer, Some(Left), cx);
            }
            window.pointer_move(footer, Some(Left), cx);
            assert_target(window, footer_label);
            window.pointer_up(footer, Left, cx);
            assert_drop(cx, DockPlacement::Bottom, split);
            assert!(window.try_find("tool-window-drop-tooltip").is_none());
        }

        let rail = window.find(RAIL_RIGHT_ID).bounds();
        let from = window.find("rail-cell-database").bounds().center();
        window.drag(from, point(rail.center().x, rail.origin.y + px(20.)), cx);
        assert_drop(cx, DockPlacement::Right, false);
    })
    .unwrap();
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn dragging_structure_to_the_right_rail_rebuilds_anchors_and_visibility(cx: &mut TestAppContext) {
    use crate::dock::dnd::{DropTarget, commit_move};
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
        assert!(crate::workspace::tests::panel_visible(
            cx,
            PanelName("structure")
        ));
        assert!(crate::workspace::tests::panel_visible(
            cx,
            PanelName("project")
        ));
        assert!(!crate::workspace::tests::panel_visible(
            cx,
            PanelName("targets")
        ));
        let area = view.read(cx).dock_area.read(cx);
        assert!(crate::workspace::tests::shown(
            cx,
            area,
            PanelName("structure")
        ));
        assert!(!crate::workspace::tests::shown(
            cx,
            area,
            PanelName("targets")
        ));
        assert!(area.layout(DockPlacement::Right).is_some());
        assert!(area.layout(DockPlacement::Left).is_some());
    });

    cx.update_window(handle, |_, window, cx| {
        window.dispatch_action(Box::new(crate::dock::ResetToolWindowLayoutAction), cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert!(crate::workspace::tests::panel_visible(
            cx,
            PanelName("structure")
        ));
        assert!(crate::workspace::tests::panel_visible(
            cx,
            PanelName("project")
        ));
        assert!(crate::workspace::tests::panel_visible(
            cx,
            PanelName("targets")
        ));
        let area = view.read(cx).dock_area.read(cx);
        assert!(crate::workspace::tests::shown(
            cx,
            area,
            PanelName("structure")
        ));
        assert!(crate::workspace::tests::shown(
            cx,
            area,
            PanelName("targets")
        ));
        let left = area.layout(DockPlacement::Left).expect("左 dock");
        assert!(matches!(
            left.root().kind(),
            gpui_kit::component::dock::PaneRef::Split { .. }
        ));
    });
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn editor_lsp_actions_dispatch_through_workspace(cx: &mut TestAppContext) {
    use keyide_platform::language::{
        DocumentHighlight, DocumentHighlightKind, LanguageCapabilities, LanguageFuture,
        LanguageService, LineColumn, ParameterInformation, SignatureHelp, SignatureInformation,
        TextRange, WorkspaceEdit,
    };
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct ActionLanguageService {
        signature_calls: Arc<AtomicUsize>,
        highlight_calls: Arc<AtomicUsize>,
    }
    impl LanguageService for ActionLanguageService {
        fn capabilities(&self) -> LanguageCapabilities {
            LanguageCapabilities {
                signature_help: true,
                document_highlights: true,
                rename: true,
                ..Default::default()
            }
        }
        fn signature_help(
            &self,
            _path: &std::path::Path,
            _position: LineColumn,
        ) -> LanguageFuture<Option<SignatureHelp>> {
            self.signature_calls.fetch_add(1, Ordering::SeqCst);
            Box::pin(async move {
                Ok(Some(SignatureHelp {
                    signatures: vec![SignatureInformation {
                        label: "fn add(left: i32, right: i32) -> i32".into(),
                        documentation: Some("两数相加".into()),
                        parameters: vec![
                            ParameterInformation {
                                label: "left: i32".into(),
                                documentation: None,
                            },
                            ParameterInformation {
                                label: "right: i32".into(),
                                documentation: None,
                            },
                        ],
                    }],
                    active_signature: Some(0),
                    active_parameter: Some(0),
                }))
            })
        }
        fn document_highlights(
            &self,
            _path: &std::path::Path,
            _position: LineColumn,
        ) -> LanguageFuture<Vec<DocumentHighlight>> {
            self.highlight_calls.fetch_add(1, Ordering::SeqCst);
            Box::pin(async move {
                Ok(vec![DocumentHighlight {
                    range: TextRange::new(LineColumn::new(0, 3), LineColumn::new(0, 6)),
                    kind: DocumentHighlightKind::Read,
                }])
            })
        }
        fn rename(
            &self,
            _path: &std::path::Path,
            _position: LineColumn,
            _new_name: &str,
        ) -> LanguageFuture<WorkspaceEdit> {
            Box::pin(async move {
                Ok(WorkspaceEdit {
                    changes: Vec::new(),
                })
            })
        }
    }

    let (handle, _view, base) = open_fresh_workspace(cx, "lsp-actions");
    let root = base.join("project");
    let file = root.join("main.rs");
    let text = "fn add(left: i32, right: i32) -> i32 { left + right }\nfn main() { add(1, 2); }\n";
    std::fs::write(&file, text).expect("写 main.rs");
    let vfs = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .vfs()
            .clone()
    });
    let session = cx.update(|cx| crate::workspace_session::editor(cx).expect("编辑器会话"));
    let signature_calls = Arc::new(AtomicUsize::new(0));
    let highlight_calls = Arc::new(AtomicUsize::new(0));
    let service: Arc<dyn keyide_platform::language::LanguageService> =
        Arc::new(ActionLanguageService {
            signature_calls: Arc::clone(&signature_calls),
            highlight_calls: Arc::clone(&highlight_calls),
        });
    cx.update_window(handle, |_, window, cx| {
        session.update(cx, |session, cx| {
            session
                .open_file(&file, &vfs, window, cx)
                .expect("打开 main.rs");
            assert!(session.attach_language_service_for_test(&file, "rust", service));
            let editor = session.active_tab().unwrap().editor().clone();
            let offset = text.find("add(1").unwrap() + 4;
            editor.update(cx, |state, cx| state.set_selected_range(offset..offset, cx));
        });
        window.render_frame(cx);
    })
    .unwrap();

    // `Ctrl+P` / `ShowParameterInfoAction` → 参数弹层状态。
    cx.update_window(handle, |_, window, cx| {
        window.dispatch_action(Box::new(crate::editor_actions::ShowParameterInfoAction), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        let view = session
            .read(cx)
            .signature_help_view()
            .expect("参数信息应已显示");
        assert_eq!(view.help.signatures.len(), 1);
        assert_eq!(signature_calls.load(Ordering::SeqCst), 1);
    });

    // `Ctrl+Shift+F7` / `HighlightUsagesInFileAction` → 文档高亮装饰。
    cx.update_window(handle, |_, window, cx| {
        window.dispatch_action(
            Box::new(crate::editor_actions::HighlightUsagesInFileAction),
            cx,
        );
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert_eq!(highlight_calls.load(Ordering::SeqCst), 1);
        assert_eq!(
            session.read(cx).document_highlight_ranges(&file, cx),
            vec![3..6]
        );
    });

    // `Shift+F6` / `RenameSymbolAction` → prepare 后打开锚定重命名弹层。
    cx.update_window(handle, |_, window, cx| {
        let editor = session.read(cx).active_tab().unwrap().editor().clone();
        let offset = text.find("add(1").unwrap() + 1;
        editor.update(cx, |state, cx| state.set_selected_range(offset..offset, cx));
        window.dispatch_action(Box::new(crate::editor_actions::RenameSymbolAction), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        let prompt = session
            .read(cx)
            .rename_prompt_view()
            .expect("重命名弹层应已打开");
        assert_eq!(prompt.original_name, "add");
    });
    cx.update_window(handle, |_, window, cx| {
        session.update(cx, |session, cx| session.cancel_rename(window, cx));
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| assert!(session.read(cx).rename_prompt_view().is_none()));
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn view_mode_toggles_between_hamburger_and_merged_and_persists(cx: &mut TestAppContext) {
    use keyide_ui::api::actions::builtin::ToggleViewModeAction;
    use keyide_ui::api::chrome::title_bar::TitleBarMode;
    let base =
        std::env::temp_dir().join(format!("keyide-workspace-view-mode-{}", std::process::id()));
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
        assert!(window.try_find("keyide-title-bar-menu").is_none());
        view.update(cx, |view, cx| {
            assert_eq!(view.view_mode(), TitleBarMode::Hamburger);
            view.on_toggle_view_mode(&ToggleViewModeAction, window, cx);
            assert_eq!(view.view_mode(), TitleBarMode::Merged);
        });
        window.render_frame(cx);
        assert!(
            window.try_find("keyide-title-bar-menu").is_some(),
            "合并态标题栏挂出 12 菜单标题条"
        );
    })
    .expect("渲染合并态");
    let view_dir = cx.read(|cx| view.read(cx).state_dir(cx));
    let stored = keyide_platform::settings::SettingsStore::new(&view_dir)
        .load_json::<String>("view-mode")
        .expect("读取 view-mode 设置")
        .expect("view-mode 已持久化");
    assert_eq!(stored, "merged");
    cx.update_window(handle, |_, window, cx| {
        view.update(cx, |view, cx| {
            view.on_toggle_view_mode(&ToggleViewModeAction, window, cx);
            assert_eq!(view.view_mode(), TitleBarMode::Hamburger);
        });
        window.render_frame(cx);
    })
    .expect("切回汉堡态");
    let stored = keyide_platform::settings::SettingsStore::new(&view_dir)
        .load_json::<String>("view-mode")
        .expect("读取 view-mode 设置")
        .expect("view-mode 已持久化");
    assert_eq!(stored, "hamburger");
    std::fs::remove_dir_all(&base).ok();
}
