use crate::dock::test_harness::open;
use crate::plugin::PanelName;
use gpui_kit::base::input::FoldRange;
use gpui_kit::component::WindowExt as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, Background, Focusable as _, TestAppContext, px};
use keyide_platform::language::{Diagnostic, DiagnosticSeverity, LineColumn, TextRange};
use keyide_ui::api::panels::editor::{
    INSPECTION_ERROR_ID, INSPECTION_HINT_ID, INSPECTION_INFO_ID, INSPECTION_MARK_ID,
    INSPECTION_NEXT_ID, INSPECTION_PREV_ID, INSPECTION_SUMMARY_ID, INSPECTION_WARNING_ID,
};
use std::path::PathBuf;

fn temp_root(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "keyide-editor-inspection-{}-{tag}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).expect("建测试目录");
    root
}

fn diagnostic(
    severity: DiagnosticSeverity,
    line: u32,
    start: u32,
    end: u32,
    message: &str,
) -> Diagnostic {
    Diagnostic {
        severity,
        range: TextRange::new(LineColumn::new(line, start), LineColumn::new(line, end)),
        message: message.into(),
        source: Some("test-lsp".into()),
        code: None,
    }
}

#[gpui_kit::test]
fn inspection_counts_merged_diagnostics_and_navigates_the_active_file(cx: &mut TestAppContext) {
    use DiagnosticSeverity::{Error, Hint, Information, Warning};

    let root = temp_root("counts");
    let first = root.join("first.txt");
    let second = root.join("second.txt");
    let text = "zero\n😀problem\nwarning\ninfo\nhint\nend\n";
    std::fs::write(&first, text).expect("写测试文件");
    std::fs::write(&second, "other\n").expect("写第二个文件");
    let handle = open(cx, &[PanelName("editor")]);
    cx.update_window(handle, |_, window, cx| {
        let session = crate::workspace_session::editor(cx).expect("编辑器会话");
        let vfs = crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .vfs()
            .clone();
        session.update(cx, |session, cx| {
            session
                .open_file(&first, &vfs, window, cx)
                .expect("打开第一个文件");
            session
                .open_file(&second, &vfs, window, cx)
                .expect("打开第二个文件");
            let error = diagnostic(Error, 1, 2, 9, "first error");
            session.apply_diagnostics(
                &first,
                &[
                    diagnostic(Information, 3, 0, 4, "info"),
                    error.clone(),
                    diagnostic(Hint, 4, 0, 4, "hint"),
                    diagnostic(Warning, 2, 0, 7, "warning"),
                    error,
                ],
                cx,
            );
            session.apply_diagnostics(&second, &[diagnostic(Hint, 0, 0, 5, "second hint")], cx);
        });
        window.render_frame(cx);
        assert_eq!(window.find(INSPECTION_HINT_ID).label(), Some("1 提示"));
        assert!(window.try_find(INSPECTION_ERROR_ID).is_none());
        assert_eq!(
            window.find((INSPECTION_MARK_ID, 0usize)).label(),
            Some("second hint")
        );

        window.click(("editor-tab-chip", 0usize), cx);
        window.render_frame(cx);
        for (id, label) in [
            (INSPECTION_ERROR_ID, "1 错误"),
            (INSPECTION_WARNING_ID, "1 警告"),
            (INSPECTION_INFO_ID, "1 信息"),
            (INSPECTION_HINT_ID, "1 提示"),
        ] {
            assert_eq!(window.find(id).label(), Some(label));
        }
        let error_mark = window.find((INSPECTION_MARK_ID, 0usize)).bounds().center();
        let error_color = keyide_ui::api::design::current_settings(cx).unwrap().error;
        assert!(
            window.painted_quads().into_iter().any(|quad| {
                quad.background == Background::from(error_color)
                    && quad
                        .bounds
                        .map(|value| px(value.0 / window.scale_factor()))
                        .contains(&error_mark)
            }),
            "错误刻度应以主题的可见错误色绘制"
        );
        let editor = session
            .read(cx)
            .active_tab()
            .expect("活动标签")
            .editor()
            .clone();
        let selected = |cx: &gpui_kit::App, word: &str| {
            let start = text.find(word).expect("诊断目标在源文件中");
            assert_eq!(editor.read(cx).selected_range(), start..start + word.len());
        };

        window.click(INSPECTION_NEXT_ID, cx);
        selected(cx, "problem");
        window.render_frame(cx);
        window.click(INSPECTION_PREV_ID, cx);
        selected(cx, "hint");
        window.render_frame(cx);
        assert_eq!(
            window.find((INSPECTION_MARK_ID, 1usize)).label(),
            Some("warning")
        );
        window.click((INSPECTION_MARK_ID, 1usize), cx);
        selected(cx, "warning");
        assert!(editor.read(cx).focus_handle(cx).is_focused(window));

        session.update(cx, |session, cx| session.apply_diagnostics(&first, &[], cx));
        window.render_frame(cx);
        assert!(window.try_find(INSPECTION_SUMMARY_ID).is_some());
        assert_eq!(
            window.find("editor-inspection-clean").label(),
            Some("未报告问题")
        );
        assert!(window.try_find(INSPECTION_NEXT_ID).is_none());
        assert!(window.try_find(INSPECTION_ERROR_ID).is_none());
        assert!(window.try_find((INSPECTION_MARK_ID, 0usize)).is_none());
        assert!(window.try_find((INSPECTION_MARK_ID, 1usize)).is_none());
    })
    .unwrap();
    std::fs::remove_dir_all(root).ok();
}

#[gpui_kit::test]
fn inspection_rail_projects_wrapped_and_folded_rows_and_reveals_the_target(
    cx: &mut TestAppContext,
) {
    use DiagnosticSeverity::{Error, Hint, Warning};

    let root = temp_root("projection");
    let file = root.join("projection.txt");
    let long = "m".repeat(600);
    let mut text = format!("header\n{long}\n");
    for line in 2..35 {
        text.push_str(&format!("line {line}\n"));
    }
    std::fs::write(&file, &text).expect("写测试文件");
    let handle = open(cx, &[PanelName("editor")]);
    cx.update_window(handle, |_, window, cx| {
        let session = crate::workspace_session::editor(cx).expect("编辑器会话");
        let vfs = crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .vfs()
            .clone();
        session.update(cx, |session, cx| {
            session
                .open_file(&file, &vfs, window, cx)
                .expect("打开文件");
            session.apply_diagnostics(
                &file,
                &[
                    diagnostic(Error, 1, 0, 1, "line start"),
                    diagnostic(Warning, 1, 550, 551, "wrapped column"),
                    diagnostic(Hint, 10, 0, 4, "fold header"),
                    diagnostic(Error, 12, 0, 7, "folded issue"),
                ],
                cx,
            );
        });
        let editor = session
            .read(cx)
            .active_tab()
            .expect("活动标签")
            .editor()
            .clone();
        editor.update(cx, |state, cx| state.set_soft_wrap(false, window, cx));
        window.render_frame(cx);
        assert!(window.try_find((INSPECTION_MARK_ID, 1usize)).is_none());
        editor.update(cx, |state, cx| state.set_soft_wrap(true, window, cx));
        window.render_frame(cx);
        let top = window.find((INSPECTION_MARK_ID, 0usize)).bounds().top();
        let wrapped = window.find((INSPECTION_MARK_ID, 1usize)).bounds().top();
        assert!(wrapped > top, "同一源文件行的目标应随软换行落在各自显示行");

        editor.update(cx, |state, cx| {
            state.set_folding(true, window, cx);
            state.apply_highlighter_fold_candidates(vec![FoldRange::new(10, 15)], cx);
            assert!(state.set_folded(10, true, cx));
        });
        window.render_frame(cx);
        assert!(window.try_find((INSPECTION_MARK_ID, 2usize)).is_none());
        let mark = (INSPECTION_MARK_ID, 3usize);
        assert_eq!(window.find(mark).label(), Some("folded issue\nfold header"));
        window.click(mark, cx);
        let expected = text.find("line 12").unwrap();
        let state = editor.read(cx);
        assert_eq!(state.selected_range(), expected..expected + "line 12".len());
        assert!(!state.display_map().is_folded_at(10));
        window.render_frame(cx);
        let before = window.find(mark).bounds().top();
        editor.update(cx, |state, cx| {
            state.replace_all(format!("{text}{}", "extra\n".repeat(70)), window, cx);
        });
        window.render_frame(cx);
        let after = window.find(mark).bounds().top();
        assert!(
            after < before,
            "文档增长应重算轨道比例，不应沿用旧的滚动范围"
        );
    })
    .unwrap();
    std::fs::remove_dir_all(root).ok();
}
