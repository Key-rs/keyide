use super::*;
use crate::dock::test_harness::open;
use crate::plugin::PanelName;
use gpui_kit::px;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AppContext as _, Rgba, TestAppContext};
use keyide_platform::language::LanguageService;
use keyide_ui::panels::editor::EMPTY_HINT_LINES;
use std::sync::Arc;

fn temp_file(tag: &str, name: &str, text: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let root =
        std::env::temp_dir().join(format!("keyide-editor-panel-{}-{tag}", std::process::id()));
    if root.exists() {
        std::fs::remove_dir_all(&root).ok();
    }
    std::fs::create_dir_all(&root).expect("建测试目录");
    let file = root.join(name);
    std::fs::write(&file, text).expect("写测试文件");
    (root, file)
}

#[gpui_kit::test]
fn the_editor_panel_takes_the_token_strip_band(cx: &mut TestAppContext) {
    let handle = open(cx, &[PanelName("editor")]);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let want = f32::from(crate::theme::editor(cx).tab_strip_height);
        let band = f32::from(window.find(STRIP_ID).bounds().size.height);
        assert_eq!(band, want, "标签条带高该读令牌，而不是复用面板头那档");
        assert!(
            window.try_find(crate::dock::skin::HEADER_ID).is_none(),
            "编辑区还挂着皮肤层的面板头带"
        );
        assert!(
            window.find(CONTENT_ID).bounds().size.height > px(0.),
            "没有标签时内容区仍占满剩余空间"
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_empty_editor_shows_the_six_centered_shortcut_hints(cx: &mut TestAppContext) {
    let handle = open(cx, &[PanelName("editor")]);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let content = window.find(CONTENT_ID).bounds();
        let hint = window.find(EMPTY_HINT_ID).bounds();
        let tokens = crate::theme::editor(cx).clone();
        assert_eq!(f32::from(hint.size.width), f32::from(content.size.width));
        let mut first_x: Option<f32> = None;
        let mut first_y: Option<f32> = None;
        for index in 0..EMPTY_HINT_LINES.len() {
            let line = window.find(("editor-empty-hint-line", index)).bounds();
            assert_eq!(
                f32::from(line.size.height),
                f32::from(tokens.empty_hint_line_pitch)
            );
            if let (Some(x), Some(y)) = (first_x, first_y) {
                assert_eq!(f32::from(line.origin.x), x, "提示行左边应对齐");
                let want_y = y + f32::from(tokens.empty_hint_line_pitch) * index as f32;
                assert!(
                    (f32::from(line.origin.y) - want_y).abs() <= 0.5,
                    "第 {index} 行行距应为 {}",
                    f32::from(tokens.empty_hint_line_pitch)
                );
            } else {
                first_x = Some(f32::from(line.origin.x));
                first_y = Some(f32::from(line.origin.y));
            }
        }
        assert!(
            window.try_find(EMPTY_HINT_ID).is_some(),
            "没有标签时显示空编辑区提示"
        );
    })
    .unwrap();

    let (root, file) = temp_file("empty-hint-hidden", "main.rs", "fn main() {}\n");
    cx.update_window(handle, |_, window, cx| {
        let session = crate::workspace_session::editor(cx).expect("会话");
        let vfs = crate::workspace_runtime::active_project(cx)
            .expect("项目")
            .vfs()
            .clone();
        session.update(cx, |session, cx| {
            session
                .open_file(&file, &vfs, window, cx)
                .expect("打开文件");
        });
        window.render_frame(cx);
        assert!(
            window.try_find(EMPTY_HINT_ID).is_none(),
            "打开文件后应隐藏空编辑区提示"
        );
    })
    .unwrap();
    std::fs::remove_dir_all(root).ok();
}

#[gpui_kit::test]
fn a_single_tab_lands_on_the_measured_chip_geometry(cx: &mut TestAppContext) {
    let (root, file) = temp_file("single-chip", "main.rs", "fn main() {}\n");
    let handle = open(cx, &[PanelName("editor")]);
    cx.update_window(handle, |_, window, cx| {
        let session = crate::workspace_session::editor(cx).expect("WorkspaceSession 应已装配");
        let project = crate::workspace_runtime::active_project(cx).expect("内核应已装配");
        let vfs = project.vfs().clone();
        session.update(cx, |session, cx| {
            session
                .open_file(&file, &vfs, window, cx)
                .expect("打开文件");
        });
        window.render_frame(cx);
        let tokens = crate::theme::editor(cx).clone();
        let band = window.find(STRIP_ID).bounds();
        let chip = window.find(("editor-tab-chip", 0usize)).bounds();
        let action = window.find(("editor-tab-action", 0usize)).bounds();
        assert_eq!(f32::from(chip.size.height), f32::from(tokens.chip_height));
        assert_eq!(
            f32::from(chip.origin.x - band.origin.x),
            f32::from(tokens.chip_left)
        );
        assert_eq!(
            f32::from(chip.origin.y - band.origin.y),
            f32::from(tokens.chip_margin)
        );
        assert_eq!(
            f32::from(action.size.width),
            f32::from(tokens.tab_action_size)
        );
        // 动态宽：至少容纳图标/间距/动作位，不沿用旧的固定 94。
        let min_width = f32::from(tokens.chip_icon_offset)
            + f32::from(tokens.chip_icon_size)
            + f32::from(tokens.tab_action_gap) * 2.0
            + f32::from(tokens.tab_action_size)
            + f32::from(tokens.tab_action_trailing);
        assert!(f32::from(chip.size.width) > min_width);
    })
    .unwrap();
    std::fs::remove_dir_all(root).ok();
}

#[gpui_kit::test]
fn multiple_tabs_sit_side_by_side_with_the_token_gap(cx: &mut TestAppContext) {
    let (root, a) = temp_file("multi-chip", "a.txt", "alpha\n");
    let b = root.join("b.md");
    std::fs::write(&b, "# beta\n").expect("写 b");
    let handle = open(cx, &[PanelName("editor")]);
    cx.update_window(handle, |_, window, cx| {
        let session = crate::workspace_session::editor(cx).expect("会话");
        let vfs = crate::workspace_runtime::active_project(cx)
            .expect("项目")
            .vfs()
            .clone();
        session.update(cx, |session, cx| {
            session.open_file(&a, &vfs, window, cx).expect("打开 a");
            session.open_file(&b, &vfs, window, cx).expect("打开 b");
        });
        window.render_frame(cx);
        let tokens = crate::theme::editor(cx).clone();
        let first = window.find(("editor-tab-chip", 0usize)).bounds();
        let second = window.find(("editor-tab-chip", 1usize)).bounds();
        let gap = second.origin.x - first.origin.x - first.size.width;
        assert!((f32::from(gap) - f32::from(tokens.tab_gap)).abs() <= 0.5);
        assert_eq!(first.origin.y, second.origin.y);
    })
    .unwrap();
    std::fs::remove_dir_all(root).ok();
}

#[gpui_kit::test]
fn the_gutter_separator_marks_the_token_column(cx: &mut TestAppContext) {
    let (root, file) = temp_file("separator", "demo.txt", "hello\nworld\n");
    let handle = open(cx, &[PanelName("editor")]);
    cx.update_window(handle, |_, window, cx| {
        let session = crate::workspace_session::editor(cx).expect("会话");
        let vfs = crate::workspace_runtime::active_project(cx)
            .expect("项目")
            .vfs()
            .clone();
        session.update(cx, |session, cx| {
            session
                .open_file(&file, &vfs, window, cx)
                .expect("打开文件");
        });
        window.render_frame(cx);
        let want = f32::from(crate::theme::editor(cx).gutter_width);
        let content = window.find(CONTENT_ID).bounds();
        let line = window.find(SEPARATOR_ID).bounds();
        assert_eq!(f32::from(line.origin.x - content.origin.x), want);
        assert_eq!(f32::from(line.size.width), 1.0);
        assert_eq!(f32::from(line.size.height), f32::from(content.size.height));
    })
    .unwrap();
    std::fs::remove_dir_all(root).ok();
}

#[gpui_kit::test]
fn the_editor_line_pitch_comes_from_the_token(cx: &mut TestAppContext) {
    let (root, file) = temp_file("pitch", "demo.txt", "one\ntwo\n");
    let handle = open(cx, &[PanelName("editor")]);
    cx.update_window(handle, |_, window, cx| {
        let session = crate::workspace_session::editor(cx).expect("会话");
        let vfs = crate::workspace_runtime::active_project(cx)
            .expect("项目")
            .vfs()
            .clone();
        session.update(cx, |session, cx| {
            session
                .open_file(&file, &vfs, window, cx)
                .expect("打开文件");
        });
        window.render_frame(cx);
        let state = session
            .read(cx)
            .active_tab()
            .expect("活动标签")
            .editor()
            .clone();
        assert_eq!(
            state.read(cx).line_height().map(f32::from),
            Some(22.0),
            "行距必须落在实测 22 上"
        );
    })
    .unwrap();
    std::fs::remove_dir_all(root).ok();
}

#[gpui_kit::test]
fn editing_a_tab_marks_it_dirty_without_losing_the_document(cx: &mut TestAppContext) {
    let (root, file) = temp_file("dirty-state", "dirty.txt", "orig\n");
    let handle = open(cx, &[PanelName("editor")]);
    cx.update_window(handle, |_, window, cx| {
        let session = crate::workspace_session::editor(cx).expect("会话");
        let vfs = crate::workspace_runtime::active_project(cx)
            .expect("项目")
            .vfs()
            .clone();
        session.update(cx, |session, cx| {
            session
                .open_file(&file, &vfs, window, cx)
                .expect("打开文件");
        });
        window.render_frame(cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.input("dirty ", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        let session = crate::workspace_session::editor(cx).expect("会话");
        window.render_frame(cx);
        let tab = session.read(cx).active_tab().expect("活动标签");
        assert!(tab.is_dirty(), "输入后 Document 必须变脏");
        assert_eq!(tab.document().text(), "dirty orig\n");
        assert!(window.try_find(("editor-tab-action", 0usize)).is_some());
    })
    .unwrap();
    std::fs::remove_dir_all(root).ok();
}

#[gpui_kit::test]
fn clicking_close_on_a_clean_tab_closes_it(cx: &mut TestAppContext) {
    let (root, file) = temp_file("clean-close", "clean.txt", "clean\n");
    let handle = open(cx, &[PanelName("editor")]);
    cx.update_window(handle, |_, window, cx| {
        let session = crate::workspace_session::editor(cx).expect("会话");
        let vfs = crate::workspace_runtime::active_project(cx)
            .expect("项目")
            .vfs()
            .clone();
        session.update(cx, |session, cx| {
            session
                .open_file(&file, &vfs, window, cx)
                .expect("打开文件");
        });
        window.render_frame(cx);
        window.click(("editor-tab-action", 0usize), cx);
        window.render_frame(cx);
        assert!(session.read(cx).tabs().is_empty());
    })
    .unwrap();
    std::fs::remove_dir_all(root).ok();
}

#[gpui_kit::test]
fn the_editor_surface_is_injected_into_the_highlight_theme(cx: &mut TestAppContext) {
    let handle = open(cx, &[PanelName("editor")]);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let tokens = crate::theme::editor(cx);
        let style = &gpui_kit::component::Theme::global(cx).highlight_theme.style;
        assert_eq!(
            Rgba::from(style.editor_active_line.expect("光标行色未注入")),
            Rgba::from(tokens.caret_row_bg)
        );
        assert_eq!(
            Rgba::from(style.editor_background.expect("编辑区底色未注入")),
            Rgba::from(gpui_kit::Hsla::transparent_black())
        );
        assert_eq!(
            Rgba::from(style.editor_foreground.expect("代码前景未注入")),
            Rgba::from(tokens.code_text)
        );
        assert_eq!(
            Rgba::from(style.editor_gutter_background.expect("行号区底色未注入")),
            Rgba::from(gpui_kit::Hsla::transparent_black())
        );
        let settings = crate::theme::settings(cx);
        let theme = gpui_kit::component::Theme::global(cx);
        assert_eq!(
            Rgba::from(theme.popover),
            Rgba::from(settings.menu_bg),
            "补全/悬停弹层底色必须对齐 IDEA Popup.background"
        );
        assert_eq!(
            Rgba::from(theme.border),
            Rgba::from(settings.menu_border),
            "弹层描边必须对齐 IDEA Popup.borderColor"
        );
        assert_eq!(
            Rgba::from(theme.list_active),
            Rgba::from(settings.row_selected_bg),
            "弹层选中行必须对齐 blue-50"
        );
        assert_eq!(
            Rgba::from(theme.blue),
            Rgba::from(settings.link),
            "补全匹配高亮应使用 IDEA text-link"
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn parameter_info_popup_renders_idea_style_tokens_and_escape_closes(cx: &mut TestAppContext) {
    use gpui_kit::Focusable as _;
    use keyide_platform::language::{
        LanguageCapabilities, LanguageFuture, LineColumn, ParameterInformation, SignatureHelp,
        SignatureInformation,
    };

    struct SignatureService;
    impl LanguageService for SignatureService {
        fn capabilities(&self) -> LanguageCapabilities {
            LanguageCapabilities {
                signature_help: true,
                ..Default::default()
            }
        }
        fn signature_help(
            &self,
            _path: &std::path::Path,
            _position: LineColumn,
        ) -> LanguageFuture<Option<SignatureHelp>> {
            Box::pin(async move {
                Ok(Some(SignatureHelp {
                    signatures: vec![
                        SignatureInformation {
                            label: "fn add(left: i32, right: i32) -> i32".into(),
                            documentation: Some("两数相加".into()),
                            parameters: vec![
                                ParameterInformation {
                                    label: "left: i32".into(),
                                    documentation: None,
                                },
                                ParameterInformation {
                                    label: "right: i32".into(),
                                    documentation: None,
                                },
                            ],
                        },
                        SignatureInformation {
                            label: "fn add(a: f64, b: f64) -> f64".into(),
                            documentation: None,
                            parameters: Vec::new(),
                        },
                    ],
                    active_signature: Some(0),
                    active_parameter: Some(1),
                }))
            })
        }
    }

    let (root, file) = temp_file("signature-popup", "main.rs", "fn main() { add(1, 2); }\n");
    let handle = open(cx, &[PanelName("editor")]);
    cx.update_window(handle, |_, window, cx| {
        let session = crate::workspace_session::editor(cx).expect("会话");
        let vfs = crate::workspace_runtime::active_project(cx)
            .expect("项目")
            .vfs()
            .clone();
        session.update(cx, |session, cx| {
            session
                .open_file(&file, &vfs, window, cx)
                .expect("打开文件");
            assert!(session.attach_language_service_for_test(
                &file,
                "rust",
                Arc::new(SignatureService),
            ));
            let editor = session.active_tab().unwrap().editor().clone();
            let offset = "fn main() { add(1, ".len();
            editor.update(cx, |state, cx| state.set_selected_range(offset..offset, cx));
            session.request_signature_help(cx);
        });
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let popup = window.find("signature-help-popup");
        assert!(
            popup
                .label()
                .is_some_and(|text| text.contains("add(left: i32")),
            "参数弹层 ARIA 标签应包含签名文本"
        );
        assert_eq!(
            window.find("signature-help-signature").label(),
            Some("fn add(left: i32, right: i32) -> i32")
        );
        assert_eq!(
            window.find("signature-help-documentation").label(),
            Some("两数相加")
        );
        assert_eq!(window.find("signature-help-count").label(), Some("1/2"));
        let bounds = popup.bounds();
        assert!(f32::from(bounds.size.width) <= 520. + 2.);
        assert!(f32::from(bounds.size.width) >= 200. - 2.);
        let editor = crate::workspace_session::editor(cx)
            .unwrap()
            .read(cx)
            .active_tab()
            .unwrap()
            .editor()
            .clone();
        let focus = editor.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
    })
    .unwrap();
    cx.simulate_keystrokes(handle, "escape");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("signature-help-popup").is_none(),
            "Esc 应关闭参数信息弹层"
        );
    })
    .unwrap();
    std::fs::remove_dir_all(root).ok();
}

#[gpui_kit::test]
fn rename_popup_applies_via_button_and_escape_cancels(cx: &mut TestAppContext) {
    use gpui_kit::Focusable as _;
    use keyide_platform::language::{
        FileEdit, LanguageCapabilities, LanguageFuture, LineColumn, TextEdit, TextRange,
        WorkspaceEdit,
    };
    use std::sync::Mutex;

    struct RenameService {
        edit: WorkspaceEdit,
        calls: std::sync::Arc<Mutex<Vec<String>>>,
    }
    impl LanguageService for RenameService {
        fn capabilities(&self) -> LanguageCapabilities {
            LanguageCapabilities {
                rename: true,
                rename_prepare: true,
                ..Default::default()
            }
        }
        fn prepare_rename(
            &self,
            _path: &std::path::Path,
            _position: LineColumn,
        ) -> LanguageFuture<Option<TextRange>> {
            Box::pin(async move {
                Ok(Some(TextRange::new(
                    LineColumn::new(0, 3),
                    LineColumn::new(0, 11),
                )))
            })
        }
        fn rename(
            &self,
            _path: &std::path::Path,
            _position: LineColumn,
            new_name: &str,
        ) -> LanguageFuture<WorkspaceEdit> {
            self.calls.lock().unwrap().push(new_name.to_string());
            let edit = self.edit.clone();
            Box::pin(async move { Ok(edit) })
        }
    }

    let (root, file) = temp_file("rename-popup", "main.rs", "fn old_name() {}\n");
    let edit = WorkspaceEdit {
        changes: vec![FileEdit {
            path: file.clone(),
            edits: vec![TextEdit {
                range: TextRange::new(LineColumn::new(0, 3), LineColumn::new(0, 11)),
                new_text: "renamed".into(),
            }],
        }],
    };
    let calls = std::sync::Arc::new(Mutex::new(Vec::new()));
    let service: Arc<dyn LanguageService> = Arc::new(RenameService {
        edit,
        calls: std::sync::Arc::clone(&calls),
    });
    let handle = open(cx, &[PanelName("editor")]);
    cx.update_window(handle, |_, window, cx| {
        let session = crate::workspace_session::editor(cx).expect("会话");
        let vfs = crate::workspace_runtime::active_project(cx)
            .expect("项目")
            .vfs()
            .clone();
        session.update(cx, |session, cx| {
            session
                .open_file(&file, &vfs, window, cx)
                .expect("打开文件");
            assert!(session.attach_language_service_for_test(&file, "rust", service.clone()));
            let editor = session.active_tab().unwrap().editor().clone();
            editor.update(cx, |state, cx| state.set_selected_range(5..5, cx));
            assert!(session.begin_rename(window, cx));
        });
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let popup = window.find("rename-popup");
        assert_eq!(popup.label(), Some("重命名符号 old_name"));
        assert!(window.try_find("rename-apply").is_some());
        assert!(window.try_find("rename-cancel").is_some());
        let bounds = popup.bounds();
        assert!(
            (f32::from(bounds.size.width) - 320.).abs() <= 2.,
            "重命名弹层应使用钉死的 IDEA 弹层宽度，实测 {}",
            f32::from(bounds.size.width)
        );
        let content = window.find(CONTENT_ID).bounds();
        assert!(bounds.origin.x >= content.origin.x);
        assert!(bounds.origin.x + bounds.size.width <= content.origin.x + content.size.width);
        let session = crate::workspace_session::editor(cx).unwrap();
        let input = session.read(cx).rename_prompt_view().unwrap().input;
        input.update(cx, |input, cx| input.set_value("renamed", window, cx));
        window.click("rename-apply", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("rename-popup").is_none());
        let session = crate::workspace_session::editor(cx).unwrap();
        assert_eq!(
            session.read(cx).active_tab().unwrap().text(),
            "fn renamed() {}\n"
        );
    })
    .unwrap();
    assert_eq!(calls.lock().unwrap().as_slice(), ["renamed"]);

    // 再次打开弹层，Esc 取消且不改文本。
    cx.update_window(handle, |_, window, cx| {
        let session = crate::workspace_session::editor(cx).unwrap();
        session.update(cx, |session, cx| {
            let editor = session.active_tab().unwrap().editor().clone();
            editor.update(cx, |state, cx| state.set_selected_range(5..5, cx));
            assert!(session.begin_rename(window, cx));
        });
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("rename-popup").is_some());
        let popup_input = crate::workspace_session::editor(cx)
            .unwrap()
            .read(cx)
            .rename_prompt_view()
            .unwrap()
            .input;
        let focus = popup_input.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
    })
    .unwrap();
    cx.simulate_keystrokes(handle, "escape");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("rename-popup").is_none(),
            "Esc 应关闭重命名弹层"
        );
        let session = crate::workspace_session::editor(cx).unwrap();
        assert!(!session.read(cx).has_rename_prompt());
    })
    .unwrap();

    // 第三次打开弹层，在输入框内按 Enter 触发订阅确认。
    cx.update_window(handle, |_, window, cx| {
        let session = crate::workspace_session::editor(cx).unwrap();
        session.update(cx, |session, cx| {
            let editor = session.active_tab().unwrap().editor().clone();
            editor.update(cx, |state, cx| state.set_selected_range(5..5, cx));
            assert!(session.begin_rename(window, cx));
        });
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let session = crate::workspace_session::editor(cx).unwrap();
        let input = session.read(cx).rename_prompt_view().unwrap().input;
        input.update(cx, |input, cx| input.set_value("via_enter", window, cx));
        let focus = input.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
    })
    .unwrap();
    cx.simulate_keystrokes(handle, "enter");
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("rename-popup").is_none(),
            "Enter 应确认并关闭重命名弹层"
        );
        let session = crate::workspace_session::editor(cx).unwrap();
        assert!(session.read(cx).rename_prompt_view().is_none());
    })
    .unwrap();
    assert_eq!(calls.lock().unwrap().as_slice(), ["renamed", "via_enter"]);
    std::fs::remove_dir_all(root).ok();
}
