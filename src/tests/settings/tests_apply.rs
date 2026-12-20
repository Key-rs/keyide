//! 设置表单与 Esc 测试（P7.1/P7.2）：保存并 reload runtime、校验切页与错误标记、Esc 行为。

use super::*;
use crate::debug::DEBUG_ADAPTER_KEY;
use crate::run::RUN_CONFIGURATIONS_KEY;
use crate::test_runtime::TEST_COMMAND_KEY;
use gpui_kit::component::input::InputState;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, Focusable as _, TestAppContext, Window};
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

type IdeaSettingsPages = keyide_product_idea::settings_pages::IdeaSettingsPages;
type IdeaSettingsPagesController = keyide_product_idea::settings_pages::IdeaSettingsPagesController;

fn idea_pages(view: &SettingsView, _cx: &gpui_kit::App) -> Entity<IdeaSettingsPages> {
    let controller = view.pages_controller();
    let controller = controller.borrow();
    controller
        .as_any()
        .downcast_ref::<IdeaSettingsPagesController>()
        .expect("IDEA settings pages controller")
        .pages_entity()
        .clone()
}

fn input_text(input: &Entity<InputState>, cx: &gpui_kit::App) -> String {
    input.read(cx).value().to_string()
}

#[gpui_kit::test]
fn settings_apply_persists_all_pages_and_reloads_runtimes(cx: &mut TestAppContext) {
    let (root, config) = temp_base("apply");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("装配工程");
    });
    cx.run_until_parked();
    let project = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone()
    });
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
            let pages = idea_pages(view, cx);
            let pages = pages.read(cx);
            assert_eq!(
                input_text(&pages.run_input("name").expect("run.name"), cx),
                "Demo"
            );
            assert_eq!(
                input_text(&pages.debug_input("command").expect("debug.command"), cx),
                "lldb-dap"
            );
            assert_eq!(
                input_text(&pages.test_input("name").expect("test.name"), cx),
                "旧测试"
            );
            assert!(!view.is_dirty(cx));
        });
        assert_eq!(
            window.find("settings-apply").label(),
            Some("应用(A)"),
            "应用按钮沿用 IDEA 中文文案"
        );

        let pages = idea_pages(view.read(cx), cx);
        let fields: [(&str, Entity<InputState>); 10] = [
            ("Renamed Demo", pages.read(cx).run_input("name").unwrap()),
            ("python", pages.read(cx).run_input("program").unwrap()),
            (
                "-u \"main.py\" extra",
                pages.read(cx).run_input("args").unwrap(),
            ),
            ("", pages.read(cx).run_input("workdir").unwrap()),
            ("gdb", pages.read(cx).debug_input("command").unwrap()),
            (
                "--interpreter=dap --args",
                pages.read(cx).debug_input("args").unwrap(),
            ),
            (
                "DBG=1; MODE=fast",
                pages.read(cx).debug_input("env").unwrap(),
            ),
            ("Unit Tests", pages.read(cx).test_input("name").unwrap()),
            ("python3", pages.read(cx).test_input("program").unwrap()),
            ("-m unittest -v", pages.read(cx).test_input("args").unwrap()),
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
            assert_eq!(view.message(), Some("设置已应用"));
            assert!(!view.message_is_error());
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
        let pages = idea_pages(view.read(cx), cx);
        let command = pages.read(cx).debug_input("command").unwrap();
        set_input(window, cx, &command, "   ");
        let test_program = pages.read(cx).test_input("program").unwrap();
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
            assert_eq!(view.error_page(), Some("debug"));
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
    let project = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone()
    });
    let (view, cx) = cx.add_window_view(SettingsView::new);
    cx.update(|window, cx| {
        window.render_frame(cx);
        let pages = idea_pages(view.read(cx), cx);
        assert_eq!(
            input_text(&pages.read(cx).debug_input("command").unwrap(), cx),
            "gdb"
        );
    });

    crate::settings_schema::save_debug_adapter(
        &project,
        &DebugAdapterConfig::new("external-dap").with_args(["--stdio"]),
    )
    .expect("外部写入调试适配器");

    cx.update(|window, cx| {
        window.render_frame(cx);
        let pages = idea_pages(view.read(cx), cx);
        let pages = pages.read(cx);
        assert_eq!(
            input_text(&pages.debug_input("command").unwrap(), cx),
            "external-dap"
        );
        assert_eq!(
            input_text(&pages.debug_input("args").unwrap(), cx),
            "--stdio"
        );
        assert!(!view.read(cx).is_dirty(cx));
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
fn language_servers_page_saves_both_scopes_reloads_runtime_and_shows_health(
    cx: &mut TestAppContext,
) {
    use keyide_platform::language::{
        LanguageDescriptor, LanguageServerConfig, LanguageServerOverride, LanguageServerSettings,
    };
    use keyide_platform::settings::SettingScope;
    use keyide_platform::vfs::FileType;
    use std::collections::BTreeMap;

    let (root, config) = temp_base("language-servers");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("装配工程");
    });
    cx.run_until_parked();
    let project = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone()
    });
    // 预置工程级禁用，随后让运行时注册描述符（禁用时不会真的 spawn 进程）。
    let initial = LanguageServerSettings {
        servers: BTreeMap::from([(
            "rust".to_string(),
            LanguageServerOverride {
                enabled: Some(false),
                ..Default::default()
            },
        )]),
    };
    crate::settings_schema::save_language_server_settings_in(
        &project,
        SettingScope::Project,
        &initial,
    )
    .expect("预置禁用");
    let descriptor = LanguageDescriptor::new("rust", "Rust", [FileType::new("rust")])
        .with_server(LanguageServerConfig::new("rust-analyzer"));
    let runtime = cx.update(|cx| crate::workspace_session::language(cx).expect("语言运行时"));
    cx.update(|cx| {
        runtime.update(cx, |runtime, cx| {
            runtime.set_lsp_enabled_for_test(true);
            let result = runtime.ensure_server(&descriptor, cx);
            assert!(matches!(result, Ok(None)), "禁用配置不应启动服务器");
        });
    });

    let events = Rc::new(RefCell::new(Vec::new()));
    let event_log = Rc::clone(&events);
    let _subscription = project
        .settings_service()
        .subscribe(move |event| event_log.borrow_mut().push(event.clone()));
    let (view, cx) = cx.add_window_view(SettingsView::new);
    view.update(cx, |view, cx| {
        view.select_page("language.servers", true, cx)
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("settings-title").label(), Some("语言服务器"));
        assert!(window.try_find("settings-language-servers").is_some());
        assert!(window.try_find("settings-language-health-rust").is_some());
        assert!(
            window
                .find("settings-language-health-rust")
                .label()
                .is_some_and(|text| text.contains("已禁用"))
        );
        let view_ref = view.read(cx);
        let pages = idea_pages(view_ref, cx);
        let pages = pages.read(cx);
        assert_eq!(
            pages.language_servers_scope(),
            keyide_platform::settings::SettingScope::Project
        );
        assert_eq!(
            pages.language_server_enabled("rust", keyide_platform::settings::SettingScope::Project),
            Some(false)
        );
        assert_eq!(
            pages.language_server_enabled(
                "rust",
                keyide_platform::settings::SettingScope::Application
            ),
            Some(true)
        );

        // 切换到应用级页签并写入应用级命令/环境变量。
        window.click("settings-language-scope-application", cx);
        window.render_frame(cx);
        let pages = idea_pages(view.read(cx), cx);
        assert_eq!(
            pages.read(cx).language_servers_scope(),
            keyide_platform::settings::SettingScope::Application
        );
        let pages = idea_pages(view.read(cx), cx);
        let app_command = pages
            .read(cx)
            .language_server_input(
                "rust",
                keyide_platform::settings::SettingScope::Application,
                "command",
            )
            .expect("应用级 command 输入框");
        let app_env = pages
            .read(cx)
            .language_server_input(
                "rust",
                keyide_platform::settings::SettingScope::Application,
                "env",
            )
            .expect("应用级 env 输入框");
        set_input(window, cx, &app_command, "keyide-app-missing");
        set_input(window, cx, &app_env, "APP_ONLY=1");

        // 切回工程级：启用 Rust、覆盖命令与参数，环境变量独立成层。
        window.click("settings-language-scope-project", cx);
        window.render_frame(cx);
        window.click("settings-language-enabled-rust", cx);
        window.render_frame(cx);
        let pages = idea_pages(view.read(cx), cx);
        assert_eq!(
            pages
                .read(cx)
                .language_server_enabled("rust", keyide_platform::settings::SettingScope::Project),
            Some(true),
            "点击后应切换启用状态"
        );
        let project_command = pages
            .read(cx)
            .language_server_input(
                "rust",
                keyide_platform::settings::SettingScope::Project,
                "command",
            )
            .expect("工程级 command 输入框");
        let project_args = pages
            .read(cx)
            .language_server_input(
                "rust",
                keyide_platform::settings::SettingScope::Project,
                "args",
            )
            .expect("工程级 args 输入框");
        let project_env = pages
            .read(cx)
            .language_server_input(
                "rust",
                keyide_platform::settings::SettingScope::Project,
                "env",
            )
            .expect("工程级 env 输入框");
        set_input(window, cx, &project_command, "keyide-missing-custom");
        set_input(window, cx, &project_args, "--stdio --flag");
        set_input(window, cx, &project_env, "RUST_LOG=debug");
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-modified-language.servers")
                .is_some(),
            "语言服务器页应在树中显示未保存标记"
        );
        view.update(cx, |view, cx| {
            assert!(view.is_dirty(cx));
            assert_eq!(view.apply_all(cx), Ok(()));
            assert!(!view.is_dirty(cx));
        });
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-modified-language.servers")
                .is_none()
        );
    });
    cx.run_until_parked();

    cx.update(|_, cx| {
        let app = crate::settings_schema::load_language_server_settings_in(
            &project,
            keyide_platform::settings::SettingScope::Application,
        )
        .expect("读应用层");
        let app_rust = app.servers.get("rust").expect("应用级 rust");
        assert_eq!(app_rust.command.as_deref(), Some("keyide-app-missing"));
        assert_eq!(app_rust.env.get("APP_ONLY").map(String::as_str), Some("1"));
        let project_layer = crate::settings_schema::load_language_server_settings_in(
            &project,
            keyide_platform::settings::SettingScope::Project,
        )
        .expect("读工程层");
        let project_rust = project_layer.servers.get("rust").expect("工程级 rust");
        assert_eq!(
            project_rust.enabled, None,
            "启用状态回到描述符默认 true 时清理冗余覆盖（继承默认）"
        );
        assert_eq!(
            project_rust.command.as_deref(),
            Some("keyide-missing-custom")
        );
        assert_eq!(
            project_rust.args,
            Some(vec!["--stdio".to_string(), "--flag".to_string()])
        );
        assert_eq!(
            project_rust.env.get("RUST_LOG").map(String::as_str),
            Some("debug")
        );
        let events = events.borrow();
        for scope in [
            keyide_platform::settings::SettingScope::Application,
            keyide_platform::settings::SettingScope::Project,
        ] {
            assert!(
                events.iter().any(|event| event.key
                    == crate::settings_schema::LANGUAGE_SERVERS_KEY
                    && event.scope == scope),
                "保存应发布 {scope:?} 作用域变更事件: {events:?}"
            );
        }
        drop(events);

        // 真实消费者：运行时热重载并应用应用级+工程级合并后的配置。
        let health = runtime.read(cx).server_health("rust").expect("健康快照");
        assert!(health.enabled);
        assert_eq!(health.command, "keyide-missing-custom");
        assert_eq!(
            health.args,
            vec!["--stdio".to_string(), "--flag".to_string()]
        );
        assert!(
            health
                .env
                .contains(&("APP_ONLY".to_string(), "1".to_string()))
        );
        assert!(
            health
                .env
                .contains(&("RUST_LOG".to_string(), "debug".to_string()))
        );
        assert!(matches!(
            health.state,
            keyide_platform::language::LanguageState::Failed(_)
        ));
        assert!(health.logs.iter().any(|line| line.contains("配置已更新")));
        assert!(health.logs.iter().any(|line| line.contains("启动失败")));

        // 外部修改（未脏草稿）通过 SettingsService 事件刷新设置页字段。
        let external = LanguageServerSettings {
            servers: BTreeMap::from([(
                "rust".to_string(),
                LanguageServerOverride {
                    enabled: Some(true),
                    command: Some("external-custom".into()),
                    ..Default::default()
                },
            )]),
        };
        crate::settings_schema::save_language_server_settings_in(
            &project,
            keyide_platform::settings::SettingScope::Project,
            &external,
        )
        .expect("外部写入");
    });

    cx.update(|window, cx| {
        window.render_frame(cx);
        let pages = idea_pages(view.read(cx), cx);
        let command = pages
            .read(cx)
            .language_server_input(
                "rust",
                keyide_platform::settings::SettingScope::Project,
                "command",
            )
            .expect("工程级 command 输入框");
        assert_eq!(
            input_text(&command, cx),
            "external-custom",
            "未脏草稿应消费外部设置事件"
        );
        let health_label = window
            .find("settings-language-health-rust")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            health_label.contains("external-custom") || health_label.contains("失败"),
            "健康卡片应显示实时状态/命令: {health_label}"
        );
        window.click("settings-language-restart-rust", cx);
        window.render_frame(cx);
        assert!(
            view.read(cx)
                .message()
                .is_some_and(|message| message.contains("重启语言服务器失败")
                    || message.contains("已请求重启语言服务器 rust")),
            "重启入口应反馈成功或失败: {:?}",
            view.read(cx).message()
        );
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
        let focus = view.read(cx).search_input().read(cx).focus_handle(cx);
        window.focus(&focus, cx);
    });
    cx.simulate_input("调试");
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            view.read(cx).search_input().read(cx).value().as_ref(),
            "调试"
        );
        assert_eq!(window.find("settings-title").label(), Some("调试适配器"));
    });
    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(view.read(cx).search_input().read(cx).value().as_ref(), "");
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

struct SchemaSettingsPlugin;

fn schema_validate() -> Result<(), String> {
    Ok(())
}

fn schema_reset(application: &keyide_platform::Application) -> Result<(), String> {
    let service = application.settings_service();
    for key in [
        "plugin.file.enabled",
        "plugin.file.mode",
        "plugin.file.limit",
    ] {
        service
            .reset_raw(key, keyide_platform::settings::SettingScope::Application)
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

impl keyide_platform::plugin::Plugin for SchemaSettingsPlugin {
    fn descriptor(&self) -> keyide_platform::plugin::PluginDescriptor {
        keyide_platform::plugin::PluginDescriptor::new(
            "schema-settings-plugin",
            "Schema Settings",
            "1.0",
        )
    }

    fn contribute(&self, host: &mut keyide_platform::plugin::PluginHost<'_>) {
        use keyide_platform::settings::{SettingKey, SettingScope};
        let service = host.settings_service();
        service
            .register(&SettingKey::new(
                "plugin.file.enabled",
                "plugin-settings",
                SettingScope::Application,
                false,
            ))
            .expect("注册 bool 字段");
        service
            .register(&SettingKey::new(
                "plugin.file.mode",
                "plugin-settings",
                SettingScope::Application,
                "fast".to_owned(),
            ))
            .expect("注册 choice 字段");
        service
            .register(&SettingKey::new(
                "plugin.file.limit",
                "plugin-settings",
                SettingScope::Application,
                5i32,
            ))
            .expect("注册 integer 字段");
        crate::settings_pages::contribute(
            host,
            crate::settings_pages::Configurable::new("plugin.settings", "插件设置页")
                .with_description("Schema 驱动的插件设置页")
                .with_keywords(&["schema", "plugin"])
                .with_parent("group.appearance")
                .with_field(
                    crate::settings_pages::SettingsField::boolean(
                        "plugin.file.enabled",
                        "启用文件钩子",
                    )
                    .with_description("是否启用插件文件钩子"),
                )
                .with_field(crate::settings_pages::SettingsField::choice(
                    "plugin.file.mode",
                    "运行模式",
                    &["fast", "safe"],
                ))
                .with_field(crate::settings_pages::SettingsField::integer(
                    "plugin.file.limit",
                    "上限",
                ))
                .with_validate(schema_validate)
                .with_reset(schema_reset),
        );
    }
}

#[gpui_kit::test]
fn plugin_configurable_schema_fields_edit_apply_and_reset(cx: &mut TestAppContext) {
    use keyide_platform::settings::SettingScope;
    use serde_json::Value;

    let (root, config) = temp_base("plugin-schema");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[&SchemaSettingsPlugin])
            .expect("装配工程");
    });
    cx.run_until_parked();
    let application = cx.update(|cx| {
        keyide_ui::host::current_application(cx)
            .expect("应用")
            .clone()
    });
    let project = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone()
    });

    let (view, cx) = cx.add_window_view(SettingsView::new);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            let path = tree::path_ids(view.tree(), "plugin:plugin.settings")
                .expect("插件设置页应进入分类树");
            assert_eq!(
                path.first().map(String::as_str),
                Some("group.appearance"),
                "with_parent 应把插件页挂到指定分组: {path:?}"
            );
            view.select_page("plugin:plugin.settings", true, cx);
        });
        window.render_frame(cx);
        assert_eq!(window.find("settings-title").label(), Some("插件设置页"));
        assert!(
            window
                .try_find("settings-plugin-reset-plugin.settings")
                .is_some()
        );
        assert!(!view.read(cx).is_dirty(cx));

        window.click(
            "settings-plugin-plugin.settings-field-plugin.file.enabled",
            cx,
        );
        window.click(
            "settings-plugin-choice-plugin.settings-plugin.file.mode-safe",
            cx,
        );
        window.render_frame(cx);
        assert_eq!(
            window
                .find("settings-plugin-plugin.settings-field-plugin.file.enabled")
                .label(),
            Some("启用文件钩子：已启用")
        );
        assert!(
            window
                .try_find("settings-modified-plugin:plugin.settings")
                .is_some(),
            "未保存的插件字段应在分类树显示修改标记"
        );
        let pages = idea_pages(view.read(cx), cx);
        let limit = pages
            .read(cx)
            .plugin_field_input("plugin.settings", "plugin.file.limit")
            .expect("integer 字段输入框");
        limit.update(cx, |input, cx| input.set_value("12", window, cx));
        window.render_frame(cx);
        assert!(view.read(cx).is_dirty(cx));

        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).message(), Some("设置已应用"));
        assert!(
            window
                .try_find("settings-modified-plugin:plugin.settings")
                .is_none()
        );
    });
    assert_eq!(
        application
            .settings_service()
            .get_raw("plugin.file.enabled")
            .expect("bool 字段"),
        Value::Bool(true)
    );
    assert_eq!(
        application
            .settings_service()
            .get_raw("plugin.file.mode")
            .expect("choice 字段"),
        Value::String("safe".to_owned())
    );
    assert_eq!(
        application
            .settings_service()
            .get_raw("plugin.file.limit")
            .expect("integer 字段"),
        Value::from(12)
    );
    assert_eq!(
        project
            .settings_service()
            .get_raw_in("plugin.file.enabled", SettingScope::Application)
            .expect("工程服务读应用层"),
        Some(Value::Bool(true))
    );

    // 页面 reset 钩子清除持久化值并把草稿控件刷新回默认。
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-plugin-reset-plugin.settings", cx);
        window.render_frame(cx);
        assert!(
            view.read(cx)
                .message()
                .is_some_and(|message| message.contains("已重置"))
        );
        assert!(!view.read(cx).is_dirty(cx));
        assert_eq!(
            window
                .find("settings-plugin-plugin.settings-field-plugin.file.enabled")
                .label(),
            Some("启用文件钩子：未启用")
        );
        let pages = idea_pages(view.read(cx), cx);
        let limit = pages
            .read(cx)
            .plugin_field_input("plugin.settings", "plugin.file.limit")
            .expect("integer 字段输入框");
        assert_eq!(limit.read(cx).value().as_ref(), "5");
    });
    assert_eq!(
        application
            .settings_service()
            .get_raw("plugin.file.enabled")
            .expect("reset 后默认值"),
        Value::Bool(false)
    );
    assert_eq!(
        application
            .settings_service()
            .get_raw("plugin.file.mode")
            .expect("reset 后默认值"),
        Value::String("fast".to_owned())
    );
    assert_eq!(
        application
            .settings_service()
            .get_raw("plugin.file.limit")
            .expect("reset 后默认值"),
        Value::from(5)
    );
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}

#[gpui_kit::test]
fn unsaved_changes_prompt_before_switching_pages_and_restore_drafts_on_discard(
    cx: &mut TestAppContext,
) {
    let (root, config) = temp_base("leave-confirm");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("装配工程");
    });
    cx.run_until_parked();
    let (view, cx) = cx.add_window_view(SettingsView::new);
    cx.update(|window, cx| {
        window.render_frame(cx);
        view.update(cx, |view, cx| view.select_page("run", true, cx));
        let pages = idea_pages(view.read(cx), cx);
        let name = pages.read(cx).run_input("name").unwrap();
        let original = input_text(&name, cx);
        set_input(window, cx, &name, "Dirty Run");
        window.render_frame(cx);
        assert!(view.read(cx).is_dirty(cx));

        // 点击分类树里的“调试适配器”→ 进入确认态而不直接切页。
        window.click("settings-page-debug", cx);
        window.render_frame(cx);
        assert_eq!(window.find("settings-title").label(), Some("运行配置"));
        assert_eq!(view.read(cx).pending_switch_target(), Some("debug"));
        assert!(window.try_find("settings-leave-confirm").is_some());
        assert!(
            window
                .find("settings-leave-message")
                .label()
                .is_some_and(|text| text.contains("调试适配器")),
            "确认框说明目标页与放弃后果"
        );
        assert!(window.find("settings-leave-discard").label() == Some("放弃更改"));
        assert!(window.find("settings-leave-cancel").label() == Some("取消"));

        // 取消：留在当前页、草稿保留。
        window.click("settings-leave-cancel", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-leave-confirm").is_none());
        assert_eq!(view.read(cx).pending_switch_target(), None);
        assert_eq!(window.find("settings-title").label(), Some("运行配置"));
        assert!(view.read(cx).is_dirty(cx));

        // 再次切页并放弃：切到调试适配器，运行配置草稿恢复为原值。
        window.click("settings-page-debug", cx);
        window.render_frame(cx);
        window.click("settings-leave-discard", cx);
        window.render_frame(cx);
        assert_eq!(window.find("settings-title").label(), Some("调试适配器"));
        assert!(window.try_find("settings-leave-confirm").is_none());
        assert!(!view.read(cx).is_dirty(cx));
        view.update(cx, |view, cx| view.select_page("run", true, cx));
        window.render_frame(cx);
        let pages = idea_pages(view.read(cx), cx);
        let name = pages.read(cx).run_input("name").unwrap();
        assert_eq!(input_text(&name, cx), original, "放弃更改后草稿恢复原值");
    });
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}

#[gpui_kit::test]
fn settings_controls_keep_dark_and_light_theme_tokens_consistent(cx: &mut TestAppContext) {
    let (root, config) = temp_base("theme-tokens");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("装配工程");
    });
    cx.run_until_parked();
    let (view, cx) = cx.add_window_view(SettingsView::new);
    cx.update(|window, cx| {
        window.render_frame(cx);
        view.update(cx, |view, cx| view.select_page("debug", true, cx));
        let pages = idea_pages(view.read(cx), cx);
        let command = pages.read(cx).debug_input("command").unwrap();
        set_input(window, cx, &command, "   ");
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("settings-modified-debug").label(),
            Some("错误"),
            "暗色主题校验失败页显示错误标记"
        );
    });

    cx.update(|_, cx| {
        crate::theme::activate_theme("IDEA Islands Light", cx).expect("切换亮色主题");
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-root").is_some());
        assert_eq!(
            window.find("settings-modified-debug").label(),
            Some("错误"),
            "亮色主题校验失败页显示错误标记"
        );
        assert!(
            window
                .find("settings-message")
                .label()
                .is_some_and(|text| text.contains("调试适配器命令不能为空"))
        );
        let light = crate::theme::settings(cx);
        assert_ne!(light.error, light.text, "亮色错误色区别于正文色");
        assert_ne!(light.sidebar_bg, light.text, "亮色设置背景区别于正文色");
    });
    cx.update(|_, cx| {
        crate::theme::activate_theme("IDEA Islands Dark", cx).expect("切回暗色主题");
    });
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}
