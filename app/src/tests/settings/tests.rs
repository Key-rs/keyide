//! 设置窗口测试（P7.1/P7.2）：独立窗口、完整分类树、总览链接、搜索、历史/
//! 侧栏/pin/帮助、持久化与校验。

use super::fixture_pages::{
    GENERIC_PAGE, SCHEMA_PAGE, SchemaSettingsPlugin, VendorFixturePlugin, pages_host,
};
use super::*;
use gpui_kit::AppContext as _;
use gpui_kit::component::input::InputState;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, Bounds, Entity, TestAppContext, Window, WindowBounds, WindowKind, px, size,
};
use std::path::PathBuf;

fn temp_base(tag: &str) -> (PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!("keyide-settings-{}-{tag}", std::process::id()));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    let config = base.join("config");
    std::fs::create_dir_all(&root).expect("建工程目录");
    (root, config)
}

fn set_input(window: &mut Window, cx: &mut gpui_kit::App, input: &Entity<InputState>, text: &str) {
    input.update(cx, |input, cx| input.set_value(text, window, cx));
}

fn open_settings_window(cx: &mut TestAppContext, main: AnyWindowHandle) -> AnyWindowHandle {
    cx.update_window(main, |_, window, cx| {
        window.render_frame(cx);
        window.click("titlebar-settings", cx);
    })
    .expect("点击标题栏齿轮");
    assert_eq!(
        cx.windows().len(),
        1,
        "点齿轮只打开设置入口菜单，不应直接打开设置窗口"
    );
    cx.update_window(main, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("settings-entry-menu").is_some(),
            "齿轮应弹出设置入口菜单"
        );
        window.click("settings-menu-open-settings", cx);
    })
    .expect("点菜单里的设置项");
    cx.run_until_parked();
    let windows = cx.windows();
    assert_eq!(windows.len(), 2, "应打开且仅打开一个设置窗口");
    windows
        .into_iter()
        .find(|handle| *handle != main)
        .expect("设置窗口句柄")
}

#[gpui_kit::test]
fn plugins_filter_replaces_details_with_the_actual_empty_result(cx: &mut TestAppContext) {
    let harness = super::support::SettingsHarness::open(cx, "plugins", 1000., 750.);
    cx.update_window(harness.handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-plugin-row-core").is_some());
        assert!(window.try_find("settings-plugin-row-platform").is_none());
        window.click("settings-plugins-show-bundled", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-plugin-row-platform").is_some());
        window.click("settings-plugins-show-bundled", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-plugin-row-platform").is_none());
        let search = window.find("settings-plugins-search").bounds();
        let list = window.find("settings-plugins-list").bounds();
        let details = window.find("settings-plugins-details").bounds();
        assert!((f32::from(search.size.width) - 334.).abs() <= 1.);
        assert!((f32::from(list.size.width) - 314.).abs() <= 1.);
        assert_eq!(list.origin.x + list.size.width, details.origin.x);
        window.click("settings-plugins-filter", cx);
        window.render_frame(cx);
        window.click("settings-plugins-filter-disabled", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-plugin-row-core").is_none());
        assert!(window.try_find("settings-plugins-no-match").is_some());
        window.click("settings-plugins-filter", cx);
        window.render_frame(cx);
        window.click("settings-plugins-filter-all", cx);
        window.render_frame(cx);
        window.click("settings-plugin-row-core", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("settings-plugin-builtin-status-core").label(),
            Some("状态: 已启用")
        );
        assert!(window.try_find("settings-plugins-no-match").is_none());
        window.click("settings-plugins-search", cx);
    })
    .unwrap();
    cx.simulate_keystrokes(harness.handle, "p l a t f o r m");
    cx.update_window(harness.handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-plugin-row-core").is_none());
        assert!(window.try_find("settings-plugin-row-platform").is_some());
    })
    .unwrap();
    harness.cleanup();
}

#[gpui_kit::test]
fn settings_window_opens_from_gear_with_idea_tree_overview_navigation_and_sidebar(
    cx: &mut TestAppContext,
) {
    let (root, config) = temp_base("window");
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("装配工程");
    });
    cx.run_until_parked();
    cx.update(|cx| {
        let presentation = crate::action::present(
            crate::action::ActionId::new("ShowSettings"),
            crate::action::Place::ActionSearch,
            cx,
        );
        assert!(presentation.visible, "ShowSettings 应进入命令面板候选");
        assert!(presentation.enabled, "ShowSettings 已从 Stub 升为 Live");
        assert_eq!(
            crate::action::keymap::shortcut_text("ShowSettings"),
            Some("Ctrl+Alt+S".into())
        );
        let s = crate::theme::settings(cx);
        let options = settings_window_options(
            Bounds {
                origin: gpui_kit::point(px(0.), px(0.)),
                size: size(px(1384.), px(992.)),
            },
            window_title().to_string(),
            s,
        );
        let titlebar = options.titlebar.expect("标题栏选项");
        assert_eq!(titlebar.title.as_deref(), Some("设置 - keyide"));
        assert!(titlebar.appears_transparent, "自绘标题栏并隐藏原生标题栏");
        assert!(options.app_owns_titlebar_drag, "标题栏自持拖动");
        assert_eq!(options.kind, WindowKind::Dialog);
        assert_eq!(options.window_min_size, Some(size(px(884.), px(692.))));
        let Some(WindowBounds::Windowed(bounds)) = options.window_bounds else {
            panic!("窗口应为 Windowed 边界");
        };
        assert_eq!(bounds.size, size(px(884.), px(692.)));
    });

    let main: AnyWindowHandle = cx
        .open_window(size(px(1384.), px(992.)), |window, cx| {
            let view = cx.new(|cx| crate::workspace::Workspace::new(window, cx));
            gpui_kit::base::Root::new(view, window, cx)
        })
        .into();
    let settings_handle = open_settings_window(cx, main);

    cx.update_window(settings_handle, |_, window, cx| {
        window.render_frame(cx);
        let root_bounds = window.find("settings-root").bounds();
        assert!(
            (f32::from(root_bounds.size.width) - 884.).abs() <= 2.,
            "设置窗口宽 884（IDEA 设置实拍客户区），实测 {}",
            f32::from(root_bounds.size.width)
        );
        assert!(
            (f32::from(root_bounds.size.height) - 692.).abs() <= 2.,
            "设置窗口高 692，实测 {}",
            f32::from(root_bounds.size.height)
        );
        assert!(
            (f32::from(window.find("settings-sidebar").bounds().size.width) - 256.).abs() <= 1.
        );
        assert!((f32::from(window.find("settings-footer").bounds().size.height) - 51.).abs() <= 1.);
        assert!((f32::from(window.find("settings-header").bounds().size.height) - 36.).abs() <= 1.);
        assert!(
            (f32::from(window.find("settings-window-title").bounds().size.height) - 40.).abs()
                <= 1.
        );
        assert_eq!(
            window.find("settings-window-title").label(),
            Some("设置 - keyide")
        );
        assert_eq!(window.find("settings-title").label(), Some("外观"));
        for id in [
            "group.appearance",
            "keymap",
            "group.editor",
            "plugins",
            "vcs",
            "group.build",
            "group.language",
            "group.ai",
            "group.tools",
            "advanced-settings",
            "group.other",
        ] {
            assert!(
                window.try_find(format!("settings-page-{id}")).is_some(),
                "根分类缺少 {id}"
            );
        }
        assert_eq!(
            window.find("settings-page-group.appearance").label(),
            Some("外观与行为")
        );
        assert!(
            window.try_find("settings-page-look-feel").is_some(),
            "默认选中首真实页外观"
        );
        assert_eq!(window.find("settings-title").label(), Some("外观"));

        // 点击分组行：显示总览；链接跳到子页并写历史；后退/前进往返。
        window.click("settings-page-group.appearance", cx);
        window.render_frame(cx);
        assert_eq!(window.find("settings-title").label(), Some("外观与行为"));
        assert!(
            window
                .find("settings-overview-description")
                .label()
                .is_some_and(|text| text.contains("自定义 IDE 外观与行为"))
        );
        assert!(window.try_find("settings-link-look-feel").is_some());
        window.click("settings-link-look-feel", cx);
        window.render_frame(cx);
        assert_eq!(window.find("settings-title").label(), Some("外观"));
        assert!(window.try_find("settings-page-look-feel").is_some());
        window.click("settings-back", cx);
        window.render_frame(cx);
        assert_eq!(window.find("settings-title").label(), Some("外观与行为"));
        window.click("settings-forward", cx);
        window.render_frame(cx);
        assert_eq!(window.find("settings-title").label(), Some("外观"));

        // 展开箭头不改变当前页；版本控制页列出 11 个真实子页链接（按 IDEA 权重顺序）。
        window.click("settings-toggle-vcs", cx);
        window.render_frame(cx);
        assert_eq!(window.find("settings-title").label(), Some("外观"));
        assert!(window.try_find("settings-page-vcs.commit").is_some());
        window.click("settings-page-vcs", cx);
        window.render_frame(cx);
        assert_eq!(window.find("settings-title").label(), Some("版本控制"));
        assert_eq!(
            window.find("settings-overview-description").label(),
            Some("配置与项目中使用的版本控制相关的设置")
        );
        for (id, title) in [
            ("vcs.changelist", "更改列表"),
            ("vcs.commit", "提交"),
            ("vcs.confirmation", "确认"),
            ("vcs.mapping", "目录映射"),
            ("vcs.file-status-colors", "文件状态颜色"),
            ("vcs.issue-navigation", "问题导航"),
            ("vcs.log", "日志"),
            ("vcs.shelf", "搁置"),
            ("vcs.git", "Git"),
            ("vcs.github", "GitHub"),
            ("vcs.gitlab", "GitLab"),
        ] {
            assert_eq!(
                window.find(format!("settings-link-{id}")).label(),
                Some(title)
            );
        }
        assert!(window.try_find("settings-link-vcs.ignored-files").is_none());
        window.click("settings-link-vcs.log", cx);
        window.render_frame(cx);
        assert_eq!(window.find("settings-title").label(), Some("日志"));
        assert!(window.try_find("settings-vcs-log-page").is_some());
        assert!(window.try_find("settings-generic-page-vcs.log").is_none());
        assert!(
            window
                .try_find("settings-generic-vcs.log-bool-show_timestamps")
                .is_none()
        );
        assert!(window.try_find("settings-placeholder-card").is_none());

        // R3-01：页头只保留后退/前进/pin 与关闭键（IDEA 设置窗实拍无侧栏切换钮、无最小化/最大化）。
        assert!(window.try_find("settings-sidebar-toggle").is_none());
        assert!(window.try_find("settings-window-close").is_some());
        assert_eq!(window.find("settings-pin").label(), Some("固定设置窗口"));
        window.click("settings-pin", cx);
        window.render_frame(cx);
        assert_eq!(window.find("settings-pin").label(), Some("取消固定"));
        window.click("settings-help", cx);
        window.render_frame(cx);
        assert!(
            window
                .find("settings-message")
                .label()
                .is_some_and(|text| text.contains("帮助"))
        );

        // 再次触发入口只激活已有窗口（单实例）。
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-root").is_some());
    })
    .expect("检查设置窗口");

    cx.update_window(main, |_, window, cx| {
        window.render_frame(cx);
        window.click("titlebar-settings", cx);
    })
    .expect("再次点击齿轮");
    cx.update_window(main, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-entry-menu").is_some());
        window.click("settings-menu-open-settings", cx);
    })
    .expect("从菜单再次触发设置");
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 2, "单实例：不应打开第二个设置窗口");

    cx.update_window(settings_handle, |_, window, cx| {
        window.click("settings-cancel", cx);
    })
    .expect("取消关闭设置窗口");
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 1, "取消后只保留主窗口");
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}

#[gpui_kit::test]
fn settings_search_filters_tree_and_shows_empty_state(cx: &mut TestAppContext) {
    let (root, config) = temp_base("search");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[&SchemaSettingsPlugin])
            .expect("装配工程");
    });
    cx.run_until_parked();
    let (view, cx) = cx.add_window_view(SettingsView::new);
    cx.update(|window, cx| {
        window.render_frame(cx);
        let search = view.read(cx).search_input();
        let sync = |cx: &mut gpui_kit::App| {
            view.update(cx, |view, cx| view.sync_selection_to_search(cx));
        };
        set_input(window, cx, &search, "调试");
        sync(cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-page-run").is_none());
        assert!(window.try_find("settings-page-build.debugger").is_some());
        assert_eq!(window.find("settings-title").label(), Some("调试器"));

        set_input(window, cx, &search, "运行目标");
        sync(cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-page-build.run-targets").is_none());

        set_input(window, cx, &search, "云");
        sync(cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-page-build.clouds").is_none());

        set_input(window, cx, &search, "fixture-schema");
        sync(cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-page-group.build").is_none());
        assert!(
            window
                .try_find("settings-page-vendor.fixture.schema")
                .is_some()
        );
        assert_eq!(view.read(cx).selected_page(), SCHEMA_PAGE);
        assert!(
            window
                .try_find("settings-schema-vendor.fixture.schema-enabled")
                .is_some()
        );

        set_input(window, cx, &search, "nothing-matches");
        sync(cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-page-vendor.fixture.schema")
                .is_none()
        );
        assert!(window.try_find("settings-empty").is_some());
        assert!(window.try_find("settings-tree-empty").is_some());
        assert!(window.try_find("settings-title").is_none());

        set_input(window, cx, &search, "");
        sync(cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-empty").is_none());
        assert!(window.try_find("settings-page-look-feel").is_some());
        assert_eq!(view.read(cx).selected_page(), SCHEMA_PAGE);
    });
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}

#[gpui_kit::test]
fn generic_leaf_page_bool_choice_input_validate_apply_persist_and_reset(cx: &mut TestAppContext) {
    use keyide_platform::serde_json::Value;
    use keyide_ui::api::settings::ui::SettingsView;

    let (root, config) = temp_base("generic-edit");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[&VendorFixturePlugin])
            .expect("装配工程");
    });
    cx.run_until_parked();
    let (view, cx) = cx.add_window_view(SettingsView::new);
    let pages = view.read_with(cx, |view, _| pages_host(view));
    let project = view.read_with(cx, |view, _| view.project().cloned().expect("工程"));
    let settings = project.settings_service();
    let (limit, label) = pages.read_with(cx, |pages, _| {
        let generic = pages.generic_pages();
        (
            generic.input_for(GENERIC_PAGE, "limit").expect("并发上限"),
            generic.input_for(GENERIC_PAGE, "label").expect("任务标签"),
        )
    });

    // 越界应定位错误且不改持久值。
    view.update(cx, |view, cx| view.select_page(GENERIC_PAGE, false, cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        set_input(window, cx, &limit, "99");
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        let message = window
            .find("settings-message")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(message.contains("1–32"), "越界校验错误应显示：{message}");
        assert_eq!(view.read(cx).error_page(), Some(GENERIC_PAGE));
        assert_eq!(view.read(cx).selected_page(), GENERIC_PAGE);
        assert_eq!(
            settings
                .get_raw("idea.settings.vendor.fixture.settings.limit")
                .expect("读取持久值"),
            Value::from(8)
        );
    });

    // 修正整数并修改文本、单选与复选框，一并应用。
    cx.update(|window, cx| {
        set_input(window, cx, &limit, "12");
        set_input(window, cx, &label, "batch");
        window.render_frame(cx);
        window.click(
            "settings-generic-vendor.fixture.settings-choice-mode-strict",
            cx,
        );
        window.click("settings-generic-vendor.fixture.settings-bool-enabled", cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).message(), Some("设置已应用"));
        assert!(!view.read(cx).is_dirty(cx));
    });
    for (key, expected) in [
        ("limit", Value::from(12)),
        ("label", Value::from("batch")),
        ("mode", Value::from("strict")),
        ("enabled", Value::Bool(false)),
    ] {
        assert_eq!(
            settings
                .get_raw(&format!("idea.settings.vendor.fixture.settings.{key}"))
                .expect("读取持久值"),
            expected
        );
    }

    // 恢复已保存的值：只改草稿。
    cx.update(|window, cx| {
        window.click("settings-generic-vendor.fixture.settings-bool-enabled", cx);
        set_input(window, cx, &label, "not saved");
        window.render_frame(cx);
        assert!(view.read(cx).is_dirty(cx));
        window.click("settings-generic-reset-vendor.fixture.settings", cx);
        window.render_frame(cx);
        assert!(!view.read(cx).is_dirty(cx));
        assert_eq!(label.read(cx).value().as_ref(), "batch");
    });
    assert_eq!(
        settings
            .get_raw("idea.settings.vendor.fixture.settings.enabled")
            .expect("读取启用任务"),
        Value::Bool(false)
    );

    // 新设置窗应加载保存的整数和单选值。
    let (view2, cx2) = cx.add_window_view(SettingsView::new);
    let pages2 = view2.read_with(cx2, |view, _| pages_host(view));
    pages2.read_with(cx2, |pages, cx| {
        let generic = pages.generic_pages();
        let limit = generic.input_for(GENERIC_PAGE, "limit").expect("并发上限");
        assert_eq!(limit.read(cx).value().as_ref(), "12");
        assert_eq!(generic.choice_value(GENERIC_PAGE, "mode"), Some("strict"));
    });
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}
