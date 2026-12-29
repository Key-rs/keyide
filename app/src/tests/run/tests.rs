//! `RunRuntime` 测试：配置持久化、进程事件状态机、缺失配置降级与测试控制台复用。

use super::*;
use gpui_kit::{AppContext as _, TestAppContext};
use keyide_platform::Application;
use keyide_platform::execution::{
    BeforeRunTask, ConsoleLine, OutputStream, ProcessEvent, ProcessExitReason, RunConfiguration,
    RunConfigurationList, RunContext, RunError, contribute_before_run_task,
};
use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
use keyide_platform::tasks::CancelToken;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

fn temp_root(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("keyide-run-{}-{tag}", std::process::id()));
    if root.exists() {
        std::fs::remove_dir_all(&root).ok();
    }
    std::fs::create_dir_all(&root).expect("建测试目录");
    root
}

#[gpui_kit::test]
fn configurations_persist_per_project_and_survive_reopen(cx: &mut TestAppContext) {
    let root = temp_root("persist");
    let config_dir = root.join("config");
    let app = Application::new(config_dir.clone());
    let project = app.open_folder(&root).expect("打开文件夹");
    let runtime = cx.update(|cx| cx.new(RunRuntime::new));
    cx.update(|cx| {
        runtime.update(cx, |runtime, cx| {
            runtime.open_project(Some(root.clone()), &project, cx);
        });
    });
    let list = RunConfigurationList {
        configurations: vec![
            RunConfiguration::new("run", "运行 demo", "python")
                .with_args(["-u", "main.py"])
                .with_working_directory("work"),
        ],
        active: Some("run".into()),
    };
    cx.update(|cx| {
        runtime.update(cx, |runtime, cx| {
            runtime
                .save_configurations(&project, list.clone(), cx)
                .expect("保存配置");
        });
    });
    cx.read(|cx| {
        let runtime = runtime.read(cx);
        assert_eq!(runtime.configurations(), &list);
        assert_eq!(runtime.active_configuration().unwrap().name, "运行 demo");
    });

    let reopened = Application::new(config_dir.clone())
        .open_folder(&root)
        .expect("重开工程");
    let runtime2 = cx.update(|cx| cx.new(RunRuntime::new));
    cx.update(|cx| {
        runtime2.update(cx, |runtime, cx| {
            runtime.open_project(Some(root.clone()), &reopened, cx);
        });
    });
    cx.read(|cx| assert_eq!(runtime2.read(cx).configurations(), &list));
    std::fs::remove_dir_all(&root).ok();
}

#[gpui_kit::test]
fn process_events_update_console_status_and_stop_state(cx: &mut TestAppContext) {
    let runtime = cx.update(|cx| cx.new(RunRuntime::new));
    cx.update(|cx| {
        runtime.update(cx, |runtime, cx| {
            runtime.test_begin_run("demo", 42, cx);
            runtime.test_process_event(ProcessEvent::Stdout("hello".into()), cx);
            runtime.test_process_event(ProcessEvent::Stderr("warn".into()), cx);
            assert!(runtime.is_running());
        });
    });
    cx.read(|cx| {
        let runtime = runtime.read(cx);
        assert_eq!(
            runtime.status(),
            &RunStatus::Running {
                config_name: "demo".into(),
                pid: 42
            }
        );
        assert_eq!(runtime.console().len(), 3);
        assert_eq!(runtime.console().lines()[1].text, "hello");
        assert_eq!(runtime.console().lines()[2].text, "warn");
    });

    cx.update(|cx| {
        runtime.update(cx, |runtime, cx| {
            runtime.test_process_event(
                ProcessEvent::Exited {
                    code: Some(0),
                    reason: ProcessExitReason::Exited,
                },
                cx,
            );
        });
    });
    cx.read(|cx| {
        let runtime = runtime.read(cx);
        assert_eq!(
            runtime.status(),
            &RunStatus::Exited {
                config_name: "demo".into(),
                code: Some(0)
            }
        );
        assert!(runtime.console().text().contains("退出码 0"));
    });

    // 停止请求后收到退出事件 -> Stopped。
    cx.update(|cx| {
        runtime.update(cx, |runtime, cx| {
            runtime.test_begin_run("demo", 43, cx);
            runtime.set_stop_requested_for_test(true);
            runtime.test_process_event(
                ProcessEvent::Exited {
                    code: None,
                    reason: ProcessExitReason::Killed,
                },
                cx,
            );
        });
    });
    cx.read(|cx| {
        assert_eq!(
            runtime.read(cx).status(),
            &RunStatus::Stopped {
                config_name: "demo".into()
            }
        );
    });
}

#[gpui_kit::test]
fn missing_configuration_reports_visible_failure(cx: &mut TestAppContext) {
    let runtime = cx.update(|cx| cx.new(RunRuntime::new));
    let result = cx.update(|cx| runtime.update(cx, |runtime, cx| runtime.start_active(cx)));
    assert_eq!(result, Err("当前工程没有运行配置".into()));
    cx.read(|cx| {
        let runtime = runtime.read(cx);
        assert!(matches!(runtime.status(), RunStatus::Failed { .. }));
        assert!(runtime.console().text().contains("没有运行配置"));
    });
}

#[gpui_kit::test]
fn switching_project_terminates_running_process_tree(cx: &mut TestAppContext) {
    let fixture = keyide_platform::test_support::TempProject::new("run-cleanup");
    let root = fixture.root().to_path_buf();
    let other = fixture.base_dir().join("other");
    std::fs::create_dir(&other).unwrap();
    let marker = root.join("still-alive.txt");
    let app = Application::new(fixture.config_dir());
    let project = app.open_folder(&root).expect("打开工程");
    let other_project = app.open_folder(&other).expect("打开另一工程");
    let runtime = cx.update(|cx| cx.new(RunRuntime::new));
    #[cfg(windows)]
    let config = RunConfiguration::new("long", "长命令", "cmd")
        .with_args([
            "/C",
            "ping -n 30 127.0.0.1 > nul & echo alive > still-alive.txt",
        ])
        .with_working_directory(root.clone());
    #[cfg(not(windows))]
    let config = RunConfiguration::new("long", "长命令", "sh")
        .with_args(["-c", "sleep 30; echo alive > still-alive.txt"])
        .with_working_directory(root.clone());
    cx.update(|cx| {
        runtime.update(cx, |runtime, cx| {
            runtime.open_project(Some(root.clone()), &project, cx);
            runtime
                .save_configurations(
                    &project,
                    RunConfigurationList {
                        configurations: vec![config],
                        active: Some("long".into()),
                    },
                    cx,
                )
                .expect("保存长命令配置");
            assert!(runtime.start_active(cx).is_err());
            assert!(!runtime.is_running());
            project.set_trusted(true).unwrap();
            runtime.start_active(cx).expect("启动长命令");
            assert!(runtime.is_running());
            runtime.open_project(Some(other.clone()), &other_project, cx);
            assert_eq!(runtime.status(), &RunStatus::Idle);
        });
    });
    std::thread::sleep(std::time::Duration::from_millis(150));
    assert!(!marker.exists(), "切换工程后旧进程树不应继续执行并写入文件");
}

struct RecordingBeforeRun {
    seen: Arc<Mutex<Option<RunContext>>>,
}

impl BeforeRunTask for RecordingBeforeRun {
    fn id(&self) -> &'static str {
        "test.record-before-run"
    }

    fn run(
        &self,
        context: &RunContext,
        cancel: &CancelToken,
        output: &mut Vec<ConsoleLine>,
    ) -> Result<(), RunError> {
        if cancel.is_cancelled() {
            return Err(RunError::Cancelled);
        }
        *self.seen.lock().unwrap() = Some(context.clone());
        output.push(ConsoleLine {
            stream: OutputStream::System,
            text: "before-run-ok".into(),
        });
        Ok(())
    }
}

struct RecordingBeforeRunPlugin {
    seen: Arc<Mutex<Option<RunContext>>>,
}

impl Plugin for RecordingBeforeRunPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("example.record-before-run", "Record Before Run", "0.1.0")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        contribute_before_run_task(
            host,
            0,
            Arc::new(RecordingBeforeRun {
                seen: self.seen.clone(),
            }),
        );
    }
}

#[gpui_kit::test]
fn before_run_tasks_and_macros_are_applied_before_process_launch(cx: &mut TestAppContext) {
    let fixture = keyide_platform::test_support::TempProject::new("run-framework");
    let root = fixture.root().to_path_buf();
    let config_dir = fixture.config_dir().to_path_buf();
    let seen = Arc::new(Mutex::new(None));
    let plugin = RecordingBeforeRunPlugin { seen: seen.clone() };
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config_dir, &[&plugin]).expect("初始化工程");
    });
    cx.run_until_parked();

    let project = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone()
    });
    let manager = project.run_manager();
    let templates = manager.templates();
    assert!(
        templates.iter().any(|template| template.id == "program"),
        "RunManager 应提供内置程序模板: {templates:?}"
    );
    let created = manager
        .create_from_template("program")
        .expect("按模板创建配置");
    assert_eq!(created.id, "run");
    assert_eq!(
        manager.configurations().active.as_deref(),
        Some("run"),
        "首个模板配置自动成为活动配置"
    );

    #[cfg(windows)]
    let (program, args) = ("cmd", vec!["/C", "echo macro-ok"]);
    #[cfg(not(windows))]
    let (program, args) = ("sh", vec!["-c", "echo macro-ok"]);
    let config = RunConfiguration::new("run", "宏配置", program)
        .with_args(args)
        .with_working_directory("$PROJECT_DIR$")
        .with_env([("RUN_MACRO", "$PROJECT_NAME$")]);

    let runtime = cx.update(|cx| crate::workspace_session::run(cx).expect("运行运行时"));
    cx.update(|cx| {
        runtime.update(cx, |runtime, cx| {
            runtime.open_project(Some(root.clone()), &project, cx);
            runtime
                .save_configurations(
                    &project,
                    RunConfigurationList {
                        configurations: vec![config],
                        active: Some("run".into()),
                    },
                    cx,
                )
                .expect("保存运行配置");
            runtime.start_active(cx).expect("启动运行");
        });
    });
    cx.run_until_parked();

    let context = seen.lock().unwrap().clone().expect("前置任务应执行");
    assert_eq!(
        context.configuration.working_directory,
        Some(root.clone()),
        "工作目录宏应展开为工程根"
    );
    assert_eq!(
        context.configuration.env,
        vec![(
            "RUN_MACRO".to_string(),
            root.file_name().unwrap().to_string_lossy().into_owned()
        )]
    );
    cx.read(|cx| {
        let runtime = runtime.read(cx);
        let text = runtime.console().text();
        assert!(
            text.contains("before-run-ok"),
            "前置任务输出应进入控制台: {text}"
        );
        assert!(text.contains("macro-ok"), "进程输出应进入控制台: {text}");
        assert!(
            matches!(runtime.status(), RunStatus::Exited { code: Some(0), .. }),
            "进程应正常退出: {:?}",
            runtime.status()
        );
    });
}
