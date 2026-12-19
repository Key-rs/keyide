//! 编辑器 gutter 断点标记测试（P6.3）：DebugRuntime 断点变化/活动标签切换驱动 GutterDecoration 集合同步。

use gpui_kit::component::dock::DockPlacement;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, TestAppContext};
use std::path::PathBuf;

fn temp_base(tag: &str) -> (PathBuf, PathBuf) {
    let base =
        std::env::temp_dir().join(format!("keyide-editor-marks-{}-{tag}", std::process::id()));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    let config = base.join("config");
    std::fs::create_dir_all(&root).expect("建工程目录");
    (root, config)
}

#[gpui_kit::test]
fn gutter_breakpoint_marks_follow_breakpoints_tabs_and_removal(cx: &mut TestAppContext) {
    let (root, config) = temp_base("sync");
    let first = root.join("demo.py");
    let second = root.join("other.py");
    let first_text = "line1\nline2\nline3\n";
    std::fs::write(&first, first_text).expect("写 first");
    std::fs::write(&second, "a\nb\n").expect("写 second");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("装配工程");
    });
    cx.run_until_parked();
    let session = cx.update(|cx| crate::workspace_session::editor(cx).expect("EditorSession"));
    let debug = cx.update(|cx| crate::workspace_session::debug(cx).expect("DebugRuntime"));
    let vfs = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .vfs()
            .clone()
    });
    // 断点在打开文件前已存在：打开文件触发活动标签变化后应自动同步标记。
    cx.update(|cx| {
        debug.update(cx, |debug, cx| {
            debug.toggle_breakpoint(&first, 2, cx);
        });
    });
    let window = crate::dock::test_harness::open_in_existing(
        cx,
        DockPlacement::Center,
        &[crate::plugin::PanelName("editor")],
    );
    cx.update_window(window, |_, window, cx| {
        session.update(cx, |session, cx| {
            session
                .open_file(&first, &vfs, window, cx)
                .expect("打开 first");
        });
        window.render_frame(cx);
    })
    .expect("打开 first 窗口");
    cx.run_until_parked();
    cx.read(|cx| {
        let session = session.read(cx);
        assert_eq!(
            session.breakpoint_mark_ranges(&first, cx),
            vec![6..11],
            "第二行 line2 的字节范围应有断点标记"
        );
    });

    // 打开无断点的第二个文件：活动标签切换后第二个文件无标记，第一个文件标记保留。
    cx.update_window(window, |_, window, cx| {
        session.update(cx, |session, cx| {
            session
                .open_file(&second, &vfs, window, cx)
                .expect("打开 second");
        });
        window.render_frame(cx);
    })
    .expect("打开 second 窗口");
    cx.run_until_parked();
    cx.read(|cx| {
        let session = session.read(cx);
        assert!(session.breakpoint_mark_ranges(&second, cx).is_empty());
        assert_eq!(session.breakpoint_mark_ranges(&first, cx), vec![6..11]);
    });

    // 移除断点：DebugRuntime 通知驱动标记清空。
    cx.update(|cx| {
        debug.update(cx, |debug, cx| {
            debug.remove_breakpoint(&first, 2, cx);
        });
    });
    cx.run_until_parked();
    cx.read(|cx| {
        assert!(
            session
                .read(cx)
                .breakpoint_mark_ranges(&first, cx)
                .is_empty(),
            "移除断点后 gutter 标记应清空"
        );
    });

    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}
