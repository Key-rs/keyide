use super::support::SettingsHarness;
use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;
use keyide_platform::serde_json::{Value, json};
use keyide_platform::settings::SettingScope;

const PAGE: &str = "editor.code.completion.popup";

fn id(field: &str) -> String {
    format!("settings-editor-code-completion-popup-{field}")
}

fn key(field: &str) -> String {
    format!("idea.settings.{PAGE}.{field}")
}

fn enter(h: &SettingsHarness, cx: &mut TestAppContext, field: &str, text: &str) {
    h.click(cx, &id(field));
    cx.simulate_keystrokes(h.handle, &format!("ctrl-a backspace {text}"));
    h.render(cx);
}

#[gpui_kit::test]
fn completion_popup_links_drafts_and_persists_only_changes(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE, 884., 800.);
    let check = |cx: &mut TestAppContext, field, label| {
        assert_eq!(h.label(cx, &id(field)).as_deref(), Some(label), "{field}");
    };
    check(cx, "match-case", "已勾选");
    check(cx, "first-letter", "已选择");
    check(cx, "show_suggestions_as_you_type", "已勾选");
    check(cx, "autopopup_javadoc_info", "未勾选");
    h.update_window(cx, |window, _, h| {
        h.assert_geometry(
            window,
            &[
                (&id("match-case"), (0., 37., 16., 16.)),
                (&id("first-letter"), (109., 37., 16., 16.)),
                (&id("javadoc_info_delay_ms"), (231., 236., 44., 28.)),
                (&id("html-title"), (0., 490., 582., 18.)),
                (&id("parameter_info_delay_ms"), (255., 626., 44., 28.)),
            ],
        );
    });
    h.click(cx, &id("match-case"));
    h.click(cx, &id("all-letters"));
    check(cx, "first-letter", "已选择");
    h.click(cx, &id("match-case"));
    assert!(!h.dirty(cx));
    h.click(cx, &id("all-letters"));
    h.click(cx, &id("match-case"));
    h.click(cx, &id("match-case"));
    check(cx, "all-letters", "已选择");
    h.click(cx, &id("select_autopopup_by_chars"));
    h.click(cx, &id("show_suggestions_as_you_type"));
    h.click(cx, &id("select_autopopup_by_chars"));
    check(cx, "select_autopopup_by_chars", "已勾选");
    h.click(cx, &id("command_completion_enabled"));
    h.click(cx, &id("command_completion_show_group"));
    check(cx, "command_completion_show_group", "已勾选");
    h.click(cx, &id("html_auto_popup_tag_completion_on_typing"));
    assert_eq!(h.raw_application(cx, &key("case_sensitive")), None);
    h.apply(cx);
    assert!(!h.dirty(cx));
    for (field, expected) in [
        ("case_sensitive", Some(json!("all"))),
        ("show_suggestions_as_you_type", Some(json!(false))),
        ("select_autopopup_by_chars", Some(json!(true))),
        ("command_completion_enabled", Some(json!(false))),
        ("command_completion_show_group", None),
        (
            "html_auto_popup_tag_completion_on_typing",
            Some(json!(false)),
        ),
        ("autopopup_parameter_info", None),
    ] {
        assert_eq!(h.raw_application(cx, &key(field)), expected, "{field}");
    }
    let reopened = h.open_again(cx);
    assert_eq!(
        reopened.label(cx, &id("all-letters")).as_deref(),
        Some("已选择")
    );
    reopened.click(cx, &id("first-letter"));
    reopened.discard(cx);
    assert_eq!(
        reopened.label(cx, &id("all-letters")).as_deref(),
        Some("已选择")
    );
    reopened.click(cx, &id("excluded-classes"));
    reopened.update_window(cx, |_, cx, h| {
        assert_eq!(h.view.read(cx).selected_page(), "editor.general.import");
    });
    h.cleanup();
}

#[gpui_kit::test]
fn completion_popup_delays_reject_invalid_input_and_accept_both_boundaries(
    cx: &mut TestAppContext,
) {
    let h = SettingsHarness::open(cx, PAGE, 884., 820.);
    h.click(cx, &id("autopopup_javadoc_info"));
    for (input, expected) in [
        ("", "请输入数字"),
        ("x", "请输入数字"),
        ("5 0 0 1", "请输入 0 到 5000 的数字"),
    ] {
        enter(&h, cx, "javadoc_info_delay_ms", input);
        assert_eq!(h.apply(cx).as_deref(), Some(expected));
        assert!(h.dirty(cx));
        assert_eq!(h.raw_application(cx, &key("autopopup_javadoc_info")), None);
    }
    enter(&h, cx, "javadoc_info_delay_ms", "0");
    enter(&h, cx, "parameter_info_delay_ms", "5 0 0 0");
    h.apply(cx);
    assert!(!h.dirty(cx));
    assert_eq!(
        h.raw_application(cx, &key("javadoc_info_delay_ms")),
        Some(json!(0))
    );
    assert_eq!(
        h.raw_application(cx, &key("parameter_info_delay_ms")),
        Some(json!(5000))
    );
    h.click(cx, &id("parameter_info_delay_ms"));
    cx.simulate_keystrokes(h.handle, "down");
    h.render(cx);
    h.apply(cx);
    assert_eq!(
        h.raw_application(cx, &key("parameter_info_delay_ms")),
        Some(json!(4900))
    );
    h.update_window(cx, |_, cx, _| {
        let app = keyide_ui::api::host::host_application(cx).unwrap();
        for (field, invalid) in [
            ("javadoc_info_delay_ms", json!(-1)),
            ("parameter_info_delay_ms", json!(5001)),
            ("javadoc_info_delay_ms", Value::String("20".into())),
            ("case_sensitive", json!("smart")),
            ("show_suggestions_as_you_type", json!(1)),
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
