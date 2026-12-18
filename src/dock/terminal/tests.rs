//! 终端面板测试（P6.4）：就绪/运行/停止状态渲染、停止按钮与输入回车驱动内建 cd。

use gpui_kit::component::dock::DockPlacement;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, TestAppContext};
use keyide_platform::execution::ProcessEvent;
use std::path::PathBuf;

fn temp_base(tag: &str) -> (PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!(
        "keyide-terminal-panel-{}-{tag}",
        std::process::id()
    ));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    let config = base.join("config");
    std::fs::create_dir_all(root.join("sub")).expect("建工程目录");
    (root, config)
}

#[gpui_kit::test]
fn terminal_panel_renders_events_and_stop_button(cx: &mut TestAppContext) {
    let (root, config) = temp_base("events");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("装配工程");
    });
    cx.run_until_parked();
    let runtime = cx.update(|cx| crate::workspace_session::terminal(cx).expect("TerminalRuntime"));
    let window = crate::dock::test_harness::open_in_existing(
        cx,
        DockPlacement::Bottom,
        &[crate::plugin::PanelName("terminal")],
    );
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .find("terminal-status")
                .label()
                .unwrap_or("")
                .contains("终端就绪"),
            "初始应显示终端就绪"
        );
        assert!(
            window
                .find(("terminal-line", 0usize))
                .label()
                .unwrap_or("")
                .contains("行模式终端"),
            "控制台应显示行模式说明"
        );
        assert!(window.try_find("terminal-input-row").is_some());
        assert!(window.try_find("terminal-stop").is_none());

        runtime.update(cx, |runtime, cx| {
            runtime.test_begin_command("echo hi", 77, cx);
        });
        window.render_frame(cx);
        let status = window
            .find("terminal-status")
            .label()
            .unwrap_or("")
            .to_string();
        assert!(status.contains("正在运行 echo hi（PID 77）"), "{status}");
        assert!(window.try_find("terminal-stop").is_some());
        window.click("terminal-stop", cx);
        window.render_frame(cx);
        window.render_frame(cx);
        assert!(
            runtime.read(cx).console().text().contains("正在停止命令…"),
            "点击停止应写控制台"
        );

        runtime.update(cx, |runtime, cx| {
            runtime.test_process_event(
                ProcessEvent::Exited {
                    code: None,
                    reason: keyide_platform::execution::ProcessExitReason::Killed,
                },
                cx,
            );
        });
        window.render_frame(cx);
        let status = window
            .find("terminal-status")
            .label()
            .unwrap_or("")
            .to_string();
        assert!(status.contains("echo hi 已停止"), "{status}");
        assert!(window.try_find("terminal-stop").is_none());
    })
    .expect("终端面板事件渲染");
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}

#[gpui_kit::test]
fn pressing_enter_runs_builtin_cd_and_clears_the_input(cx: &mut TestAppContext) {
    let (root, config) = temp_base("input");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("装配工程");
    });
    cx.run_until_parked();
    let runtime = cx.update(|cx| crate::workspace_session::terminal(cx).expect("TerminalRuntime"));
    let window = crate::dock::test_harness::open_in_existing(
        cx,
        DockPlacement::Bottom,
        &[crate::plugin::PanelName("terminal")],
    );
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.click("terminal-input-row", cx);
        window.render_frame(cx);
        window.input("cd sub", cx);
        window.press("enter", cx);
    })
    .expect("在终端输入 cd sub");
    cx.read(|cx| {
        let runtime = runtime.read(cx);
        assert_eq!(runtime.cwd(), Some(root.join("sub").as_path()));
        assert!(runtime.console().text().contains("> cd sub"));
        assert!(runtime.console().text().contains("当前目录："));
    });

    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.input("cd ..", cx);
        window.press("enter", cx);
    })
    .expect("再次输入 cd ..");
    cx.read(|cx| {
        let runtime = runtime.read(cx);
        assert_eq!(runtime.cwd(), Some(root.as_path()));
        assert!(runtime.console().text().contains("> cd .."));
    });
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}
