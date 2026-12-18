//! 设置表单与 Esc 测试（P7.1/P7.2）：保存并 reload runtime、校验切页与错误标记、Esc 行为。

use super::*;
use crate::debug::DEBUG_ADAPTER_KEY;
use crate::run::RUN_CONFIGURATIONS_KEY;
use crate::test_runtime::TEST_COMMAND_KEY;
use gpui_kit::component::input::InputState;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Focusable as _, TestAppContext};
use keyide_platform::debugger::DebugAdapterConfig;
use keyide_platform::execution::{RunConfiguration, RunConfigurationList};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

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

    let events = Rc::new(RefCell::new(Vec::new()));
    let event_log = Rc::clone(&events);
    let _subscription = project
        .settings_service()
        .subscribe(move |event| event_log.borrow_mut().push(event.clone()));
    let (view, cx) = cx.add_window_view(SettingsView::new);
    cx.update(|window, cx| {
        window.render_frame(cx);
        view.update(cx, |view, cx| {
            assert_eq!(view.run.name.value(cx), "Demo");
            assert_eq!(view.debug.command.value(cx), "lldb-dap");
            assert_eq!(view.test.name.value(cx), "旧测试");
            assert!(!view.is_dirty(cx));
        });
        assert_eq!(
            window.find("settings-apply").label(),
            Some("应用(A)"),
            "应用按钮沿用 CLion 中文文案"
        );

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
        for id in ["run", "debug", "test"] {
            assert!(
                window.try_find(format!("settings-modified-{id}")).is_some(),
                "未保存页 {id} 应在树中显示修改标记"
            );
        }
        view.update(cx, |view, cx| {
            assert!(view.is_dirty(cx));
            assert_eq!(view.apply_all(cx), Ok(()));
            assert!(!view.is_dirty(cx));
            assert_eq!(view.message.as_deref(), Some("设置已应用"));
            assert!(!view.message_is_error);
        });
        window.render_frame(cx);
        for id in ["run", "debug", "test"] {
            assert!(window.try_find(format!("settings-modified-{id}")).is_none());
        }
    });
    cx.run_until_parked();

    cx.update(|_, cx| {
        let run_list =
            crate::settings_schema::load_run_configurations(&project).expect("读运行配置");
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

        let adapter = crate::settings_schema::load_debug_adapter(&project).expect("读调试适配器");
        assert_eq!(adapter.command, "gdb");
        assert_eq!(adapter.args, vec!["--interpreter=dap", "--args"]);
        assert_eq!(
            adapter.env,
            vec![
                ("DBG".to_string(), "1".to_string()),
                ("MODE".to_string(), "fast".to_string())
            ]
        );

        let test_config = crate::settings_schema::load_test_command(&project)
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
        let events = events.borrow();
        for key in [RUN_CONFIGURATIONS_KEY, DEBUG_ADAPTER_KEY, TEST_COMMAND_KEY] {
            let event = events
                .iter()
                .find(|event| event.key == key)
                .unwrap_or_else(|| panic!("设置应用应发布 {key} 变更事件: {events:?}"));
            assert_eq!(
                event.scope,
                keyide_platform::settings::SettingScope::Project
            );
            assert!(event.new_value.is_some());
        }
    });
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}

#[gpui_kit::test]
fn settings_validation_switches_to_the_failing_page_and_keeps_the_window_open(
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
        view.update(cx, |view, cx| view.select_page("test", true, cx));
        let command = view.read(cx).debug.command.input.clone();
        set_input(window, cx, &command, "   ");
        let test_program = view.read(cx).test.program.input.clone();
        set_input(window, cx, &test_program, "python");
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(window.find("settings-title").label(), Some("调试适配器"));
        assert!(
            window
                .find("settings-message")
                .label()
                .is_some_and(|text| text.contains("调试适配器命令不能为空"))
        );
        assert_eq!(
            window.find("settings-modified-debug").label(),
            Some("错误"),
            "校验失败页在树中显示错误标记"
        );
        view.update(cx, |view, cx| {
            assert_eq!(view.error_page.as_deref(), Some("debug"));
            let error = view.apply_all(cx).expect_err("空调试命令应校验失败");
            assert_eq!(error.0, "debug");
            assert!(error.1.contains("调试适配器命令不能为空"), "{}", error.1);
        });
    });
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}

#[gpui_kit::test]
fn settings_window_consumes_external_change_events_for_clean_drafts(cx: &mut TestAppContext) {
    let (root, config) = temp_base("external-change");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("装配工程");
    });
    cx.run_until_parked();
    let project = cx.update(|cx| crate::kernel::project(cx).expect("工程").clone());
    let (view, cx) = cx.add_window_view(SettingsView::new);
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(view.read(cx).debug.command.value(cx), "gdb");
    });

    crate::settings_schema::save_debug_adapter(
        &project,
        &DebugAdapterConfig::new("external-dap").with_args(["--stdio"]),
    )
    .expect("外部写入调试适配器");

    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(view.read(cx).debug.command.value(cx), "external-dap");
        assert_eq!(view.read(cx).debug.args.value(cx), "--stdio");
        assert!(!view.read(cx).debug.is_dirty(cx));
    });
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}

#[gpui_kit::test]
fn configurable_validation_blocks_settings_apply(cx: &mut TestAppContext) {
    use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};

    struct InvalidSettingsPage;

    fn invalid_page() -> Result<(), String> {
        Err("插件页校验失败".to_owned())
    }

    impl Plugin for InvalidSettingsPage {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("invalid.settings", "Invalid Settings", "1.0")
        }

        fn contribute(&self, host: &mut PluginHost<'_>) {
            crate::settings_pages::contribute(
                host,
                crate::settings_pages::Configurable::new("bad.page", "坏设置页")
                    .with_validate(invalid_page),
            );
        }
    }

    let (root, config) = temp_base("configurable-validate");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[&InvalidSettingsPage])
            .expect("装配工程");
    });
    cx.run_until_parked();
    let (view, cx) = cx.add_window_view(SettingsView::new);
    cx.update(|window, cx| {
        window.render_frame(cx);
        view.update(cx, |view, cx| {
            let (page, message) = view.apply_all(cx).expect_err("Configurable 校验应阻断应用");
            assert_eq!(page, "plugin:bad.page");
            assert!(message.contains("插件页校验失败"), "{message}");
        });
    });
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}

#[gpui_kit::test]
fn settings_escape_clears_search_then_closes_window(cx: &mut TestAppContext) {
    let (root, config) = temp_base("escape");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("装配工程");
    });
    cx.run_until_parked();
    let (view, cx) = cx.add_window_view(SettingsView::new);
    cx.update(|window, cx| {
        window.render_frame(cx);
        let focus = view.read(cx).search.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
    });
    cx.simulate_input("调试");
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(view.read(cx).search.read(cx).value().as_ref(), "调试");
        assert_eq!(window.find("settings-title").label(), Some("调试适配器"));
    });
    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(view.read(cx).search.read(cx).value().as_ref(), "");
        assert!(
            window.try_find("settings-root").is_some(),
            "第一次 Esc 仅清搜索，不关闭窗口"
        );
    });
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(cx.windows().is_empty(), "搜索为空时 Esc 关闭设置窗口");
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}
