//! 终端运行时测试（P6.4）：shell 命令封装、内建目录/清屏、忙态拒绝与进程事件状态机。

use super::*;
use gpui_kit::{AppContext as _, TestAppContext};
use keyide_platform::execution::OutputStream;

fn temp_root(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("keyide-terminal-{}-{tag}", std::process::id()));
    if root.exists() {
        std::fs::remove_dir_all(&root).ok();
    }
    std::fs::create_dir_all(root.join("sub")).expect("建目录");
    root
}

#[test]
fn shell_command_wraps_with_platform_shell_and_working_directory() {
    let cwd = PathBuf::from("work");
    let config = shell_command("echo hello", &cwd);
    assert_eq!(config.name, "终端");
    assert!(!config.program.is_empty());
    assert_eq!(config.working_directory.as_deref(), Some(cwd.as_path()));
    #[cfg(windows)]
    assert_eq!(config.args, ["/C", "echo hello"]);
    #[cfg(not(windows))]
    assert_eq!(config.args, ["-c", "echo hello"]);
    assert!(config.env.is_empty());
}

#[gpui_kit::test]
fn builtins_handle_cd_clear_and_empty_lines_without_spawning(cx: &mut TestAppContext) {
    let root = temp_root("builtins");
    let runtime = cx.update(|cx| cx.new(TerminalRuntime::new));
    cx.update(|cx| {
        runtime.update(cx, |runtime, cx| {
            runtime.open_global(root.clone(), cx);
            assert_eq!(runtime.status(), &TerminalStatus::Idle);
            assert_eq!(runtime.cwd(), Some(root.as_path()));
            assert!(
                runtime
                    .console()
                    .text()
                    .contains("行模式终端：输入命令回车执行")
            );

            runtime.console.clear();
            assert_eq!(runtime.submit("   ", cx), Ok(()));
            assert!(runtime.console().is_empty());

            assert_eq!(runtime.submit("cd sub", cx), Ok(()));
            assert_eq!(runtime.cwd(), Some(root.join("sub").as_path()));
            assert!(runtime.console().text().contains("> cd sub"));
            assert!(runtime.console().text().contains("当前目录："));

            assert_eq!(runtime.submit("cd ..", cx), Ok(()));
            assert_eq!(runtime.cwd(), Some(root.as_path()));

            assert_eq!(runtime.submit("cd", cx), Ok(()));
            assert_eq!(runtime.cwd(), Some(root.as_path()));

            let error = runtime
                .submit("cd missing-dir", cx)
                .expect_err("不存在的目录应失败");
            assert!(error.contains("目录不存在"), "{error}");
            assert_eq!(runtime.cwd(), Some(root.as_path()));
            assert!(runtime.console().text().contains("cd：目录不存在"));

            assert_eq!(runtime.submit("clear", cx), Ok(()));
            assert!(runtime.console().is_empty());
            assert_eq!(runtime.status(), &TerminalStatus::Idle);
        });
    });
    std::fs::remove_dir_all(&root).ok();
}

#[gpui_kit::test]
fn busy_terminal_rejects_new_commands_and_missing_cwd_fails_visibly(cx: &mut TestAppContext) {
    let root = temp_root("busy");
    let runtime = cx.update(|cx| cx.new(TerminalRuntime::new));
    cx.update(|cx| {
        runtime.update(cx, |runtime, cx| {
            runtime.open_global(root.clone(), cx);
            runtime.test_begin_command("sleeper", 42, cx);
            let error = runtime
                .submit("echo hi", cx)
                .expect_err("运行中应拒绝新命令");
            assert!(error.contains("仍在运行"), "{error}");
            assert!(matches!(
                runtime.status(),
                TerminalStatus::Running { command, pid: 42 } if command.as_str() == "sleeper"
            ));
            assert!(runtime.console().text().contains("终端命令仍在运行"));

            runtime.reset_directory(None, cx);
            let error = runtime
                .submit("echo hi", cx)
                .expect_err("没有工程目录应失败");
            assert!(error.contains("没有可用的工作目录"), "{error}");
            assert!(matches!(
                runtime.status(),
                TerminalStatus::Failed { message } if message.contains("没有可用的工作目录")
            ));
        });
    });
    std::fs::remove_dir_all(&root).ok();
}

#[gpui_kit::test]
fn process_events_update_console_and_exited_or_stopped_status(cx: &mut TestAppContext) {
    let root = temp_root("events");
    let runtime = cx.update(|cx| cx.new(TerminalRuntime::new));
    cx.update(|cx| {
        runtime.update(cx, |runtime, cx| {
            runtime.open_global(root.clone(), cx);
            runtime.console.clear();
            runtime.test_begin_command("demo", 7, cx);
            runtime.test_process_event(ProcessEvent::Stdout("hello".into()), cx);
            runtime.test_process_event(ProcessEvent::Stderr("warn".into()), cx);
            assert!(runtime.is_running());
            assert_eq!(runtime.console().len(), 3);
            assert_eq!(runtime.console().lines()[0].stream, OutputStream::System);
            assert_eq!(runtime.console().lines()[0].text, "> demo");
            assert_eq!(runtime.console().lines()[1].stream, OutputStream::Stdout);
            assert_eq!(runtime.console().lines()[1].text, "hello");
            assert_eq!(runtime.console().lines()[2].stream, OutputStream::Stderr);
            assert_eq!(runtime.console().lines()[2].text, "warn");

            runtime.test_process_event(
                ProcessEvent::Exited {
                    code: Some(0),
                    reason: ProcessExitReason::Exited,
                },
                cx,
            );
            assert_eq!(
                runtime.status(),
                &TerminalStatus::Exited {
                    command: "demo".into(),
                    code: Some(0),
                }
            );
            assert!(!runtime.is_running());
            assert!(runtime.console().text().contains("命令结束 · 退出码 0"));

            runtime.test_begin_command("long-task", 8, cx);
            runtime.stop(cx);
            assert!(runtime.console().text().contains("正在停止命令…"));
            runtime.test_process_event(
                ProcessEvent::Exited {
                    code: None,
                    reason: ProcessExitReason::Killed,
                },
                cx,
            );
            assert_eq!(
                runtime.status(),
                &TerminalStatus::Stopped {
                    command: "long-task".into(),
                }
            );
            assert!(runtime.console().text().contains("命令已停止"));
        });
    });

    let other = temp_root("reopen");
    cx.update(|cx| {
        runtime.update(cx, |runtime, cx| {
            runtime.open_global(other.clone(), cx);
            assert_eq!(runtime.status(), &TerminalStatus::Idle);
            assert_eq!(runtime.cwd(), Some(other.as_path()));
            assert_eq!(runtime.console().len(), 1);
        });
    });
    std::fs::remove_dir_all(&root).ok();
    std::fs::remove_dir_all(&other).ok();
}

#[gpui_kit::test]
fn switching_project_terminates_running_shell_tree(cx: &mut TestAppContext) {
    use crate::runtime::window_services::WindowService as _;
    use keyide_platform::application::Application;

    let root = temp_root("cleanup");
    let other = temp_root("cleanup-other");
    let settings = temp_root("cleanup-settings");
    let app = Application::new(&settings);
    let project = app.open_folder(&root).expect("打开工程");
    project.set_trusted(true).expect("信任工程");
    let restricted = app.open_folder(&other).expect("打开第二个工程");
    let marker = root.join("still-alive.txt");
    let runtime = cx.update(|cx| cx.new(TerminalRuntime::new));
    cx.update(|cx| {
        runtime.update(cx, |runtime, cx| {
            runtime.open_project(Some(root.clone()), &project, cx);
            runtime.console.clear();
            #[cfg(windows)]
            let command = "ping -n 30 127.0.0.1 > nul & echo alive > still-alive.txt";
            #[cfg(not(windows))]
            let command = "sleep 30; echo alive > still-alive.txt";
            runtime.submit(command, cx).expect("启动长命令");
            assert!(runtime.is_running());
            runtime.open_project(Some(other.clone()), &restricted, cx);
            assert_eq!(runtime.status(), &TerminalStatus::Idle);
            runtime.open_global(root.clone(), cx);
            let error = runtime
                .submit("cd sub", cx)
                .expect_err("受限工程终端不可用");
            assert_eq!(runtime.cwd(), Some(other.as_path()));
            assert!(runtime.console().text().contains(error.as_str()));
        });
    });
    std::thread::sleep(std::time::Duration::from_millis(150));
    assert!(
        !marker.exists(),
        "切换工程后旧 shell 进程树不应继续执行并写入文件"
    );
    std::fs::remove_dir_all(&root).ok();
    std::fs::remove_dir_all(&other).ok();
    std::fs::remove_dir_all(&settings).ok();
}
