use super::support::SettingsHarness;
use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;
use keyide_platform::serde_json::json;
use keyide_platform::settings::SettingScope;

const PAGE: &str = "editor.general.tabs";

fn id(field: &str) -> String {
    format!("settings-editor-general-tabs-{field}")
}

fn key(field: &str) -> String {
    format!("idea.settings.{PAGE}.{field}")
}

fn click(h: &SettingsHarness, cx: &mut TestAppContext, field: &str) {
    h.click(cx, &id(field));
}

fn select(h: &SettingsHarness, cx: &mut TestAppContext, combo: &str, option: &str) {
    click(h, cx, combo);
    let option = id(&format!("{combo}-option-{option}"));
    let label = h.label(cx, &option).expect("combo option is visible");
    h.click(cx, &option);
    assert_eq!(h.label(cx, &id(combo)).as_deref(), Some(label.as_str()));
}

fn assert_label(h: &SettingsHarness, cx: &mut TestAppContext, field: &str, expected: &str) {
    assert_eq!(
        h.label(cx, &id(field)).as_deref(),
        Some(expected),
        "{field}"
    );
}

fn enter_limit(h: &SettingsHarness, cx: &mut TestAppContext, keystrokes: &str) {
    click(h, cx, "tab-limit");
    cx.simulate_keystrokes(h.handle, &format!("ctrl-a backspace {keystrokes}"));
    h.render(cx);
}

#[gpui_kit::test]
fn editor_tabs_link_drafts_to_placement_and_keep_disabled_edits(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE, 1040., 1120.);
    h.update_window(cx, |window, _, _| {
        let bounds = |field| window.find(id(field)).bounds();
        for (from, to, spacing) in [
            ("order-header", "opening-header", 107.),
            ("opening-header", "closing-header", 116.),
            ("close-unchanged", "close-unused", 29.),
            ("activate-left", "activate-right", 29.),
        ] {
            assert_eq!(
                f32::from(bounds(to).origin.y - bounds(from).origin.y),
                spacing
            );
        }
        let limit = bounds("tab-limit");
        assert_eq!(f32::from(limit.size.width), 44.);
        assert_eq!(f32::from(limit.size.height), 28.);
    });
    assert!(!h.exists(cx, "settings-generic-page-editor.general.tabs"));
    assert!(!h.dirty(cx));
    assert_label(&h, cx, "one-row", "已选择");
    assert_label(&h, cx, "scroll-panel", "已选择");
    assert_label(&h, cx, "show-file-extension", "已勾选");
    assert_label(&h, cx, "close-unused", "已选择");
    assert_label(&h, cx, "activate-left", "已选择");

    click(&h, cx, "placement");
    assert!(h.exists(cx, &id("placement-option-bottom")));
    click(&h, cx, "menu-backdrop");
    assert!(!h.exists(cx, &id("placement-menu")));
    assert!(!h.dirty(cx));

    select(&h, cx, "placement", "left");
    click(&h, cx, "multiple-rows");
    click(&h, cx, "pinned-separate-row");
    assert_label(&h, cx, "one-row", "已选择");
    assert_label(&h, cx, "pinned-separate-row", "未勾选");
    select(&h, cx, "placement", "bottom");
    click(&h, cx, "squeeze-tabs");
    click(&h, cx, "multiple-rows");
    click(&h, cx, "scroll-panel");
    assert_label(&h, cx, "squeeze-tabs", "已选择");
    click(&h, cx, "one-row");
    assert_label(&h, cx, "squeeze-tabs", "已选择");
    click(&h, cx, "pinned-separate-row");
    click(&h, cx, "show-file-extension");

    select(&h, cx, "placement", "none");
    click(&h, cx, "show-file-extension");
    assert_label(&h, cx, "show-file-extension", "未勾选");
    click(&h, cx, "close-button");
    assert!(!h.exists(cx, &id("close-button-menu")));
    for field in ["open-at-end", "preview-tab", "close-unchanged"] {
        click(&h, cx, field);
    }
    assert_eq!(h.raw_application(cx, &key("editor_tab_placement")), None);
    h.apply(cx);
    assert!(!h.dirty(cx));
    for (field, expected) in [
        ("editor_tab_placement", Some(json!("none"))),
        ("hide_tabs_if_needed", Some(json!(false))),
        ("show_pinned_tabs_in_a_separate_row", Some(json!(true))),
        ("hide_known_extension_in_tabs", Some(json!(true))),
        ("open_tabs_at_the_end", Some(json!(true))),
        ("open_in_preview_tab_if_possible", Some(json!(true))),
        ("close_non_modified_files_first", Some(json!(true))),
        ("scroll_tab_layout_in_editor", None),
        ("show_close_button", None),
        ("editor_tab_limit", None),
    ] {
        assert_eq!(h.raw_application(cx, &key(field)), expected, "{field}");
    }
    assert_eq!(h.raw_project(cx, &key("editor_tab_placement")), None);

    let reopened = h.open_again(cx);
    assert_label(&reopened, cx, "close-unchanged", "已选择");
    select(&reopened, cx, "placement", "top");
    click(&reopened, cx, "show-file-extension");
    assert_label(&reopened, cx, "show-file-extension", "已勾选");
    click(&reopened, cx, "placement");
    reopened.discard(cx);
    assert!(!reopened.dirty(cx));
    assert!(!reopened.exists(cx, &id("placement-menu")));
    assert_label(&reopened, cx, "show-file-extension", "未勾选");
    click(&reopened, cx, "close-button");
    assert!(!reopened.exists(cx, &id("close-button-menu")));
    h.cleanup();
}

#[gpui_kit::test]
fn editor_tabs_limit_validation_blocks_the_application_transaction(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE, 1040., 1120.);
    enter_limit(&h, cx, "0 3 0");
    assert!(
        !h.dirty(cx),
        "equivalent integer text must not change the default of 30"
    );
    click(&h, cx, "preview-tab");
    for (text, message) in [
        ("", "请输入数字"),
        ("x", "请输入数字"),
        ("0", "请输入 1 到 100 的数字"),
        ("1 0 1", "请输入 1 到 100 的数字"),
    ] {
        enter_limit(&h, cx, text);
        assert_eq!(h.apply(cx).as_deref(), Some(message));
        assert!(h.dirty(cx));
        assert_eq!(h.raw_application(cx, &key("editor_tab_limit")), None);
        assert_eq!(
            h.raw_application(cx, &key("open_in_preview_tab_if_possible")),
            None
        );
    }
    for (text, limit) in [("1", 1), ("1 0 0", 100)] {
        enter_limit(&h, cx, text);
        h.apply(cx);
        assert!(!h.dirty(cx));
        assert_eq!(
            h.raw_application(cx, &key("editor_tab_limit")),
            Some(json!(limit))
        );
    }
    assert_eq!(
        h.raw_application(cx, &key("open_in_preview_tab_if_possible")),
        Some(json!(true))
    );
    enter_limit(&h, cx, "x");
    h.discard(cx);
    assert!(!h.dirty(cx));
    assert_eq!(
        h.raw_application(cx, &key("editor_tab_limit")),
        Some(json!(100))
    );

    h.update_window(cx, |_, cx, _| {
        let app = keyide_ui::api::host::host_application(cx).unwrap();
        for (field, invalid) in [
            ("editor_tab_limit", json!("30")),
            ("editor_tab_limit", json!(1.5)),
            ("editor_tab_limit", json!(0)),
            ("editor_tab_limit", json!(101)),
            ("editor_tab_placement", json!("center")),
            ("editor_tab_placement", json!(1)),
            ("show_close_button", json!("true")),
        ] {
            assert!(
                app.settings_service()
                    .set_raw(&key(field), SettingScope::Application, invalid)
                    .is_err(),
                "{field}"
            );
        }
    });
    h.cleanup();
}

#[gpui_kit::test]
fn editor_tabs_apply_derived_choices_without_losing_hidden_preferences(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE, 1040., 1120.);
    for (field, value) in [
        ("show_close_button", true),
        ("close_tab_button_on_the_right", false),
        ("active_right_editor_on_close", true),
        ("sort_tabs_alphabetically", true),
        ("always_keep_tabs_alphabetically_sorted", true),
    ] {
        h.write_raw_application(cx, &key(field), json!(value));
    }
    h.discard(cx);
    assert_label(&h, cx, "activate-right", "已选择");
    select(&h, cx, "close-button", "none");
    click(&h, cx, "activate-mru");
    assert_label(&h, cx, "activate-right", "未选择");
    assert_label(&h, cx, "activate-mru", "已选择");
    h.apply(cx);
    for (field, expected) in [
        ("show_close_button", false),
        ("close_tab_button_on_the_right", false),
        ("active_right_editor_on_close", false),
        ("active_mru_editor_on_close", true),
        ("always_keep_tabs_alphabetically_sorted", true),
    ] {
        assert_eq!(
            h.raw_application(cx, &key(field)),
            Some(json!(expected)),
            "{field}"
        );
    }

    let reopened = h.open_again(cx);
    assert_label(&reopened, cx, "activate-mru", "已选择");
    select(&reopened, cx, "close-button", "right");
    select(&reopened, cx, "close-button", "none");
    assert!(
        !reopened.dirty(cx),
        "a round trip through Right must not alter the hidden side"
    );
    select(&reopened, cx, "close-button", "right");
    click(&reopened, cx, "activate-left");
    click(&reopened, cx, "sort-alphabetically");
    reopened.apply(cx);
    assert!(!reopened.dirty(cx));
    for (field, expected) in [
        ("show_close_button", true),
        ("close_tab_button_on_the_right", true),
        ("active_right_editor_on_close", false),
        ("active_mru_editor_on_close", false),
        ("sort_tabs_alphabetically", false),
        ("always_keep_tabs_alphabetically_sorted", false),
    ] {
        assert_eq!(
            reopened.raw_application(cx, &key(field)),
            Some(json!(expected)),
            "{field}"
        );
    }
    h.cleanup();
}
