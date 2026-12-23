//! Smart Keys 四个语言子页行为、持久化与几何测试。

use super::support::SettingsHarness;
use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;
use keyide_platform::serde_json::json;

#[gpui_kit::test]
fn smart_keys_yaml_and_json_pages_toggle_apply_persist_and_reset(cx: &mut TestAppContext) {
    let yaml = SettingsHarness::open(cx, "editor.code.smart-keys.yaml", 884., 692.);
    yaml.update_window(cx, |window, cx, _h| {
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-editor-code-smart-keys-yaml-page")
                .is_some()
        );
        assert_eq!(
            window
                .find("settings-smartkeys-auto_expand_key_sequences_on_paste")
                .label(),
            Some("已勾选")
        );
    });
    assert!(!yaml.dirty(cx));
    yaml.click(cx, "settings-smartkeys-auto_expand_key_sequences_on_paste");
    assert!(yaml.dirty(cx));
    assert_eq!(yaml.apply(cx).as_deref(), Some("设置已应用"));
    assert!(!yaml.dirty(cx));
    assert_eq!(
        yaml.raw_application(
            cx,
            "idea.settings.editor.code.smart-keys.yaml.auto_expand_key_sequences_on_paste"
        ),
        Some(json!(false))
    );
    yaml.cleanup();

    let json_page = SettingsHarness::open(cx, "editor.code.smart-keys.json", 884., 692.);
    json_page.update_window(cx, |window, cx, _h| {
        window.render_frame(cx);
        assert!(window.try_find("settings-editor-code-smart-keys-json-page").is_some());
        assert_eq!(window.find("settings-smartkeys-insert_missing_comma_on_enter").label(), Some("已勾选"));
        assert_eq!(window.find("settings-smartkeys-automatically_move_colon_after_property_name_if_typed_inside_quotes").label(), Some("未勾选"));
    });
    assert!(!json_page.dirty(cx));
    json_page.click(cx, "settings-smartkeys-insert_missing_comma_on_enter");
    assert!(json_page.dirty(cx));
    assert_eq!(json_page.apply(cx).as_deref(), Some("设置已应用"));
    assert_eq!(
        json_page.raw_application(
            cx,
            "idea.settings.editor.code.smart-keys.json.insert_missing_comma_on_enter"
        ),
        Some(json!(false))
    );
    json_page.cleanup();
}

#[gpui_kit::test]
fn smart_keys_markdown_and_html_pages_controls_apply_and_geometry(cx: &mut TestAppContext) {
    let markdown = SettingsHarness::open(cx, "editor.code.smart-keys.markdown", 884., 692.);
    markdown.update_window(cx, |window, cx, _h| {
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-editor-code-smart-keys-markdown-page")
                .is_some()
        );
        assert_eq!(
            window
                .find("settings-smartkeys-reformat_table_when_typing")
                .label(),
            Some("未勾选")
        );
        assert_eq!(
            window
                .find("settings-smartkeys-insert_html_line_break_inside_tables")
                .label(),
            Some("已勾选")
        );
        assert_eq!(
            window.find("settings-smartkeys-list_numbering").label(),
            Some("按顺序")
        );
    });
    markdown.click(cx, "settings-smartkeys-reformat_table_when_typing");
    markdown.click(cx, "settings-smartkeys-list_numbering");
    assert!(markdown.exists(cx, "settings-smartkeys-list_numbering-option-all_ones"));
    markdown.click(cx, "settings-smartkeys-list_numbering-option-all_ones");
    assert_eq!(
        markdown
            .label(cx, "settings-smartkeys-list_numbering")
            .as_deref(),
        Some("使用 '1.'")
    );
    markdown.click(cx, "settings-smartkeys-emphasis_style-underscores");
    assert_eq!(markdown.apply(cx).as_deref(), Some("设置已应用"));
    assert_eq!(
        markdown.raw_application(
            cx,
            "idea.settings.editor.code.smart-keys.markdown.reformat_table_when_typing"
        ),
        Some(json!(true))
    );
    assert_eq!(
        markdown.raw_application(
            cx,
            "idea.settings.editor.code.smart-keys.markdown.list_numbering"
        ),
        Some(json!("all_ones"))
    );
    assert_eq!(
        markdown.raw_application(
            cx,
            "idea.settings.editor.code.smart-keys.markdown.emphasis_style"
        ),
        Some(json!("underscores"))
    );
    markdown.cleanup();

    let html = SettingsHarness::open(cx, "editor.code.smart-keys.html-css", 884., 692.);
    html.update_window(cx, |window, cx, _h| {
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-editor-code-smart-keys-html-css-page")
                .is_some()
        );
        assert!(
            window
                .try_find("settings-smartkeys-group-XML/HTML")
                .is_some()
        );
        assert!(window.try_find("settings-smartkeys-group-CSS").is_some());
        assert_eq!(
            window
                .find("settings-smartkeys-simultaneous_tags_editing")
                .label(),
            Some("已勾选")
        );
    });
    html.click(cx, "settings-smartkeys-simultaneous_tags_editing");
    assert!(html.dirty(cx));
    assert_eq!(html.apply(cx).as_deref(), Some("设置已应用"));
    assert_eq!(
        html.raw_application(
            cx,
            "idea.settings.editor.code.smart-keys.html-css.simultaneous_tags_editing"
        ),
        Some(json!(false))
    );
    html.cleanup();
}
