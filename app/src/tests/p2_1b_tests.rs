//! INF-P2.1b 产品集成测试：每窗口独立工作区运行时、多窗口同时打开不同工程互不串状态、
//! 以及重启按窗口会话恢复多工程多窗口（工程/几何/标签/布局）。

use std::path::Path;

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, Pixels, Size, TestAppContext, px, size};
use keyide_platform::Application;

use crate::workspace::Workspace;
use crate::workspace_runtime::{self, WorkspaceRuntime};

fn open_workspace(
    cx: &mut TestAppContext,
    initial_size: Size<Pixels>,
) -> (AnyWindowHandle, Entity<Workspace>) {
    let mut slot = None;
    let handle: AnyWindowHandle = cx
        .open_window(initial_size, |window, cx| {
            let view = cx.new(|cx| Workspace::new(window, cx));
            slot = Some(view.clone());
            gpui_kit::base::Root::new(view, window, cx)
        })
        .into();
    cx.run_until_parked();
    (handle, slot.expect("Workspace 实体"))
}

fn runtime_of(view: &Entity<Workspace>, cx: &gpui_kit::App) -> Entity<WorkspaceRuntime> {
    workspace_runtime::runtime_for_host_window_id(cx, view.read(cx).host_window_id())
        .expect("窗口运行时")
}

fn open_in_window(
    cx: &mut TestAppContext,
    handle: AnyWindowHandle,
    runtime: &Entity<WorkspaceRuntime>,
    path: &Path,
) {
    cx.update_window(handle, |_, window, cx| {
        let (editor, vfs) = {
            let runtime = runtime.read(cx);
            (
                runtime.session.editor().clone(),
                runtime.project().vfs().clone(),
            )
        };
        editor
            .update(cx, |editor, cx| editor.open_file(path, &vfs, window, cx))
            .expect("打开标签");
    })
    .expect("窗口更新");
}

fn build_runtime_for_root(
    cx: &mut TestAppContext,
    application: &Application,
    root: &Path,
) -> Entity<WorkspaceRuntime> {
    let project = application.open_folder(root).expect("打开第二工程");
    let project_root = project.root().map(Path::to_path_buf);
    cx.update(|cx| {
        let runtime = workspace_runtime::create_runtime(
            cx,
            application.clone(),
            project,
            project_root,
            false,
            None,
        );
        workspace_runtime::queue_pending_runtime(cx, runtime.clone());
        runtime
    })
}

#[gpui_kit::test]
fn closing_one_project_leaves_the_other_workspace_and_its_session_open(cx: &mut TestAppContext) {
    let base =
        std::env::temp_dir().join(format!("keyide-close-two-projects-{}", std::process::id()));
    let root_a = base.join("project-a");
    let root_b = base.join("project-b");
    std::fs::create_dir_all(&root_a).unwrap();
    std::fs::create_dir_all(&root_b).unwrap();
    cx.update(|cx| crate::app::init_with_folder_in(cx, &root_a, base.join("config"), &[]).unwrap());
    let (handle_a, view_a) = open_workspace(cx, size(px(1384.), px(992.)));
    let project_a = cx.read(|cx| runtime_of(&view_a, cx).read(cx).project());
    let application = project_a.application();
    let runtime_b = build_runtime_for_root(cx, application, &root_b);
    let (handle_b, _) = open_workspace(cx, size(px(1384.), px(992.)));
    let project_b = cx.read(|cx| runtime_b.read(cx).project());
    let file_b = root_b.join("open.txt");
    std::fs::write(&file_b, "B").unwrap();
    open_in_window(cx, handle_b, &runtime_b, &file_b);

    cx.update_window(handle_a, |_, window, cx| {
        window.render_frame(cx);
        window.dispatch_action(
            Box::new(keyide_ui::api::actions::builtin::CloseProjectAction),
            cx,
        );
    })
    .unwrap();
    cx.run_until_parked();

    assert_eq!(cx.windows(), vec![handle_b]);
    assert!(project_a.is_disposed());
    assert!(!project_b.is_disposed());
    let sessions = application.window_sessions().windows();
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].project_id, Some(project_b.id()));
    cx.update_window(handle_b, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("workspace-home").is_none());
        let editor = runtime_b.read(cx).session.editor();
        assert_eq!(editor.read(cx).tabs()[0].path(), file_b);
    })
    .unwrap();
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn settings_window_binds_to_the_parent_window_project_and_rebinds_on_reopen(
    cx: &mut TestAppContext,
) {
    let base = std::env::temp_dir().join(format!(
        "keyide-settings-window-isolation-{}",
        std::process::id()
    ));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root_a = base.join("project-a");
    let root_b = base.join("project-b");
    let config = base.join("config");
    std::fs::create_dir_all(&root_a).expect("建工程 A");
    std::fs::create_dir_all(&root_b).expect("建工程 B");

    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root_a, config.clone(), &[]).expect("装配工程 A");
    });
    cx.run_until_parked();
    let (handle_a, _view_a) = open_workspace(cx, size(px(1384.), px(992.)));
    cx.update_window(handle_a, |_, window, cx| window.render_frame(cx))
        .expect("渲染 A");
    cx.run_until_parked();
    let application = cx.update(|cx| {
        keyide_ui::api::host::current_application(cx)
            .expect("应用")
            .clone()
    });
    let _runtime_b = build_runtime_for_root(cx, &application, &root_b);
    let (handle_b, _view_b) = open_workspace(cx, size(px(1384.), px(992.)));
    cx.update_window(handle_b, |_, window, cx| window.render_frame(cx))
        .expect("渲染 B");
    cx.run_until_parked();

    cx.update_window(handle_a, |_, window, cx| {
        crate::settings::open_at(window, cx, Some("look-feel"), None);
    })
    .expect("从 A 打开设置");
    cx.run_until_parked();
    let windows = cx.windows();
    assert_eq!(windows.len(), 3, "两个工作区窗口 + 一个设置窗口");
    let settings_a = windows
        .iter()
        .copied()
        .find(|handle| *handle != handle_a && *handle != handle_b)
        .expect("设置窗口句柄");
    cx.update_window(settings_a, |_, window, cx| {
        let root = window
            .root::<gpui_kit::base::Root>()
            .expect("窗口根")
            .expect("Root");
        let view = root
            .read(cx)
            .view()
            .clone()
            .downcast::<keyide_ui::api::settings::ui::SettingsView>()
            .expect("设置视图根");
        let view = view.read(cx);
        assert_eq!(
            view.project()
                .and_then(|project| project.root().map(Path::to_path_buf)),
            Some(root_a.clone()),
            "从窗口 A 打开的设置必须绑定工程 A"
        );
        assert_eq!(view.selected_page(), "look-feel");
    })
    .expect("检查 A 设置窗口");

    cx.update_window(settings_a, |_, window, cx| {
        window.click("settings-cancel", cx);
    })
    .expect("关闭设置窗口");
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 2, "关闭后只剩两个工作区窗口");

    cx.update_window(handle_b, |_, window, cx| {
        crate::settings::open_at(window, cx, Some("build.debugger"), None);
    })
    .expect("从 B 打开设置");
    cx.run_until_parked();
    let windows = cx.windows();
    let settings_b = windows
        .iter()
        .copied()
        .find(|handle| *handle != handle_a && *handle != handle_b)
        .expect("B 的设置窗口句柄");
    cx.update_window(settings_b, |_, window, cx| {
        let root = window
            .root::<gpui_kit::base::Root>()
            .expect("窗口根")
            .expect("Root");
        let view = root
            .read(cx)
            .view()
            .clone()
            .downcast::<keyide_ui::api::settings::ui::SettingsView>()
            .expect("设置视图根");
        let view = view.read(cx);
        assert_eq!(
            view.project()
                .and_then(|project| project.root().map(Path::to_path_buf)),
            Some(root_b.clone()),
            "从窗口 B 打开的设置必须绑定工程 B，不得串到 A"
        );
        assert_eq!(view.selected_page(), "build.debugger");
    })
    .expect("检查 B 设置窗口");
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn two_project_windows_keep_isolated_runtimes_documents_trees_and_switch_only_own_project(
    cx: &mut TestAppContext,
) {
    let base = std::env::temp_dir().join(format!("keyide-p2-1b-isolation-{}", std::process::id()));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root_a = base.join("project-a");
    let root_b = base.join("project-b");
    let root_c = base.join("project-c");
    let config = base.join("config");
    std::fs::create_dir_all(&root_a).expect("建工程 A");
    std::fs::create_dir_all(&root_b).expect("建工程 B");
    std::fs::create_dir_all(&root_c).expect("建工程 C");
    std::fs::write(root_a.join("a.txt"), "A\n").expect("写 A");
    std::fs::write(root_b.join("b.txt"), "B\n").expect("写 B");
    std::fs::write(root_c.join("c.txt"), "C\n").expect("写 C");

    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root_a, config.clone(), &[]).expect("装配工程 A");
    });
    cx.run_until_parked();
    let (handle_a, view_a) = open_workspace(cx, size(px(1384.), px(992.)));
    cx.update_window(handle_a, |_, window, cx| window.render_frame(cx))
        .expect("渲染 A");
    cx.run_until_parked();
    let runtime_a = cx.read(|cx| runtime_of(&view_a, cx));
    let application = cx.update(|cx| {
        keyide_ui::api::host::current_application(cx)
            .expect("应用")
            .clone()
    });

    // 第二工程窗口：独立运行时排队后由 Workspace 消费。
    let runtime_b = build_runtime_for_root(cx, &application, &root_b);
    let (handle_b, view_b) = open_workspace(cx, size(px(1384.), px(992.)));
    cx.update_window(handle_b, |_, window, cx| window.render_frame(cx))
        .expect("渲染 B");
    cx.run_until_parked();
    assert_eq!(
        cx.read(|cx| runtime_of(&view_b, cx).entity_id()),
        runtime_b.entity_id()
    );
    assert_ne!(runtime_a.entity_id(), runtime_b.entity_id());

    let root_a = cx.read(|cx| {
        runtime_a
            .read(cx)
            .project()
            .root()
            .expect("A 根")
            .to_path_buf()
    });
    let root_b = cx.read(|cx| {
        runtime_b
            .read(cx)
            .project()
            .root()
            .expect("B 根")
            .to_path_buf()
    });

    // 各自窗口打开自己的文件；显式读取各自运行时，避免兼容全局的活动窗口镜像。
    open_in_window(cx, handle_a, &runtime_a, &root_a.join("a.txt"));
    let b_tab_count = cx.read(|cx| runtime_b.read(cx).session.editor().read(cx).tabs().len());
    assert_eq!(b_tab_count, 0, "A 打开文件不应进入 B 的编辑会话");
    open_in_window(cx, handle_b, &runtime_b, &root_b.join("b.txt"));
    cx.run_until_parked();

    cx.read(|cx| {
        let session_a = runtime_a.read(cx).session.clone();
        let session_b = runtime_b.read(cx).session.clone();
        assert_ne!(
            session_a.editor().entity_id(),
            session_b.editor().entity_id(),
            "两个窗口拥有独立编辑会话实体"
        );
        assert_ne!(session_a.tree().entity_id(), session_b.tree().entity_id());
        assert_ne!(
            session_a.language().entity_id(),
            session_b.language().entity_id()
        );
        assert_eq!(
            session_a.tree().read(cx).root(),
            Some(root_a.as_path()),
            "A 窗口树根为 A"
        );
        assert_eq!(
            session_b.tree().read(cx).root(),
            Some(root_b.as_path()),
            "B 窗口树根为 B"
        );
        let a_rows = session_a.tree().read(cx).visible_rows();
        let b_rows = session_b.tree().read(cx).visible_rows();
        assert!(a_rows.iter().any(|row| row.label == "a.txt"));
        assert!(!a_rows.iter().any(|row| row.label == "b.txt"));
        assert!(b_rows.iter().any(|row| row.label == "b.txt"));
        assert!(!b_rows.iter().any(|row| row.label == "a.txt"));
        let a_tabs = session_a.editor().read(cx).tabs();
        let b_tabs = session_b.editor().read(cx).tabs();
        assert_eq!(a_tabs.len(), 1, "A 窗口只保留 A 标签");
        assert_eq!(a_tabs[0].path(), root_a.join("a.txt"));
        assert_eq!(b_tabs.len(), 1, "B 窗口只保留 B 标签");
        assert_eq!(b_tabs[0].path(), root_b.join("b.txt"));
        assert!(
            crate::workspace_runtime::runtimes(cx).len() >= 2,
            "运行时映射同时保留两个窗口运行时"
        );
    });

    // 窗口 A 切换到工程 C：只释放只被 A 使用的旧工程 A，窗口 B 的工程/标签/树不受影响。
    let project_a_before = cx.read(|cx| runtime_a.read(cx).project());
    let project_b_before = cx.read(|cx| runtime_b.read(cx).project());
    cx.update_window(handle_a, |_, window, cx| {
        view_a.update(cx, |workspace, cx| {
            workspace.switch_folder(&root_c, window, cx);
        });
    })
    .expect("窗口 A 切换工程");
    cx.run_until_parked();

    cx.read(|cx| {
        let project_a_after = runtime_a.read(cx).project();
        let project_b_after = runtime_b.read(cx).project();
        assert_eq!(
            project_a_after.root(),
            Some(root_c.as_path()),
            "窗口 A 已绑定 C"
        );
        assert!(
            project_a_before.is_disposed(),
            "旧工程 A 不再被任何窗口使用，切换后释放"
        );
        assert_eq!(
            project_b_after.id(),
            project_b_before.id(),
            "窗口 B 仍绑定工程 B"
        );
        assert!(!project_b_after.is_disposed(), "窗口 B 的工程不能被误释放");
        let session_a = runtime_a.read(cx).session.clone();
        let session_b = runtime_b.read(cx).session.clone();
        assert_eq!(session_a.tree().read(cx).root(), Some(root_c.as_path()));
        assert_eq!(session_b.tree().read(cx).root(), Some(root_b.as_path()));
        assert!(
            session_a.editor().read(cx).tabs().is_empty(),
            "C 工程尚无标签"
        );
        let b_tabs = session_b.editor().read(cx).tabs();
        assert_eq!(b_tabs.len(), 1);
        assert_eq!(b_tabs[0].path(), root_b.join("b.txt"));
        let sessions = application.window_sessions();
        assert_eq!(sessions.window_count(), 2, "两个逻辑窗口会话各自保留");
        let id_a = runtime_a.read(cx).handle.window_id().expect("A 窗口会话");
        let id_b = runtime_b.read(cx).handle.window_id().expect("B 窗口会话");
        assert_ne!(id_a, id_b);
        assert_eq!(
            sessions
                .window(id_a)
                .and_then(|session| session.project_root),
            Some(root_c.clone())
        );
        assert_eq!(
            sessions
                .window(id_b)
                .and_then(|session| session.project_root),
            Some(root_b.clone())
        );
    });

    // 窗口 A 在新工程 C 中打开文件，B 仍只看得到自己的文件。
    open_in_window(cx, handle_a, &runtime_a, &root_c.join("c.txt"));
    cx.run_until_parked();
    cx.read(|cx| {
        let a_tabs: Vec<_> = runtime_a
            .read(cx)
            .session
            .editor()
            .read(cx)
            .tabs()
            .iter()
            .map(|tab| tab.path().to_path_buf())
            .collect();
        let b_tabs: Vec<_> = runtime_b
            .read(cx)
            .session
            .editor()
            .read(cx)
            .tabs()
            .iter()
            .map(|tab| tab.path().to_path_buf())
            .collect();
        assert_eq!(a_tabs, vec![root_c.join("c.txt")]);
        assert_eq!(b_tabs, vec![root_b.join("b.txt")]);
    });

    cx.update_window(handle_a, |_, window, _| window.remove_window())
        .expect("关闭 A");
    cx.update_window(handle_b, |_, window, _| window.remove_window())
        .expect("关闭 B");
    cx.run_until_parked();
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn windows_on_same_project_share_documents_but_isolate_editors_tabs_and_tool_window_layouts(
    cx: &mut TestAppContext,
) {
    let base = std::env::temp_dir().join(format!("keyide-p2-1b-shared-{}", std::process::id()));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root_x = base.join("shared-project");
    let root_c = base.join("other-project");
    let config = base.join("config");
    std::fs::create_dir_all(&root_x).expect("建共享工程");
    std::fs::create_dir_all(&root_c).expect("建新工程");
    std::fs::write(root_x.join("shared.txt"), "# shared\n").expect("写共享文件");
    std::fs::write(root_c.join("c.txt"), "C\n").expect("写 C 文件");

    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root_x, config.clone(), &[]).expect("装配工程 X");
    });
    cx.run_until_parked();
    let (handle_a, view_a) = open_workspace(cx, size(px(1384.), px(992.)));
    cx.update_window(handle_a, |_, window, cx| window.render_frame(cx))
        .expect("渲染窗口 A");
    cx.run_until_parked();
    let runtime_a = cx.read(|cx| runtime_of(&view_a, cx));
    // 不排队新运行时：第二个窗口复用主工程并创建独立工作区运行时（共享 Project）。
    let (handle_b, view_b) = open_workspace(cx, size(px(1384.), px(992.)));
    cx.update_window(handle_b, |_, window, cx| window.render_frame(cx))
        .expect("渲染窗口 B");
    cx.run_until_parked();
    let runtime_b = cx.read(|cx| runtime_of(&view_b, cx));

    let (root_x, handle_a_layout, handle_b_layout) = cx.read(|cx| {
        let project_a = runtime_a.read(cx).project();
        let project_b = runtime_b.read(cx).project();
        assert_ne!(runtime_a.entity_id(), runtime_b.entity_id());
        assert_eq!(
            project_a.id(),
            project_b.id(),
            "同根两窗口共享同一 Project 作用域"
        );
        let root_x = project_a.root().expect("X 根").to_path_buf();
        (
            root_x,
            runtime_a.read(cx).handle.clone(),
            runtime_b.read(cx).handle.clone(),
        )
    });
    let shared = root_x.join("shared.txt");
    open_in_window(cx, handle_a, &runtime_a, &shared);
    let b_tabs_before = cx.read(|cx| runtime_b.read(cx).session.editor().read(cx).tabs().len());
    assert_eq!(b_tabs_before, 0, "A 打开共享文件不会自动打开 B 的标签");
    open_in_window(cx, handle_b, &runtime_b, &shared);
    cx.run_until_parked();

    // A 窗口输入内容写入共享 Document，B 窗口同一文件的标签文档同步变化，但编辑会话/标签独立。
    let editor_a = cx.read(|cx| {
        runtime_a
            .read(cx)
            .session
            .editor()
            .read(cx)
            .active_tab()
            .expect("A 活动标签")
            .editor()
            .clone()
    });
    cx.update_window(handle_a, |_, window, cx| {
        editor_a.update(cx, |state, cx| state.insert("from-A\n", window, cx));
    })
    .expect("A 编辑共享文档");
    cx.read(|cx| {
        let session_a = runtime_a.read(cx).session.clone();
        let session_b = runtime_b.read(cx).session.clone();
        assert_eq!(session_a.editor().read(cx).tabs().len(), 1);
        assert_eq!(session_b.editor().read(cx).tabs().len(), 1);
        let text_a = session_a.editor().read(cx).tabs()[0]
            .document()
            .text()
            .to_owned();
        let text_b = session_b.editor().read(cx).tabs()[0]
            .document()
            .text()
            .to_owned();
        assert_eq!(text_a, "from-A\n# shared\n");
        assert_eq!(
            text_b, "from-A\n# shared\n",
            "同工程两窗口共享 DocumentService，B 读到 A 的未保存修改"
        );
    });

    // 工具窗口布局按窗口隔离：A 展示 commit 只改变 A 的布局/面板可见性。
    cx.read(|cx| {
        let commit = crate::plugin::PanelName("commit");
        let project = crate::plugin::PanelName("project");
        assert!(!crate::dock::tool_windows::is_visible_for(
            crate::workspace_runtime::layout_window_id(&handle_a_layout),
            cx,
            commit
        ));
        assert!(crate::dock::tool_windows::is_visible_for(
            crate::workspace_runtime::layout_window_id(&handle_a_layout),
            cx,
            project
        ));
        assert!(crate::dock::tool_windows::is_visible_for(
            crate::workspace_runtime::layout_window_id(&handle_b_layout),
            cx,
            project
        ));
    });
    cx.update_window(handle_a, |_, window, cx| {
        window.render_frame(cx);
        window.dispatch_action(
            Box::new(crate::dock::FocusToolWindow(crate::plugin::PanelName(
                "commit",
            ))),
            cx,
        );
    })
    .expect("A 聚焦 commit 工具窗口");
    cx.run_until_parked();
    cx.read(|cx| {
        let commit = crate::plugin::PanelName("commit");
        let project = crate::plugin::PanelName("project");
        assert!(crate::dock::tool_windows::is_visible_for(
            crate::workspace_runtime::layout_window_id(&handle_a_layout),
            cx,
            commit
        ));
        assert!(!crate::dock::tool_windows::is_visible_for(
            crate::workspace_runtime::layout_window_id(&handle_a_layout),
            cx,
            project
        ));
        assert!(
            !crate::dock::tool_windows::is_visible_for(
                crate::workspace_runtime::layout_window_id(&handle_b_layout),
                cx,
                commit
            ),
            "A 显示 commit 不应改变 B 的工具窗口可见性"
        );
        assert!(
            crate::dock::tool_windows::is_visible_for(
                crate::workspace_runtime::layout_window_id(&handle_b_layout),
                cx,
                project
            ),
            "B 仍保持默认 project 可见"
        );
    });

    // 窗口 A 切到另一个工程 C：共享工程 X 仍被 B 使用，不能 dispose，B 的文档/标签/树保持可用。
    let project_x = cx.read(|cx| runtime_a.read(cx).project());
    let project_b_before = cx.read(|cx| runtime_b.read(cx).project());
    cx.update_window(handle_a, |_, window, cx| {
        view_a.update(cx, |workspace, cx| {
            workspace.switch_folder(&root_c, window, cx);
        });
    })
    .expect("A 切换到 C");
    cx.run_until_parked();
    cx.read(|cx| {
        assert_eq!(
            runtime_a.read(cx).project().root(),
            Some(root_c.as_path()),
            "A 已绑定 C"
        );
        assert!(
            !project_x.is_disposed(),
            "共享工程 X 仍被窗口 B 使用，不能随 A 切换被释放"
        );
        assert_eq!(
            runtime_b.read(cx).project().id(),
            project_b_before.id(),
            "B 仍绑定 X"
        );
        assert_eq!(
            runtime_b.read(cx).session.tree().read(cx).root(),
            Some(root_x.as_path())
        );
        let b_tabs = runtime_b.read(cx).session.editor().read(cx).tabs();
        assert_eq!(b_tabs.len(), 1);
        assert_eq!(b_tabs[0].path(), shared);
        assert_eq!(b_tabs[0].document().text(), "from-A\n# shared\n");
        assert!(
            crate::dock::tool_windows::is_visible_for(
                crate::workspace_runtime::layout_window_id(&handle_b_layout),
                cx,
                crate::plugin::PanelName("project")
            ),
            "切换 A 的工程不影响 B 的工具窗口布局"
        );
    });

    // B 也切到 C 后，X 已无任何窗口使用，才被释放。
    cx.update_window(handle_b, |_, window, cx| {
        view_b.update(cx, |workspace, cx| {
            workspace.switch_folder(&root_c, window, cx);
        });
    })
    .expect("B 切换到 C");
    cx.run_until_parked();
    cx.read(|cx| {
        assert!(project_x.is_disposed(), "最后一个使用 X 的窗口切走后释放 X");
        let project_a = runtime_a.read(cx).project();
        let project_b = runtime_b.read(cx).project();
        assert_eq!(project_a.id(), project_b.id(), "两个窗口现在共享 C");
        assert!(!project_a.is_disposed());
        let sessions = keyide_ui::api::host::current_application(cx)
            .expect("应用")
            .window_sessions();
        assert_eq!(sessions.window_count(), 2);
        let id_a = runtime_a.read(cx).handle.window_id().expect("A 会话");
        let id_b = runtime_b.read(cx).handle.window_id().expect("B 会话");
        assert_ne!(id_a, id_b);
        assert_eq!(
            sessions
                .window(id_a)
                .and_then(|session| session.project_root),
            Some(root_c.clone())
        );
        assert_eq!(
            sessions
                .window(id_b)
                .and_then(|session| session.project_root),
            Some(root_c.clone())
        );
    });

    cx.update_window(handle_a, |_, window, _| window.remove_window())
        .expect("关闭 A");
    cx.update_window(handle_b, |_, window, _| window.remove_window())
        .expect("关闭 B");
    cx.run_until_parked();
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn restart_restores_multiple_project_windows_with_geometry_tabs_and_layouts(
    cx: &mut TestAppContext,
) {
    let base = std::env::temp_dir().join(format!("keyide-p2-1b-restart-{}", std::process::id()));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root_a = base.join("project-a");
    let root_b = base.join("project-b");
    let config = base.join("config");
    std::fs::create_dir_all(&root_a).expect("建工程 A");
    std::fs::create_dir_all(&root_b).expect("建工程 B");
    std::fs::write(root_a.join("a.txt"), "A\n").expect("写 A");
    std::fs::write(root_b.join("b.txt"), "B\n").expect("写 B");

    // 第一阶段：启动工程 A 窗口 + 动态打开工程 B 窗口，各自打开标签、调整尺寸、保存布局。
    cx.update(|cx| {
        crate::app::launch_in(
            cx,
            crate::app::Startup::Restore {
                cli_folder: Some(root_a.clone()),
                env_folder: None,
            },
            config.clone(),
            &[],
        );
    });
    cx.run_until_parked();
    let (handle_a, view_a) = open_workspace(cx, size(px(1384.), px(992.)));
    cx.update_window(handle_a, |_, window, cx| window.render_frame(cx))
        .expect("渲染 A");
    cx.run_until_parked();
    let runtime_a = cx.read(|cx| runtime_of(&view_a, cx));
    let application = cx.update(|cx| {
        keyide_ui::api::host::current_application(cx)
            .expect("应用")
            .clone()
    });
    let runtime_b = build_runtime_for_root(cx, &application, &root_b);
    let (handle_b, view_b) = open_workspace(cx, size(px(1384.), px(992.)));
    cx.update_window(handle_b, |_, window, cx| window.render_frame(cx))
        .expect("渲染 B");
    cx.run_until_parked();
    assert_eq!(
        cx.read(|cx| runtime_of(&view_b, cx).entity_id()),
        runtime_b.entity_id()
    );

    let root_a = cx.read(|cx| {
        runtime_a
            .read(cx)
            .project()
            .root()
            .expect("A 根")
            .to_path_buf()
    });
    let root_b = cx.read(|cx| {
        runtime_b
            .read(cx)
            .project()
            .root()
            .expect("B 根")
            .to_path_buf()
    });
    open_in_window(cx, handle_a, &runtime_a, &root_a.join("a.txt"));
    open_in_window(cx, handle_b, &runtime_b, &root_b.join("b.txt"));
    cx.run_until_parked();

    cx.simulate_window_resize(handle_a, size(px(1111.), px(777.)));
    cx.simulate_window_resize(handle_b, size(px(1222.), px(666.)));
    cx.run_until_parked();
    // 聚焦窗口 A：活动窗口会话应切到 A（重启后按此顺序恢复并保持活动窗口）。
    cx.update_window(handle_a, |_, window, _| window.activate_window())
        .expect("激活 A");
    cx.run_until_parked();

    let window_id_a = cx.read(|cx| runtime_a.read(cx).handle.window_id().expect("A 会话 id"));
    let window_id_b = cx.read(|cx| runtime_b.read(cx).handle.window_id().expect("B 会话 id"));
    let state_dir_a = cx.read(|cx| runtime_a.read(cx).project().state_dir().to_path_buf());
    let state_dir_b = cx.read(|cx| runtime_b.read(cx).project().state_dir().to_path_buf());
    cx.read(|_| {
        let sessions = application.window_sessions();
        assert_eq!(sessions.window_count(), 2);
        assert_eq!(
            sessions.active_window(),
            Some(window_id_a),
            "聚焦 A 后活动窗口会话切换到 A"
        );
        let geo_a = sessions
            .window(window_id_a)
            .and_then(|session| session.geometry)
            .expect("A 几何");
        assert_eq!((geo_a.width, geo_a.height), (1111.0, 777.0));
        let geo_b = sessions
            .window(window_id_b)
            .and_then(|session| session.geometry)
            .expect("B 几何");
        assert_eq!((geo_b.width, geo_b.height), (1222.0, 666.0));
    });
    // 两个工程布局分别自动落盘到各自状态目录。
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(700));
    cx.run_until_parked();
    assert!(
        state_dir_a.join("dock-layout.json").exists(),
        "A 布局落盘到 {}",
        state_dir_a.display()
    );
    assert!(
        state_dir_b.join("dock-layout.json").exists(),
        "B 布局落盘到 {}",
        state_dir_b.display()
    );

    // 关闭两个窗口，模拟重启（无 CLI/env）。
    cx.update_window(handle_a, |_, window, _| window.remove_window())
        .expect("关闭 A");
    cx.update_window(handle_b, |_, window, _| window.remove_window())
        .expect("关闭 B");
    cx.run_until_parked();
    cx.update(|cx| {
        crate::app::launch_in(
            cx,
            crate::app::Startup::Restore {
                cli_folder: None,
                env_folder: None,
            },
            config.clone(),
            &[],
        );
    });
    cx.run_until_parked();

    cx.update(|cx| {
        let project = crate::workspace_runtime::active_project(cx).expect("启动主工程");
        assert_eq!(
            project.root(),
            Some(root_a.as_path()),
            "启动默认主工程应是保存的活动窗口工程 A"
        );
        assert_eq!(
            workspace_runtime::pending_window_count(cx),
            2,
            "应排队恢复两个窗口运行时"
        );
    });

    // 逐扇打开待恢复窗口：活动窗口 A 最后打开，因此最后成为活动窗口。
    let (restored_handle_b, restored_view_b) = open_workspace(cx, size(px(1384.), px(992.)));
    let (restored_handle_a, restored_view_a) = open_workspace(cx, size(px(1384.), px(992.)));
    cx.run_until_parked();
    let restored_runtime_b = cx.read(|cx| runtime_of(&restored_view_b, cx));
    let restored_runtime_a = cx.read(|cx| runtime_of(&restored_view_a, cx));

    let mut observed = std::collections::HashMap::new();
    for (handle, runtime) in [
        (restored_handle_a, restored_runtime_a),
        (restored_handle_b, restored_runtime_b),
    ] {
        let observed_window = cx
            .update_window(handle, |_, window, cx| {
                window.render_frame(cx);
                let runtime = runtime.read(cx);
                (
                    window.bounds().size,
                    runtime.project().root().map(Path::to_path_buf),
                    runtime.project().id(),
                    runtime.handle.window_id(),
                    runtime
                        .session
                        .editor()
                        .read(cx)
                        .tabs()
                        .iter()
                        .map(|tab| tab.path().to_path_buf())
                        .collect::<Vec<_>>(),
                )
            })
            .expect("渲染恢复窗口");
        observed.insert(
            observed_window.1.clone().expect("恢复工程根"),
            observed_window,
        );
    }
    cx.run_until_parked();

    let observed_a = observed.get(&root_a).expect("恢复工程 A 窗口");
    assert_eq!(
        observed_a.0,
        size(px(1111.), px(777.)),
        "A 窗口恢复保存的尺寸"
    );
    assert_eq!(observed_a.3, Some(window_id_a), "A 窗口沿用逻辑会话 id");
    assert_eq!(
        observed_a.4,
        vec![root_a.join("a.txt")],
        "A 窗口恢复 A 标签"
    );
    let observed_b = observed.get(&root_b).expect("恢复工程 B 窗口");
    assert_eq!(
        observed_b.0,
        size(px(1222.), px(666.)),
        "B 窗口恢复保存的尺寸"
    );
    assert_eq!(observed_b.3, Some(window_id_b), "B 窗口沿用逻辑会话 id");
    assert_eq!(
        observed_b.4,
        vec![root_b.join("b.txt")],
        "B 窗口恢复 B 标签"
    );

    let restored_application = cx.update(|cx| {
        keyide_ui::api::host::current_application(cx)
            .expect("重启应用")
            .clone()
    });
    cx.read(|_| {
        let sessions = restored_application.window_sessions();
        assert_eq!(sessions.window_count(), 2, "重启后仍记录两个逻辑窗口");
        assert_eq!(
            sessions.active_window(),
            Some(window_id_a),
            "重启后活动窗口保持 A"
        );
        assert_eq!(
            sessions
                .window(window_id_a)
                .and_then(|session| session.project_root),
            Some(root_a.clone())
        );
        assert_eq!(
            sessions
                .window(window_id_b)
                .and_then(|session| session.project_root),
            Some(root_b.clone())
        );
        assert_eq!(
            sessions
                .window(window_id_a)
                .and_then(|session| session.geometry)
                .map(|geometry| (geometry.width, geometry.height)),
            Some((1111.0, 777.0))
        );
        assert_eq!(
            sessions
                .window(window_id_b)
                .and_then(|session| session.geometry)
                .map(|geometry| (geometry.width, geometry.height)),
            Some((1222.0, 666.0))
        );
        assert!(sessions.load_error().is_none());
    });

    cx.update_window(restored_handle_a, |_, window, _| window.remove_window())
        .expect("关闭恢复 A");
    cx.update_window(restored_handle_b, |_, window, _| window.remove_window())
        .expect("关闭恢复 B");
    cx.run_until_parked();
    std::fs::remove_dir_all(&base).ok();
}
