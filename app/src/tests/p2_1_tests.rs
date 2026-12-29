//! INF-P2.1a 产品集成测试：窗口会话持久化 + 重启恢复活动工程/窗口几何 + 工程布局落盘。

use crate::app::Startup;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AnyWindowHandle, AppContext as _, TestAppContext, px, size};

#[gpui_kit::test]
fn window_session_restores_project_geometry_and_layout_after_restart(cx: &mut TestAppContext) {
    let base =
        std::env::temp_dir().join(format!("keyide-p2-window-session-{}", std::process::id()));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root_a = base.join("project-a");
    let root_b = base.join("project-b");
    let config = base.join("config");
    std::fs::create_dir_all(&root_a).expect("建工程 A");
    std::fs::create_dir_all(&root_b).expect("建工程 B");
    std::fs::write(root_a.join("README.md"), "# A\n").expect("写 A 文件");
    std::fs::write(root_b.join("README.md"), "# B\n").expect("写 B 文件");

    // 第一阶段：CLI 打开工程 A，开窗口后调整尺寸。
    cx.update(|cx| {
        crate::app::launch_in(
            cx,
            Startup::Restore {
                cli_folder: Some(root_a.clone()),
                env_folder: None,
            },
            config.clone(),
            &[],
        );
    });
    cx.run_until_parked();
    let handle: AnyWindowHandle = cx
        .open_window(size(px(1384.), px(992.)), |window, cx| {
            let view = cx.new(|cx| crate::workspace::Workspace::new(window, cx));
            gpui_kit::base::Root::new(view, window, cx)
        })
        .into();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| window.render_frame(cx))
        .expect("渲染首窗");
    cx.run_until_parked();
    cx.simulate_window_resize(handle, size(px(1111.), px(777.)));
    cx.run_until_parked();

    let application = cx.update(|cx| {
        keyide_ui::api::host::current_application(cx)
            .expect("应用")
            .clone()
    });
    let sessions = application.window_sessions();
    let saved = sessions.active_session().expect("应记录活动窗口会话");
    assert_eq!(saved.project_root.as_deref(), Some(root_a.as_path()));
    let geometry = saved.geometry.expect("应写入窗口几何");
    assert_eq!((geometry.width, geometry.height), (1111.0, 777.0));
    assert_eq!(sessions.windows().len(), 1);
    assert!(sessions.file_path().exists());
    assert_eq!(sessions.last_error(), None);

    // 布局自动落盘到工程状态目录（重启后由既有 dock 持久化恢复）。
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(700));
    cx.run_until_parked();
    let state_dir = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .state_dir()
            .to_path_buf()
    });
    assert!(
        state_dir.join("dock-layout.json").exists(),
        "布局应落盘到工程状态目录 {}",
        state_dir.display()
    );
    assert!(
        matches!(
            cx.update(|cx| crate::app::export_diagnostics(cx, &base.join("diag"))),
            Some(Ok(_))
        ),
        "窗口会话和布局应可随诊断包导出"
    );

    // 把 last-folder 指向工程 B，验证重启优先恢复窗口会话绑定的工程 A。
    crate::settings_schema::save_last_folder(&application, &root_b).expect("写 last-folder");
    cx.update_window(handle, |_, window, _| window.remove_window())
        .expect("关闭首窗");
    cx.run_until_parked();

    // 第二阶段：模拟重启，无 CLI/env；应从窗口会话恢复工程 A。
    cx.update(|cx| {
        crate::app::launch_in(
            cx,
            Startup::Restore {
                cli_folder: None,
                env_folder: None,
            },
            config.clone(),
            &[],
        );
    });
    cx.run_until_parked();
    let project = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone()
    });
    assert_eq!(
        project.root().map(std::path::Path::to_path_buf),
        Some(root_a.clone()),
        "应优先恢复已保存窗口的工程，而不是 last-folder"
    );
    assert_eq!(project.id(), saved.project_id.expect("工程 id"));
    let handle2: AnyWindowHandle = cx
        .open_window(size(px(1384.), px(992.)), |window, cx| {
            let view = cx.new(|cx| crate::workspace::Workspace::new(window, cx));
            gpui_kit::base::Root::new(view, window, cx)
        })
        .into();
    cx.run_until_parked();
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.bounds().size,
            size(px(1111.), px(777.)),
            "重启应恢复保存的窗口尺寸"
        );
    })
    .expect("渲染恢复窗口");
    cx.run_until_parked();

    let restored_application = cx.update(|cx| {
        keyide_ui::api::host::current_application(cx)
            .expect("应用")
            .clone()
    });
    let restored = restored_application.window_sessions();
    assert_eq!(restored.window_count(), 1);
    let restored_session = restored.active_session().expect("恢复后的活动窗口");
    assert_eq!(
        restored_session.project_root.as_deref(),
        Some(root_a.as_path())
    );
    assert_eq!(
        restored_session.geometry.map(|g| (g.width, g.height)),
        Some((1111.0, 777.0))
    );
    assert!(restored.load_error().is_none());

    assert!(config.join("workspace/window-sessions.json").exists());
    cx.update_window(handle2, |_, window, _| window.remove_window())
        .expect("关闭恢复窗口");
    cx.run_until_parked();
    std::fs::remove_dir_all(&base).ok();
}
