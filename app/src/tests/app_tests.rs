//! 应用装配测试：默认窗口尺寸、启动与欢迎页。

use super::*;
use gpui_kit::{AppContext as _, TestAppContext, size};

#[test]
fn the_default_window_size_is_the_measured_idea_client_area() {
    // 出处：2026-12-14 用只读枚举量到的、用户当下开着的 IDEA 窗口（hwnd 1114236，
    // 标题 `keyide – main.rs`）：外框 1400×1000，**客户区 1384×992**，`GetDpiForWindow` = 96
    // 即 scale 1.0，`IsZoomed` 为假（不是最大化态，量到的就是用户说的那个尺寸）。
    // 取客户区而不是外框：gpui 的 `Window::resize` 设的是内容尺寸，Windows 侧
    // `logical_size` 来自 `WM_SIZE` 的客户区宽高，两边同口径；外框含各家自绘边框，不可比。
    let size = default_size();
    assert_eq!(f32::from(size.width), 1384.);
    assert_eq!(f32::from(size.height), 992.);
}

#[test]
fn the_default_window_size_clears_the_minimum() {
    // 默认尺寸落在最小值之内，等于给窗口设了个"打开就违规"的初值。
    let size = default_size();
    assert!(f32::from(size.width) > MIN_WIDTH);
    assert!(f32::from(size.height) > MIN_HEIGHT);
}

#[gpui_kit::test]
fn startup_window_options_center_and_maximize_on_the_primary_display(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let options = window_options(cx);
        let Some(gpui_kit::WindowBounds::Maximized(restore)) = options.window_bounds else {
            panic!("启动窗口应以最大化状态打开");
        };
        let display = cx.primary_display().expect("测试显示器");
        let visible = display.visible_bounds();
        let expected_size = default_size();
        let expected_origin = gpui_kit::point(
            px(f32::from(visible.center().x) - f32::from(expected_size.width) / 2.),
            px(f32::from(visible.center().y) - f32::from(expected_size.height) / 2.),
        );
        assert_eq!(restore.size, expected_size, "还原尺寸取默认客户区");
        assert_eq!(restore.origin, expected_origin, "还原位置居中");
        assert_eq!(
            options.window_min_size,
            Some(Size {
                width: px(MIN_WIDTH),
                height: px(MIN_HEIGHT),
            })
        );
        let titlebar = options.titlebar.expect("标题栏选项");
        assert!(titlebar.appears_transparent, "保留自绘标题栏");
    });
}

#[test]
fn explicit_folder_is_the_only_project_startup_argument() {
    let folder = PathBuf::from(r"D:\project");
    assert!(
        matches!(Startup::from_arg(Some(folder.clone().into_os_string())), Startup::OpenFolder(path) if path == folder)
    );
    for arg in [None, Some("--welcome".into()), Some("".into())] {
        assert!(matches!(Startup::from_arg(arg), Startup::Welcome));
    }
}

#[gpui_kit::test]
fn bare_start_ignores_saved_project_windows_and_last_folder(cx: &mut TestAppContext) {
    let config = isolated_test_config_dir();
    let root = config.join("saved-project");
    std::fs::create_dir_all(&root).expect("建立已保存工程");
    let application = Application::new(&config);
    let project = application.open_folder(&root).expect("打开已保存工程");
    let saved_window = application.window_sessions().open_window(&project, None);
    keyide_ui::api::settings::schema::save_last_folder(&application, &root).expect("保存上次工程");
    drop(project);
    drop(application);

    cx.update(|cx| launch_in(cx, Startup::from_arg(None), config.clone(), &[]));
    cx.read(|cx| {
        let active = crate::workspace_runtime::active_project(cx).expect("首页运行时");
        assert!(active.root().is_none());
        assert_eq!(
            keyide_ui::api::runtime::workspace::pending_window_count(cx),
            1
        );
        let application = active.application();
        assert!(
            application
                .window_sessions()
                .window(saved_window)
                .is_some_and(|saved| saved.project_root.is_some()),
            "首页启动不应删掉原有工程会话",
        );
    });
    std::fs::remove_dir_all(config).ok();
}

#[gpui_kit::test]
fn welcome_file_menu_matches_reference_and_opens_plugins(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt as _;

    let config = isolated_test_config_dir();
    cx.update(|cx| launch_in(cx, Startup::Welcome, config.clone(), &[]));
    let main = cx.open_window(size(px(1384.), px(992.)), |window, cx| {
        let frame = cx.new(|cx| crate::workspace::Workspace::new_startup(window, cx));
        gpui_kit::component::Root::new(frame, window, cx)
    });
    cx.run_until_parked();
    cx.update_window(main.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("workspace-home").is_some());
        window.click("titlebar-menu", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(main.into(), |_, window, cx| {
        window.render_frame(cx);
        let file = window.find("keyide-menu-popup").bounds();
        assert_eq!(file.origin.y, px(40.));
        assert_eq!(file.size, size(px(289.), px(527.)));

        window.hover("keyide-menu-row-main-16", cx);
        window.render_frame(cx);
        let manage = window.find("keyide-menu-submenu-popup").bounds();
        assert_eq!(manage.origin.x, file.origin.x + file.size.width - px(2.));
        assert_eq!(manage.origin.y, px(370.));

        window.click("keyide-menu-row-main-18", cx);
        window.render_frame(cx);
        assert!(window.try_find("keyide-menu-submenu-popup").is_none());
        assert!(window.try_find("keyide-menu-popup").is_some());

        window.click("keyide-menu-row-main-6", cx);
    })
    .unwrap();
    cx.run_until_parked();
    let plugins = cx
        .windows()
        .into_iter()
        .find(|handle| *handle != main.into())
        .expect("文件菜单的插件动作应打开设置窗口");
    cx.update_window(plugins, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-plugins-page").is_some());
    })
    .unwrap();
    std::fs::remove_dir_all(config).ok();
}

#[gpui_kit::test]
fn welcome_menu_sizes_and_keyboard_traversal_follow_native_menu_order(cx: &mut TestAppContext) {
    use gpui_kit::{VisualTestContext, test::TestWindowExt as _};

    let config = isolated_test_config_dir();
    cx.update(|cx| launch_in(cx, Startup::Welcome, config.clone(), &[]));
    let handle = cx.open_window(size(px(1384.), px(992.)), |window, cx| {
        let frame = cx.new(|cx| crate::workspace::Workspace::new_startup(window, cx));
        gpui_kit::component::Root::new(frame, window, cx)
    });
    let mut visual = VisualTestContext::from_window(handle.into(), cx);
    visual.update(|window, cx| window.click("titlebar-menu", cx));

    let expected = [
        (289., 527.),
        (371., 680.),
        (257., 339.),
        (315., 608.),
        (341., 790.),
        (269., 122.),
        (225., 174.),
        (443., 440.),
        (255., 197.),
        (289., 229.),
        (253., 527.),
    ];
    visual.update(|window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("keyide-main-menu-title-11").is_none(),
            "welcome does not show Git"
        );
    });
    for (index, (width, height)) in expected.into_iter().enumerate() {
        visual.update(|window, cx| {
            window.render_frame(cx);
            window.hover(format!("keyide-main-menu-title-{index}"), cx);
            let rect = window.find("keyide-menu-popup").bounds();
            assert_eq!(rect.origin.y, px(40.), "menu {index}");
            assert!(rect.size.width >= px(width), "menu {index}: {rect:?}");
            assert_eq!(rect.size.height, px(height), "menu {index}");
        });
    }
    visual.simulate_keystrokes("right");
    visual.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("keyide-menu-popup").bounds().size,
            size(px(289.), px(527.))
        );
    });
    visual.simulate_keystrokes("left");
    visual.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("keyide-menu-popup").bounds().size.height,
            px(527.)
        );
        assert!(
            window
                .find("keyide-menu-row-main-0")
                .label()
                .is_some_and(|title| title.contains("操作") || title.contains("Action"))
        );
    });
    visual.update(|window, cx| {
        window.hover("keyide-main-menu-title-3", cx);
        window.click("keyide-menu-row-main-5", cx);
    });
    visual.update(|window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("search-everywhere").is_some(),
            "Navigate ▸ File should open Search Everywhere"
        );
        assert!(
            window.try_find("keyide-menu-popup").is_none(),
            "activating File dismisses the menu"
        );
        assert!(
            window
                .try_find(gpui_kit::component::IndexPath::new(0).section(0))
                .is_none(),
            "Files cannot show action hits when there are no recent files"
        );
    });
    std::fs::remove_dir_all(config).ok();
}

#[gpui_kit::test]
fn welcome_leaves_unsaved_recovery_for_manual_reopen(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt as _;
    let config = isolated_test_config_dir();
    let root = config.join("interrupted-project");
    let other = config.join("clean-project");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&other).unwrap();
    let (root, path) = {
        let application = Application::new(&config);
        let project = application.open_folder(&root).unwrap();
        let other = application.open_folder(&other).unwrap();
        application.window_sessions().open_window(&project, None);
        application.window_sessions().open_window(&other, None);
        let root = project.root().unwrap().to_path_buf();
        remember_last_folder(&application, &root);
        let path = root.join("edit.txt");
        std::fs::write(&path, "on disk").unwrap();
        let documents = project.documents();
        documents.open(&path).unwrap();
        documents.set_text(&path, "unsaved draft").unwrap();
        (root, path)
    };

    cx.update(|cx| {
        launch_in(
            cx,
            Startup::from_arg(Some("--welcome".into())),
            config.clone(),
            &[],
        )
    });
    let home = cx.open_window(size(px(800.), px(600.)), |window, cx| {
        let frame = cx.new(|cx| crate::workspace::Workspace::new_startup(window, cx));
        gpui_kit::component::Root::new(frame, window, cx)
    });
    cx.run_until_parked();
    cx.update_window(home.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("workspace-home").is_some());
        let active = crate::workspace_runtime::active_project(cx).unwrap();
        assert!(active.root().is_none());
        assert!(
            active
                .application()
                .project_has_recoverable_documents(&root)
        );
        assert!(active.application().project_for_root(&other).is_none());
        window.click("home-reopen-project", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.read(|cx| {
        let active = crate::workspace_runtime::active_project(cx).unwrap();
        assert_eq!(active.root(), Some(root.as_path()));
        assert_eq!(
            active.documents().open(&path).unwrap().borrow().text(),
            "unsaved draft"
        );
    });
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "on disk");
    std::fs::remove_dir_all(config).ok();
}
