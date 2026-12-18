//! `RunRuntime` 测试：配置持久化、进程事件状态机、缺失配置降级与测试控制台复用。

use super::*;
use gpui_kit::{AppContext as _, TestAppContext};
use keyide_platform::Application;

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
            runtime.stop_requested = true;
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
    let root = temp_root("cleanup");
    let other = temp_root("cleanup-other");
    let marker = root.join("still-alive.txt");
    let app = Application::new(root.join("config"));
    let project = app.open_folder(&root).expect("打开工程");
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
            runtime.start_active(cx).expect("启动长命令");
            assert!(runtime.is_running());
            runtime.open_project(Some(other.clone()), &project, cx);
            assert_eq!(runtime.status(), &RunStatus::Idle);
        });
    });
    std::thread::sleep(std::time::Duration::from_millis(150));
    assert!(!marker.exists(), "切换工程后旧进程树不应继续执行并写入文件");
    std::fs::remove_dir_all(&root).ok();
    std::fs::remove_dir_all(&other).ok();
}
