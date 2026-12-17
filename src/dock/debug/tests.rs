//! Debug 面板断点交互测试（P6.3）：点击断点行跳转源码、行内移除按钮持久化清除。

use gpui_kit::component::dock::DockPlacement;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, TestAppContext};
use std::path::PathBuf;

fn temp_base(tag: &str) -> (PathBuf, PathBuf) {
    let base =
        std::env::temp_dir().join(format!("keyide-debug-panel-{}-{tag}", std::process::id()));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    let config = base.join("config");
    std::fs::create_dir_all(&root).expect("建工程目录");
    (root, config)
}

#[gpui_kit::test]
fn breakpoint_row_jumps_to_source_and_remove_button_clears_it(cx: &mut TestAppContext) {
    let (root, config) = temp_base("interact");
    let source = root.join("main.py");
    std::fs::write(&source, "def main():\n    x = 1\n    return x\n").expect("写源文件");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("装配工程");
    });
    cx.run_until_parked();
    let debug = cx.update(|cx| crate::workspace_session::debug(cx).expect("DebugRuntime"));
    cx.update(|cx| {
        debug.update(cx, |debug, cx| {
            debug.toggle_breakpoint(&source, 2, cx);
        });
    });
    let window = crate::dock::test_harness::open_in_existing(
        cx,
        DockPlacement::Center,
        &[crate::plugin::PanelName("debug")],
    );
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find(("debug-breakpoint", 0usize)).is_some(),
            "断点行应渲染"
        );
        assert!(
            window
                .try_find(("debug-breakpoint-remove", 0usize))
                .is_some(),
            "断点行应带移除按钮"
        );
        window.click(("debug-breakpoint", 0usize), cx);
        window.render_frame(cx);
    })
    .expect("点击断点行");
    cx.read(|cx| {
        let editor = crate::workspace_session::editor(cx).expect("EditorSession");
        let editor = editor.read(cx);
        assert_eq!(editor.tabs().len(), 1, "点击断点行应打开对应文件");
        assert_eq!(editor.tabs()[0].name(), "main.py");
        assert_eq!(
            editor.active_cursor_location(cx).map(|(_, line)| line),
            Some(2),
            "光标应落在断点行"
        );
    });

    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.click(("debug-breakpoint-remove", 0usize), cx);
        window.render_frame(cx);
        assert!(
            window.try_find(("debug-breakpoint", 0usize)).is_none(),
            "移除后断点行应消失"
        );
    })
    .expect("点击移除断点");
    cx.read(|cx| {
        assert!(debug.read(cx).breakpoints().grouped().is_empty());
    });

    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}
