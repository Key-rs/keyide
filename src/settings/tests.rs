//! 设置 UI 测试（P6.2）：对话框几何/页面切换/插件页、搜索、表单持久化与校验错误。

use super::*;
use gpui_kit::TestAppContext;
use gpui_kit::component::input::InputState;
use gpui_kit::px;
use gpui_kit::test::TestWindowExt as _;
use keyide_platform::debugger::DebugAdapterConfig;
use keyide_platform::execution::{RunConfiguration, RunConfigurationList};
use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
use std::path::PathBuf;

struct FakeSettingsPlugin;

impl Plugin for FakeSettingsPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("example.fake-settings", "Fake Settings", "0.1.0")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        crate::settings_pages::contribute(
            host,
            crate::settings_pages::SettingsPageContribution::new("fake.settings", "假插件设置"),
        );
    }
}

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

#[gpui_kit::test]
fn settings_dialog_opens_from_the_titlebar_gear_with_clion_geometry_and_plugin_pages(
    cx: &mut TestAppContext,
) {
    let (root, config) = temp_base("dialog");
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[&FakeSettingsPlugin])
            .expect("装配工程");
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
    });
    let window = cx
        .open_window(gpui_kit::size(px(1384.), px(992.)), |window, cx| {
            let view = cx.new(|cx| crate::workspace::Workspace::new(window, cx));
            gpui_kit::base::Root::new(view, window, cx)
        })
        .into();
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.click("titlebar-settings", cx);
    })
    .expect("点击标题栏齿轮");

    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let root = window.find("settings-root").bounds();
        assert!(
            (f32::from(root.size.width) - 1040.).abs() <= 2.,
            "设置对话框宽 1040，实测 {}",
            f32::from(root.size.width)
        );
        assert!(
            (f32::from(root.size.height) - 700.).abs() <= 2.,
            "设置对话框高 700，实测 {}",
            f32::from(root.size.height)
        );
        let sidebar = window.find("settings-sidebar").bounds();
        assert!((f32::from(sidebar.size.width) - 260.).abs() <= 1.);
        let footer = window.find("settings-footer").bounds();
        assert!((f32::from(footer.size.height) - 56.).abs() <= 1.);
        assert_eq!(window.find("settings-title").label(), Some("运行配置"));
        for page in ["run", "debug", "test", "plugin:fake.settings"] {
            assert!(
                window.try_find(format!("settings-page-{page}")).is_some(),
                "侧栏缺设置页 {page}"
            );
        }
        assert_eq!(
            window.find("settings-page-plugin:fake.settings").label(),
            Some("假插件设置")
        );

        window.click("settings-page-debug", cx);
        window.render_frame(cx);
        assert_eq!(window.find("settings-title").label(), Some("调试适配器"));
        window.click("settings-page-plugin:fake.settings", cx);
        window.render_frame(cx);
        assert_eq!(window.find("settings-title").label(), Some("假插件设置"));

        window.click("settings-cancel", cx);
        window.render_frame(cx);
        assert!(
            window.try_find("settings-root").is_none(),
            "取消应关闭设置对话框"
        );
    })
    .expect("检查设置对话框");
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}

#[gpui_kit::test]
fn settings_apply_persists_all_pages_and_reloads_runtimes(cx: &mut TestAppContext) {
    let (root, config) = temp_base("apply");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("装配工程");
    });
    cx.run_until_parked();
    let project = cx.update(|cx| crate::kernel::project(cx).expect("工程").clone());
    project
        .settings()
        .save_json(
            RUN_CONFIGURATIONS_KEY,
            &RunConfigurationList {
                configurations: vec![
                    RunConfiguration::new("demo", "Demo", "python")
                        .with_args(["main.py"])
                        .with_working_directory("work")
                        .with_env([("ORIGINAL", "1")]),
                ],
                active: Some("demo".into()),
            },
        )
        .expect("预置运行配置");
    project
        .settings()
        .save_json(
            DEBUG_ADAPTER_KEY,
            &DebugAdapterConfig::new("lldb-dap").with_args(["--old"]),
        )
        .expect("预置调试适配器");
    project
        .settings()
        .save_json(
            TEST_COMMAND_KEY,
            &RunConfiguration::new("tests", "旧测试", "python").with_args(["-m", "unittest"]),
        )
        .expect("预置测试命令");
    // 让运行时按预置设置重新加载（init 时它们还是空设置）。
    cx.update(|cx| {
        if let Some(run) = crate::workspace_session::run(cx) {
            run.update(cx, |run, cx| {
                run.open_project(Some(root.clone()), &project, cx)
            });
        }
        if let Some(debug) = crate::workspace_session::debug(cx) {
            debug.update(cx, |debug, cx| {
                debug.open_project(Some(root.clone()), &project, cx);
            });
        }
        if let Some(tests) = crate::workspace_session::tests(cx) {
            tests.update(cx, |tests, cx| {
                tests.open_project(Some(root.clone()), &project, cx);
            });
        }
    });
    cx.run_until_parked();

    let (view, cx) = cx.add_window_view(SettingsView::new);
    cx.update(|window, cx| {
        window.render_frame(cx);
        view.update(cx, |view, cx| {
            assert_eq!(view.run.name.value(cx), "Demo");
            assert_eq!(view.debug.command.value(cx), "lldb-dap");
            assert_eq!(view.test.name.value(cx), "旧测试");
            assert!(!view.is_dirty(cx));
        });

        let fields: [(&str, Entity<InputState>); 10] = [
            ("Renamed Demo", view.read(cx).run.name.input.clone()),
            ("python", view.read(cx).run.program.input.clone()),
            ("-u \"main.py\" extra", view.read(cx).run.args.input.clone()),
            ("", view.read(cx).run.workdir.input.clone()),
            ("gdb", view.read(cx).debug.command.input.clone()),
            (
                "--interpreter=dap --args",
                view.read(cx).debug.args.input.clone(),
            ),
            ("DBG=1; MODE=fast", view.read(cx).debug.env.input.clone()),
            ("Unit Tests", view.read(cx).test.name.input.clone()),
            ("python3", view.read(cx).test.program.input.clone()),
            ("-m unittest -v", view.read(cx).test.args.input.clone()),
        ];
        for (text, input) in fields {
            set_input(window, cx, &input, text);
        }
        window.render_frame(cx);
        view.update(cx, |view, cx| {
            assert!(view.is_dirty(cx));
            assert_eq!(view.apply_all(cx), Ok(()));
            assert!(!view.is_dirty(cx));
            assert_eq!(view.message.as_deref(), Some("设置已应用"));
            assert!(!view.message_is_error);
        });
    });
    cx.run_until_parked();

    cx.update(|_, cx| {
        let run_list = project
            .settings()
            .load_json::<RunConfigurationList>(RUN_CONFIGURATIONS_KEY)
            .expect("读运行配置")
            .expect("运行配置已写入");
        assert_eq!(run_list.configurations.len(), 1);
        let run_config = &run_list.configurations[0];
        assert_eq!(run_config.id, "demo");
        assert_eq!(run_config.name, "Renamed Demo");
        assert_eq!(run_config.program, "python");
        assert_eq!(run_config.args, vec!["-u", "main.py", "extra"]);
        assert_eq!(run_config.working_directory, None);
        assert_eq!(
            run_config.env,
            vec![("ORIGINAL".to_string(), "1".to_string())]
        );

        let adapter = project
            .settings()
            .load_json::<DebugAdapterConfig>(DEBUG_ADAPTER_KEY)
            .expect("读调试适配器")
            .expect("调试适配器已写入");
        assert_eq!(adapter.command, "gdb");
        assert_eq!(adapter.args, vec!["--interpreter=dap", "--args"]);
        assert_eq!(
            adapter.env,
            vec![
                ("DBG".to_string(), "1".to_string()),
                ("MODE".to_string(), "fast".to_string())
            ]
        );

        let test_config = project
            .settings()
            .load_json::<RunConfiguration>(TEST_COMMAND_KEY)
            .expect("读测试命令")
            .expect("测试命令已写入");
        assert_eq!(test_config.name, "Unit Tests");
        assert_eq!(test_config.program, "python3");
        assert_eq!(test_config.args, vec!["-m", "unittest", "-v"]);

        let run = crate::workspace_session::run(cx).expect("RunRuntime");
        assert_eq!(
            run.read(cx).active_configuration().expect("活动配置").name,
            "Renamed Demo"
        );
        let debug = crate::workspace_session::debug(cx).expect("DebugRuntime");
        assert_eq!(debug.read(cx).adapter().command, "gdb");
        assert_eq!(debug.read(cx).adapter().env.len(), 2);
        let tests = crate::workspace_session::tests(cx).expect("TestRuntime");
        assert_eq!(tests.read(cx).suite_names(), vec!["Unit Tests"]);
    });
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}

#[gpui_kit::test]
fn settings_validation_switches_to_the_failing_page_and_keeps_the_dialog_open(
    cx: &mut TestAppContext,
) {
    let (root, config) = temp_base("invalid");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("装配工程");
    });
    cx.run_until_parked();
    let (view, cx) = cx.add_window_view(SettingsView::new);
    cx.update(|window, cx| {
        window.render_frame(cx);
        view.update(cx, |view, cx| view.select_page("test", cx));
        let command = view.read(cx).debug.command.input.clone();
        set_input(window, cx, &command, "   ");
        let test_program = view.read(cx).test.program.input.clone();
        set_input(window, cx, &test_program, "python");
        view.update(cx, |view, cx| {
            let error = view.apply_all(cx).expect_err("空调试命令应校验失败");
            assert_eq!(error.0, "debug");
            assert!(error.1.contains("调试适配器命令不能为空"), "{}", error.1);
        });
    });
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}

#[gpui_kit::test]
fn settings_search_filters_pages_and_programmatic_input_updates_notify(cx: &mut TestAppContext) {
    let (root, config) = temp_base("search");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[&FakeSettingsPlugin])
            .expect("装配工程");
    });
    cx.run_until_parked();
    let (view, cx) = cx.add_window_view(SettingsView::new);
    cx.update(|window, cx| {
        window.render_frame(cx);
        let search = view.read(cx).search.clone();
        set_input(window, cx, &search, "调试");
        window.render_frame(cx);
        assert!(window.try_find("settings-page-run").is_none());
        assert!(window.try_find("settings-page-debug").is_some());
        assert_eq!(window.find("settings-title").label(), Some("调试适配器"));

        set_input(window, cx, &search, "插件");
        window.render_frame(cx);
        assert!(window.try_find("settings-page-debug").is_none());
        assert!(
            window
                .try_find("settings-page-plugin:fake.settings")
                .is_some()
        );
        assert_eq!(window.find("settings-title").label(), Some("假插件设置"));

        set_input(window, cx, &search, "nothing-matches");
        window.render_frame(cx);
        assert!(window.try_find("settings-title").is_none());
    });
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}
