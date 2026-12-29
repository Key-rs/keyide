use super::*;
use crate::dock::test_harness::open;
use crate::plugin::PanelName;
use gpui_kit::px;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AppContext as _, Rgba, TestAppContext};
use keyide_platform::language::LanguageService;
use keyide_ui::api::panels::editor::EMPTY_HINT_LINES;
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
fn editor_presentation_changes_reach_open_tabs_without_reordering_the_session(
    cx: &mut TestAppContext,
) {
    use keyide_platform::{serde_json::json, settings::SettingScope};
    use keyide_ui::api::panels::editor::SEPARATOR_ID;

    let (root, z) = temp_file("presentation", "z.txt", "zed\n");
    let a = root.join("a.txt");
    std::fs::write(&a, "alpha\n").unwrap();
    let handle = open(cx, &[PanelName("editor")]);
    cx.update_window(handle, |_, window, cx| {
        let session = crate::workspace_session::editor(cx).unwrap();
        let project = crate::workspace_runtime::active_project(cx).unwrap();
        let vfs = project.vfs();
        session.update(cx, |session, cx| {
            session.open_file(&z, &vfs, window, cx).unwrap();
            session.open_file(&a, &vfs, window, cx).unwrap();
        });
        window.render_frame(cx);
        let tab_x = |window: &mut gpui_kit::Window, index: usize| {
            window.find(("editor-tab-chip", index)).bounds().origin.x
        };
        assert!(tab_x(window, 0) < tab_x(window, 1));
        assert!(window.try_find(SEPARATOR_ID).is_some());
        let settings = project.settings_service();
        settings
            .transaction(|writer| {
                let scope = SettingScope::Application;
                for (key, value) in [
                    (
                        "idea.settings.editor.general.appearance.show_line_numbers",
                        false,
                    ),
                    (
                        "idea.settings.editor.general.appearance.show_whitespaces",
                        true,
                    ),
                    ("idea.settings.editor.general.tabs.show_close_button", false),
                    (
                        "idea.settings.editor.general.tabs.sort_tabs_alphabetically",
                        true,
                    ),
                ] {
                    writer.set_raw(key, scope, json!(value))?;
                }
                Ok(())
            })
            .unwrap();
        window.refresh();
        window.render_frame(cx);
        assert!(tab_x(window, 1) < tab_x(window, 0));
        assert!(window.try_find(SEPARATOR_ID).is_none());
        assert!(window.try_find(("editor-tab-action", 1usize)).is_none());
        window.click(("editor-tab-chip", 0usize), cx);
        assert_eq!(session.read(cx).active_tab().unwrap().path(), z.as_path());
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
fn the_gutter_separator_follows_the_code_after_a_font_change(cx: &mut TestAppContext) {
    let text = format!("hello\n{}\n", "long line ".repeat(120));
    let (root, file) = temp_file("separator", "demo.txt", &text);
    let handle = open(cx, &[PanelName("editor")]);
    cx.update_window(handle, |_, window, cx| {
        let session = crate::workspace_session::editor(cx).expect("会话");
        let project = crate::workspace_runtime::active_project(cx).expect("项目");
        session.update(cx, |session, cx| {
            session.open_file(&file, &project.vfs(), window, cx).expect("打开文件");
        });
        let state = session.read(cx).active_tab().unwrap().editor().clone();
        let assert_aligned = |window: &gpui_kit::Window, cx: &gpui_kit::App| {
            let content = window.find(CONTENT_ID).bounds();
            let line = window.find(SEPARATOR_ID).bounds();
            let editor = state.read(cx);
            let text_left = editor.input_bounds().left() + editor.line_number_width();
            // Layout snaps the divider to the device pixel grid.
            assert!((line.right() - (text_left - gpui_kit::px(2.))).abs() <= gpui_kit::px(0.5));
            assert_eq!(line.size.width, gpui_kit::px(1.));
            assert_eq!(line.size.height, content.size.height);
            line.left()
        };
        window.render_frame(cx);
        let before = assert_aligned(window, cx);
        state.update(cx, |state, cx| {
            state.set_scroll_offset(gpui_kit::point(gpui_kit::px(-80.), gpui_kit::px(0.)), cx);
        });
        window.render_frame(cx);
        assert!(state.read(cx).scroll_offset().x < gpui_kit::px(0.));
        assert_eq!(assert_aligned(window, cx), before);

        project.settings_service().transaction(|writer| {
            writer.set_raw(
                "idea.settings.editor.font.typography",
                keyide_platform::settings::SettingScope::Application,
                keyide_platform::serde_json::json!({
                    "family": gpui_kit::component::ActiveTheme::theme(cx).mono_font_family.to_string(),
                    "fallback": "",
                    "size": 22.,
                    "line_spacing": 1.2,
                    "letter_spacing": 0.,
                    "ligatures": false,
                    "regular_weight": 400,
                    "bold_weight": 700
                }),
            )
        }).unwrap();
        window.refresh();
        window.render_frame(cx);
        assert!(assert_aligned(window, cx) > before);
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
        changes: vec![FileEdit::new(
            file.clone(),
            vec![TextEdit {
                range: TextRange::new(LineColumn::new(0, 3), LineColumn::new(0, 11)),
                new_text: "renamed".into(),
            }],
        )],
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

#[gpui_kit::test]
fn tab_pin_preview_and_overflow_menu_toggle_and_activate(cx: &mut TestAppContext) {
    use keyide_ui::api::panels::editor::{OVERFLOW_MENU_ID, OVERFLOW_TOGGLE_ID};

    let (root, a) = temp_file("pin-preview", "a.txt", "alpha\n");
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
        assert!(
            window.try_find(OVERFLOW_TOGGLE_ID).is_some(),
            "标签条应有所有标签页按钮"
        );

        // 点击“所有标签页”按钮打开溢出菜单，列出全部标签。
        window.click(OVERFLOW_TOGGLE_ID, cx);
        window.render_frame(cx);
        let menu = window.find(OVERFLOW_MENU_ID).bounds();
        assert_eq!(f32::from(menu.size.width), 280.0, "溢出菜单宽 280");
        assert!(window.try_find("editor-overflow-tab-0").is_some());
        assert!(window.try_find("editor-overflow-tab-1").is_some());
        assert_eq!(window.find("editor-overflow-tab-0").label(), Some("a.txt"));

        // 固定第 0 个标签（菜单保持打开），再设为预览。
        window.click("editor-overflow-pin-0", cx);
        window.render_frame(cx);
        assert!(session.read(cx).tab_pinned(0), "点击固定切换 pinned");
        assert!(
            window.try_find(OVERFLOW_MENU_ID).is_some(),
            "固定后菜单保持打开"
        );
        window.click("editor-overflow-preview-0", cx);
        window.render_frame(cx);
        assert!(session.read(cx).tab_preview(0), "点击预览切换 preview");
        assert_eq!(
            window.find("editor-overflow-pin-0").label(),
            Some("取消固定")
        );
        assert_eq!(
            window.find("editor-overflow-preview-0").label(),
            Some("取消预览")
        );

        // Esc 关闭菜单；标签上出现固定/预览可见标记。
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(
            window.try_find(OVERFLOW_MENU_ID).is_none(),
            "Esc 关闭溢出菜单"
        );
        assert!(window.try_find(("editor-tab-pin", 0usize)).is_some());
        assert!(window.try_find(("editor-tab-preview", 0usize)).is_some());
        let area_state = session.read(cx).editor_area_state();
        assert!(area_state.tabs[0].pinned, "editor_area_state 透传 pinned");
        assert!(area_state.tabs[0].preview, "editor_area_state 透传 preview");

        // 右键标签 1 打开同一菜单；点击行 0 切回标签 0 并关闭菜单。
        assert_eq!(session.read(cx).active_index(), Some(1));
        window.right_click(("editor-tab-chip", 1usize), cx);
        window.render_frame(cx);
        assert!(
            window.try_find(OVERFLOW_MENU_ID).is_some(),
            "右键标签打开菜单"
        );
        window.click("editor-overflow-tab-0", cx);
        window.render_frame(cx);
        assert_eq!(
            session.read(cx).active_index(),
            Some(0),
            "选择行激活对应标签"
        );
        assert!(
            window.try_find(OVERFLOW_MENU_ID).is_none(),
            "激活后菜单关闭"
        );

        // 再次打开点击外部关闭。
        window.click(OVERFLOW_TOGGLE_ID, cx);
        window.render_frame(cx);
        assert!(window.try_find(OVERFLOW_MENU_ID).is_some());
        window.click("editor-tab-strip", cx);
        window.render_frame(cx);
        assert!(
            window.try_find(OVERFLOW_MENU_ID).is_none(),
            "点击菜单外部关闭"
        );
    })
    .unwrap();
    std::fs::remove_dir_all(root).ok();
}

#[gpui_kit::test]
fn editor_notification_banner_renders_actions_and_dismisses(cx: &mut TestAppContext) {
    use keyide_ui::api::components::UiTone;
    use keyide_ui::api::editor::EditorNotification;
    use keyide_ui::api::panels::editor::{
        EditorNotificationSource, clear_editor_notification_source,
        install_editor_notification_source,
    };
    use std::sync::Arc;

    struct WarningSource;
    impl EditorNotificationSource for WarningSource {
        fn collect(&self, _cx: &gpui_kit::App, _path: &std::path::Path) -> Vec<EditorNotification> {
            vec![
                EditorNotification::new(
                    "demo-warning",
                    "提示",
                    "这是一条编辑器通知",
                    UiTone::Warning,
                )
                .action("处理"),
            ]
        }
    }

    let (root, file) = temp_file("banner", "demo.txt", "hello\n");
    let handle = open(cx, &[PanelName("editor")]);
    cx.update(|cx| {
        install_editor_notification_source(cx, Arc::new(WarningSource));
    });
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
        let banner = window.find("editor-banner-demo-warning").bounds();
        assert!(f32::from(banner.size.height) >= 34.0, "横幅高度至少 34");
        assert!(
            window
                .find("editor-banner-demo-warning")
                .label()
                .is_some_and(|label| label.contains("提示") && label.contains("这是一条编辑器通知")),
            "横幅包含可读标题与消息"
        );
        assert_eq!(window.find("editor-banner-action-demo-warning-0").label(), Some("处理"));
        assert_eq!(window.find("editor-banner-close-demo-warning").label(), Some("关闭通知"));
        // 点击动作按钮后横幅保留（动作不自动关闭），点击关闭按钮后隐藏。
        window.click("editor-banner-action-demo-warning-0", cx);
        window.render_frame(cx);
        assert!(window.try_find("editor-banner-demo-warning").is_some());
        window.click("editor-banner-close-demo-warning", cx);
        window.render_frame(cx);
        assert!(
            window.try_find("editor-banner-demo-warning").is_none(),
            "关闭后横幅消失"
        );
    })
    .unwrap();
    cx.update(clear_editor_notification_source);
    std::fs::remove_dir_all(root).ok();
}

#[gpui_kit::test]
fn editor_find_bar_geometry_search_options_navigation_and_escape(cx: &mut TestAppContext) {
    use keyide_ui::api::panels::editor::{
        CONTENT_ID, FIND_BAR_ID, FIND_CASE_ID, FIND_COUNT_ID, FIND_NEXT_ID, FIND_PREV_ID,
        FIND_QUERY_FIELD_ID, FIND_WORDS_ID,
    };

    let (root, file) = temp_file(
        "find-bar",
        "sample.txt",
        "alpha beta alpha\nAlpha alphabet alpha\n",
    );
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
    cx.simulate_keystrokes(handle, "ctrl-f");
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let content = window.find(CONTENT_ID).bounds();
        let bar = window.find(FIND_BAR_ID).bounds();
        assert_eq!(f32::from(bar.origin.x - content.origin.x), 6.0);
        assert_eq!(f32::from(bar.origin.y - content.origin.y), 6.0);
        assert_eq!(f32::from(content.right() - bar.right()), 6.0);
        assert_eq!(f32::from(bar.size.height), 44.0);
        let field = window.find(FIND_QUERY_FIELD_ID).bounds();
        assert_eq!(f32::from(field.size.width), 294.0);
        assert_eq!(f32::from(field.size.height), 30.0);
        assert_eq!(window.find(FIND_COUNT_ID).label(), Some("0 个结果"));
        assert!(window.try_find(FIND_NEXT_ID).is_some());
        assert!(window.try_find(FIND_PREV_ID).is_some());
    })
    .unwrap();

    // 首次打开时搜索框获得焦点，键入查询立即驱动真实搜索会话与命中计数。
    cx.simulate_keystrokes(handle, "a l p h a");
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(FIND_COUNT_ID).label(), Some("1/5"));
        let session = crate::workspace_session::editor(cx).expect("会话");
        let editor = session
            .read(cx)
            .active_tab()
            .expect("活动标签")
            .editor()
            .clone();
        let state = editor.read(cx);
        let matcher = &state.search_session().matcher;
        assert_eq!(matcher.len(), 5, "大小写不敏感默认 5 处命中");
        assert_eq!(matcher.current_match_index(), 0);
    })
    .unwrap();

    // Enter 与下一步按钮推进当前命中；上一步按钮回退。
    cx.simulate_keystrokes(handle, "enter");
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(FIND_COUNT_ID).label(), Some("2/5"));
        window.click(FIND_NEXT_ID, cx);
        window.render_frame(cx);
        assert_eq!(window.find(FIND_COUNT_ID).label(), Some("3/5"));
        window.click(FIND_PREV_ID, cx);
        window.render_frame(cx);
        assert_eq!(window.find(FIND_COUNT_ID).label(), Some("2/5"));

        // 区分大小写 → 4 处；再叠全字匹配 → 3 处（排除 alphabet 与 Alpha）。
        window.click(FIND_CASE_ID, cx);
        window.render_frame(cx);
        assert_eq!(window.find(FIND_COUNT_ID).label(), Some("1/4"));
        window.click(FIND_WORDS_ID, cx);
        window.render_frame(cx);
        assert_eq!(window.find(FIND_COUNT_ID).label(), Some("1/3"));
        // 取消大小写敏感 → 全字匹配下 4 处（alpha×3 + Alpha）。
        window.click(FIND_CASE_ID, cx);
        window.render_frame(cx);
        assert_eq!(window.find(FIND_COUNT_ID).label(), Some("1/4"));
    })
    .unwrap();

    // Esc 关闭查找条、清掉编辑器搜索高亮并把焦点还给编辑器。
    cx.simulate_keystrokes(handle, "escape");
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(FIND_BAR_ID).is_none(), "Esc 关闭查找条");
        let session = crate::workspace_session::editor(cx).expect("会话");
        let editor = session
            .read(cx)
            .active_tab()
            .expect("活动标签")
            .editor()
            .clone();
        assert!(!editor.read(cx).search_session().is_active());
    })
    .unwrap();
    std::fs::remove_dir_all(root).ok();
}

#[gpui_kit::test]
fn editor_replace_bar_replaces_current_and_all_and_tracks_tabs(cx: &mut TestAppContext) {
    use keyide_ui::api::panels::editor::{
        FIND_BAR_ID, FIND_COUNT_ID, FIND_QUERY_FIELD_ID, FIND_REPLACE_ALL_ID,
        FIND_REPLACE_FIELD_ID, FIND_REPLACE_ONE_ID,
    };

    let (root, file) = temp_file("replace-bar", "sample.txt", "foo bar foo\nfoo baz foo\n");
    let second = root.join("other.txt");
    std::fs::write(&second, "foo one foo alpha\n").expect("写第二个文件");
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
                .expect("打开第一个文件");
            session
                .open_file(&second, &vfs, window, cx)
                .expect("打开第二个文件");
            session.set_active(0, cx);
        });
        let editor = session
            .read(cx)
            .active_tab()
            .expect("活动标签")
            .editor()
            .clone();
        editor.update(cx, |state, cx| state.focus(window, cx));
        window.render_frame(cx);
    })
    .unwrap();

    cx.simulate_keystrokes(handle, "ctrl-h");
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(FIND_BAR_ID).is_some(), "Ctrl+H 打开替换条");
        assert_eq!(
            f32::from(window.find(FIND_BAR_ID).bounds().size.height),
            78.0
        );
        assert_eq!(
            f32::from(window.find(FIND_QUERY_FIELD_ID).bounds().size.width),
            294.0
        );
        assert_eq!(
            f32::from(window.find(FIND_REPLACE_FIELD_ID).bounds().size.width),
            294.0
        );
        assert_eq!(
            f32::from(window.find(FIND_REPLACE_FIELD_ID).bounds().size.height),
            28.0
        );
        assert_eq!(window.find(FIND_REPLACE_ONE_ID).label(), Some("替换"));
        assert_eq!(window.find(FIND_REPLACE_ALL_ID).label(), Some("全部替换"));
    })
    .unwrap();

    cx.simulate_keystrokes(handle, "f o o");
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(FIND_COUNT_ID).label(), Some("1/4"));
        // 替换输入框真实接收键盘输入并替换当前命中。
        window.click(FIND_REPLACE_FIELD_ID, cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.simulate_keystrokes(handle, "q u x");
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(FIND_REPLACE_ONE_ID, cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let session = crate::workspace_session::editor(cx).expect("会话");
        let editor = session
            .read(cx)
            .active_tab()
            .expect("活动标签")
            .editor()
            .clone();
        assert_eq!(
            editor.read(cx).value().as_ref(),
            "qux bar foo\nfoo baz foo\n"
        );
        let session = session.read(cx);
        let tab = session.active_tab().expect("活动标签");
        assert_eq!(tab.text(), "qux bar foo\nfoo baz foo\n");
        assert!(tab.is_dirty(), "替换后文档应为脏");
        assert_eq!(editor.read(cx).search_session().matcher.len(), 3);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(FIND_REPLACE_ALL_ID, cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let session = crate::workspace_session::editor(cx).expect("会话");
        let session = session.read(cx);
        let tab = session.active_tab().expect("活动标签");
        assert_eq!(tab.text(), "qux bar qux\nqux baz qux\n");
        assert_eq!(window.find(FIND_COUNT_ID).label(), Some("0 个结果"));
    })
    .unwrap();

    // 切到另一个标签：保留的查询 foo 立即重新应用到新标签（2 处命中）。
    cx.update_window(handle, |_, window, cx| {
        let session = crate::workspace_session::editor(cx).expect("会话");
        session.update(cx, |session, cx| {
            session.set_active(1, cx);
        });
        window.render_frame(cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(FIND_COUNT_ID).label(), Some("1/2"));
        let session = crate::workspace_session::editor(cx).expect("会话");
        let editor = session
            .read(cx)
            .active_tab()
            .expect("活动标签")
            .editor()
            .clone();
        assert_eq!(editor.read(cx).search_session().matcher.len(), 2);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(FIND_QUERY_FIELD_ID, cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.simulate_keystrokes(handle, "ctrl-a");
    cx.simulate_keystrokes(handle, "a l p h a");
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(FIND_COUNT_ID).label(), Some("1/1"));
        let session = crate::workspace_session::editor(cx).expect("会话");
        let editor = session
            .read(cx)
            .active_tab()
            .expect("活动标签")
            .editor()
            .clone();
        assert_eq!(editor.read(cx).search_session().matcher.len(), 1);
    })
    .unwrap();
    std::fs::remove_dir_all(root).ok();
}
