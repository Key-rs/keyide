//! DebugRuntime / Debug 面板测试。

use super::*;
use gpui_kit::{AppContext as _, TestAppContext};
use keyide_platform::Application;
use keyide_platform::debugger::{
    DebugAdapterConfig, DebugAdapterDescriptor, DebugAttachConfig, Scope, StackFrame, Variable,
};
use keyide_platform::execution::{OutputStream, RunConfiguration};

impl DebugRuntime {
    pub(crate) fn test_set_stopped(&mut self, cx: &mut Context<Self>) {
        self.config_name = Some("调试 demo".into());
        self.status = DebugStatus::Stopped {
            config_name: "调试 demo".into(),
            reason: "breakpoint".into(),
            thread_id: Some(1),
        };
        self.frames = vec![StackFrame {
            id: 11,
            name: "add".into(),
            path: Some(std::path::PathBuf::from("demo.py")),
            line: 3,
            column: 1,
        }];
        self.scopes = vec![Scope {
            name: "Locals".into(),
            variables_reference: 100,
            expensive: false,
        }];
        self.variables = vec![Variable {
            name: "total".into(),
            value: "5".into(),
            type_name: Some("int".into()),
            variables_reference: 0,
        }];
        self.output.push_line(OutputStream::Stdout, "hello debug\n");
        cx.notify();
    }
}

fn temp_root(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("keyide-debug-{}-{tag}", std::process::id()));
    if root.exists() {
        std::fs::remove_dir_all(&root).ok();
    }
    std::fs::create_dir_all(&root).expect("建测试目录");
    root
}

#[gpui_kit::test]
fn breakpoints_persist_adapter_config_loads_and_toggle_state(cx: &mut TestAppContext) {
    let root = temp_root("persist");
    let config_dir = root.join("config");
    let app = Application::new(config_dir.clone());
    let project = app.open_folder(&root).expect("打开工程");
    let source = root.join("src/main.py");
    project
        .settings()
        .save_json(
            DEBUG_ADAPTER_KEY,
            &DebugAdapterConfig::new("py-adapter").with_args(["--stdio"]),
        )
        .expect("保存适配器设置");

    let runtime = cx.update(|cx| cx.new(DebugRuntime::new));
    cx.update(|cx| {
        runtime.update(cx, |runtime, cx| {
            runtime.open_project(Some(root.clone()), &project, cx);
            runtime.toggle_breakpoint(&source, 3, cx);
            runtime.toggle_breakpoint(&source, 7, cx);
            runtime.toggle_breakpoint(&source, 3, cx);
            assert!(runtime.set_breakpoint_options(
                &source,
                7,
                Some("x > 1"),
                Some("value={x}"),
                Some(">= 2"),
                cx
            ));
            assert!(runtime.set_exception_filters(vec!["raised".into(), "uncaught".into()], cx));
        });
    });
    cx.read(|cx| {
        let runtime = runtime.read(cx);
        assert_eq!(runtime.adapter().command, "py-adapter");
        assert_eq!(runtime.adapter().args, vec!["--stdio".to_string()]);
        assert_eq!(runtime.breakpoints().lines_for(&source), &[7]);
        assert!(!runtime.breakpoints().is_set(&source, 3));
        assert!(runtime.breakpoints().is_set(&source, 7));
    });

    let reopened_app = Application::new(config_dir)
        .open_folder(&root)
        .expect("重开工程");
    let runtime2 = cx.update(|cx| cx.new(DebugRuntime::new));
    cx.update(|cx| {
        runtime2.update(cx, |runtime, cx| {
            runtime.open_project(Some(root.clone()), &reopened_app, cx);
        });
    });
    cx.read(|cx| {
        let runtime = runtime2.read(cx);
        assert_eq!(runtime.breakpoints().lines_for(&source), vec![7]);
        assert_eq!(
            runtime.breakpoints().grouped(),
            vec![(source.clone(), vec![7])]
        );
        let details = runtime.breakpoints().breakpoints_for(&source);
        assert_eq!(details[0].condition.as_deref(), Some("x > 1"));
        assert_eq!(details[0].log_message.as_deref(), Some("value={x}"));
        assert_eq!(details[0].hit_condition.as_deref(), Some(">= 2"));
        assert_eq!(
            runtime.breakpoints().exception_filters(),
            vec!["raised".to_string(), "uncaught".to_string()]
        );
    });
    std::fs::remove_dir_all(&root).ok();
}

#[gpui_kit::test]
fn debug_panel_renders_status_frames_variables_and_output(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt as _;
    cx.update(crate::app::init);
    let debug = cx.update(|cx| crate::workspace_session::debug(cx).expect("调试运行时"));
    cx.update(|cx| {
        debug.update(cx, |runtime, cx| runtime.test_set_stopped(cx));
    });
    let window = crate::dock::test_harness::open_existing(cx, &[crate::plugin::PanelName("debug")]);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(("debug-status", 0usize)).is_some());
        assert!(window.try_find(("debug-frame", 0usize)).is_some());
        assert!(window.try_find(("debug-variable", 0usize)).is_some());
        assert!(window.try_find(("debug-output", 0usize)).is_some());
    })
    .expect("窗口更新");
}

#[gpui_kit::test]
fn stopping_a_missing_adapter_reports_failure_and_no_session(cx: &mut TestAppContext) {
    let root = temp_root("missing");
    let app = Application::new(root.join("config"));
    let project = app.open_folder(&root).expect("打开工程");
    project
        .settings()
        .save_json(
            DEBUG_ADAPTER_KEY,
            &DebugAdapterConfig::new("keyide-missing-debug-adapter"),
        )
        .expect("保存适配器");
    let runtime = cx.update(|cx| cx.new(DebugRuntime::new));
    cx.update(|cx| {
        runtime.update(cx, |runtime, cx| {
            runtime.open_project(Some(root.clone()), &project, cx)
        });
    });
    let config =
        RunConfiguration::new("debug", "调试 demo", "missing-program.exe").with_args(["arg1"]);
    let result = cx.update(|cx| runtime.update(cx, |runtime, cx| runtime.start_debug(&config, cx)));
    assert!(result.is_err());
    cx.read(|cx| {
        let runtime = runtime.read(cx);
        assert!(matches!(runtime.status(), DebugStatus::Failed { .. }));
        assert!(!runtime.active());
        assert!(
            runtime
                .output()
                .text()
                .contains("keyide-missing-debug-adapter")
        );
    });
    let attach = cx.update(|cx| {
        runtime.update(cx, |runtime, cx| {
            runtime.start_attach(DebugAttachConfig::process(42), cx)
        })
    });
    assert!(attach.is_err(), "缺失适配器时附加调试应失败");
    std::fs::remove_dir_all(&root).ok();
}

#[gpui_kit::test]
fn plugin_debug_adapters_are_visible_to_debug_runtime(cx: &mut TestAppContext) {
    use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};

    struct AdapterPlugin;

    impl Plugin for AdapterPlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("example.fake-debug-adapter", "Fake Debug Adapter", "0.1.0")
        }

        fn contribute(&self, host: &mut PluginHost<'_>) {
            keyide_platform::debugger::contribute_adapter(
                host,
                10,
                DebugAdapterDescriptor::new(
                    "fake-dap",
                    "Fake DAP",
                    DebugAdapterConfig::new("fake-adapter").with_args(["--dap"]),
                ),
            );
        }
    }

    let root = temp_root("adapters");
    let config_dir = root.join("config");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config_dir, &[&AdapterPlugin]).expect("初始化");
    });
    cx.run_until_parked();
    let project = cx.update(|cx| crate::kernel::project(cx).expect("工程").clone());
    let runtime = cx.update(|cx| cx.new(DebugRuntime::new));
    cx.update(|cx| {
        runtime.update(cx, |runtime, cx| {
            runtime.open_project(Some(root.clone()), &project, cx);
        });
    });
    cx.read(|cx| {
        let adapters = runtime.read(cx).adapters();
        assert!(adapters.iter().any(|adapter| adapter.id == "gdb"));
        assert!(adapters.iter().any(|adapter| adapter.id == "fake-dap"
            && adapter.config.command == "fake-adapter"));
    });
    std::fs::remove_dir_all(&root).ok();
}
