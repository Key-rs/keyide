//! B2 Proofread 页面（editor.spelling / editor.grazi）行为、持久化与几何测试。

use super::support::SettingsHarness;
use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;
use keyide_platform::serde_json::json;
use keyide_ui::api::settings::ui::SettingsPagesController as _;

#[gpui_kit::test]
fn spelling_page_controls_dialogs_apply_persist_and_reset(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, "editor.spelling", 884., 692.);
    h.update_window(cx, |window, cx, _h| {
        window.render_frame(cx);
        assert!(window.try_find("settings-editor-spelling-page").is_some());
        assert!(window.try_find("settings-editor-spelling-single").is_some());
        assert!(
            window
                .try_find("settings-editor-spelling-dict-row-0")
                .is_some()
        );
        assert!(
            window
                .try_find("settings-editor-spelling-dict-row-1")
                .is_some()
        );
        assert!(
            window
                .try_find("settings-editor-spelling-words-empty")
                .is_some()
        );
        assert_eq!(
            window.find("settings-editor-spelling-words-empty").label(),
            Some("未添加单词")
        );
        assert_eq!(
            window
                .find("settings-editor-spelling-save-dictionary")
                .label(),
            Some("项目级")
        );
    });
    assert!(!h.dirty(cx));
    // combo 禁用时不能打开
    h.click(cx, "settings-editor-spelling-save-dictionary");
    assert!(!h.exists(cx, "settings-editor-spelling-dict-option-application"));
    // 勾选单字典后启用并选择应用程序级；取消勾选不应 dirty（applyIfEnabled）
    h.click(cx, "settings-editor-spelling-single");
    assert!(h.dirty(cx));
    h.click(cx, "settings-editor-spelling-save-dictionary");
    assert!(h.exists(cx, "settings-editor-spelling-dict-option-application"));
    h.click(cx, "settings-editor-spelling-dict-option-application");
    assert_eq!(
        h.label(cx, "settings-editor-spelling-save-dictionary")
            .as_deref(),
        Some("应用程序级")
    );
    h.click(cx, "settings-editor-spelling-single");
    assert!(!h.dirty(cx), "未勾选时 combo 不计入脏态");
    h.click(cx, "settings-editor-spelling-single");
    h.click(cx, "settings-editor-spelling-save-dictionary");
    h.click(cx, "settings-editor-spelling-dict-option-application");
    assert_eq!(h.apply(cx).as_deref(), Some("设置已应用"));
    assert!(!h.dirty(cx));
    assert_eq!(
        h.raw_project(cx, "idea.settings.editor.spelling.use_single_dictionary"),
        Some(json!(true))
    );
    assert_eq!(
        h.raw_project(cx, "idea.settings.editor.spelling.dictionary_to_save"),
        Some(json!("application"))
    );

    // 自定义字典：非法扩展名报错，合法 .txt 追加并持久化
    h.click(cx, "settings-editor-spelling-dict-add");
    assert!(h.exists(cx, "settings-editor-spelling-dialog"));
    h.set_page_input(cx, "dict", "foo.bad");
    h.click(cx, "settings-editor-spelling-dialog-ok");
    assert!(h.exists(cx, "settings-editor-spelling-dialog"));
    h.set_page_input(cx, "dict", "words.txt");
    h.click(cx, "settings-editor-spelling-dialog-ok");
    assert!(!h.exists(cx, "settings-editor-spelling-dialog"));
    assert!(h.exists(cx, "settings-editor-spelling-dict-row-2"));
    assert_eq!(h.apply(cx).as_deref(), Some("设置已应用"));
    assert_eq!(
        h.raw_project(cx, "idea.settings.editor.spelling.custom_dictionaries"),
        Some(json!(["words.txt"]))
    );

    // 接受的单词：trim、重复警告、Apply 写 project_words
    h.click(cx, "settings-editor-spelling-word-add");
    h.set_page_input(cx, "word", "  zorblax  ");
    h.click(cx, "settings-editor-spelling-dialog-ok");
    assert!(h.exists(cx, "settings-editor-spelling-word-row-0"));
    h.click(cx, "settings-editor-spelling-word-add");
    h.set_page_input(cx, "word", "zorblax");
    h.click(cx, "settings-editor-spelling-dialog-ok");
    assert!(h.exists(cx, "settings-editor-spelling-dialog-ok-error"));
    h.click(cx, "settings-editor-spelling-dialog-cancel");
    assert!(h.dirty(cx));
    assert_eq!(h.apply(cx).as_deref(), Some("设置已应用"));
    assert_eq!(
        h.raw_project(cx, "idea.settings.editor.spelling.project_words"),
        Some(json!(["zorblax"]))
    );

    // 链接跳转到检查页（当前已 clean）
    h.click(cx, "settings-editor-spelling-inspections-link");
    h.update_window(cx, |_, cx, h| {
        assert_eq!(h.view.read(cx).selected_page(), "editor.inspections");
    });
    h.cleanup();
}

#[gpui_kit::test]
fn spelling_apply_refreshes_diagnostics_for_an_open_document(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, "editor.spelling", 884., 692.);
    let (project, editor) = cx.update(|cx| {
        (
            crate::workspace_runtime::active_project(cx).expect("project"),
            crate::workspace_session::editor(cx).expect("editor"),
        )
    });
    let root = project.root().expect("project root");
    let document = root.join("note.md");
    let text = "We use zorblax and quorblax.\n";
    std::fs::write(&document, text).unwrap();
    std::fs::write(root.join("words.txt"), "quorblax\n").unwrap();
    h.update_window(cx, |window, cx, _| {
        editor.update(cx, |session, cx| {
            session
                .open_file(&document, &project.vfs(), window, cx)
                .unwrap();
        });
    });
    let misspellings = |cx: &mut TestAppContext| {
        cx.run_until_parked();
        cx.read(|cx| {
            editor
                .read(cx)
                .diagnostics_for_path(&document)
                .into_iter()
                .filter(|diagnostic| diagnostic.code.as_deref() == Some("Spelling"))
                .map(|d| {
                    text[d.range.start.character as usize..d.range.end.character as usize]
                        .to_owned()
                })
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(misspellings(cx), ["zorblax", "quorblax"]);

    h.click(cx, "settings-editor-spelling-word-add");
    h.set_page_input(cx, "word", "zorblax");
    h.click(cx, "settings-editor-spelling-dialog-ok");
    h.click(cx, "settings-editor-spelling-dict-add");
    h.set_page_input(cx, "dict", "words.txt");
    h.click(cx, "settings-editor-spelling-dialog-ok");
    assert_eq!(h.apply(cx).as_deref(), Some("设置已应用"));
    assert!(misspellings(cx).is_empty());

    h.click(cx, "settings-editor-spelling-dict-row-2");
    h.click(cx, "settings-editor-spelling-dict-remove");
    h.click(cx, "settings-editor-spelling-word-row-0");
    h.click(cx, "settings-editor-spelling-word-remove");
    assert_eq!(h.apply(cx).as_deref(), Some("设置已应用"));
    assert_eq!(misspellings(cx), ["zorblax", "quorblax"]);
    h.cleanup();
}

#[gpui_kit::test]
fn grazi_page_scope_tabs_apply_and_geometry(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, "editor.grazi", 884., 692.);
    h.update_window(cx, |window, cx, _h| {
        window.render_frame(cx);
        assert!(window.try_find("settings-editor-grazi-page").is_some());
        assert_eq!(
            window
                .find("settings-editor-grazi-check-strings-box")
                .label(),
            Some("未勾选")
        );
        assert_eq!(
            window
                .find("settings-editor-grazi-check-comments-box")
                .label(),
            Some("已勾选")
        );
        assert!(
            window
                .try_find("settings-editor-grazi-language-0")
                .is_some()
        );
        assert!(
            window
                .try_find("settings-editor-grazi-languages-box")
                .is_some()
        );
    });
    assert!(!h.dirty(cx));
    h.click(cx, "settings-editor-grazi-check-strings-box");
    assert!(h.dirty(cx));
    assert_eq!(h.apply(cx).as_deref(), Some("设置已应用"));
    assert!(!h.dirty(cx));
    let stored = h
        .raw_application(cx, "idea.settings.editor.grazi.checking_context")
        .expect("应持久化 checking_context");
    assert_eq!(stored["check_in_string_literals"], json!(true));
    assert_eq!(stored["check_in_comments"], json!(true));

    h.discard(cx);
    assert_eq!(
        h.label(cx, "settings-editor-grazi-check-strings-box")
            .as_deref(),
        Some("已勾选")
    );
    h.click(cx, "settings-editor-grazi-tab-1");
    assert!(h.exists(cx, "settings-editor-grazi-rules-list"));
    assert!(h.exists(cx, "settings-editor-grazi-rule-0"));
    assert!(h.exists(cx, "settings-editor-grazi-rule-check-0"));
    h.click(cx, "settings-editor-grazi-rule-0");
    assert!(h.dirty(cx));
    assert_eq!(h.apply(cx).as_deref(), Some("设置已应用"));
    assert!(!h.dirty(cx));
    let rules = h
        .raw_application(cx, "idea.settings.editor.grazi.rule_changes")
        .expect("应持久化 rule_changes");
    let overrides = rules["user_enabled_rules"]
        .as_array()
        .map(Vec::len)
        .unwrap_or(0)
        + rules["user_disabled_rules"]
            .as_array()
            .map(Vec::len)
            .unwrap_or(0);
    assert_eq!(overrides, 1, "勾选一条规则应写回一个覆盖项: {rules}");

    h.click(cx, "settings-editor-grazi-tab-2");
    assert!(h.exists(cx, "settings-editor-grazi-exception-empty"));
    assert!(h.exists(cx, "settings-editor-grazi-exception-add"));
    assert!(h.exists(cx, "settings-editor-grazi-exception-input"));
    h.set_page_input(cx, "exception", "zorblax");
    h.click(cx, "settings-editor-grazi-exception-add");
    assert!(h.exists(cx, "settings-editor-grazi-exception-row-0"));
    assert!(h.dirty(cx));
    assert_eq!(h.apply(cx).as_deref(), Some("设置已应用"));
    assert_eq!(
        h.raw_application(cx, "idea.settings.editor.grazi.suppressed"),
        Some(json!(["zorblax"]))
    );
    h.click(cx, "settings-editor-grazi-tab-0");
    assert!(h.exists(cx, "settings-editor-grazi-languages-box"));

    h.update_window(cx, |window, _, h| {
        h.assert_geometry(
            window,
            &[
                ("settings-editor-grazi-page", (0., 0., 596., 540.)),
                ("settings-editor-grazi-languages-box", (0., 68., 180., 230.)),
                ("settings-editor-grazi-tab-divider", (0., 39., 596., 1.)),
            ],
        );
    });
    h.cleanup();
}
