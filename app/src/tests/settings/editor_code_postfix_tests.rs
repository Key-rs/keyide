use super::support::SettingsHarness;
use gpui_kit::TestAppContext;
use keyide_platform::serde_json::json;
use keyide_platform::settings::SettingScope;

const PAGE: &str = "editor.code.postfix";
const ENABLED: &str = "enabled";
const GROUP: &str = "show_as_separate_group";
const AUTOPOPUP: &str = "templates_completion_enabled";
const SHORTCUT: &str = "shortcut";
const DISABLED: &str = "disabled_templates";

fn id(field: &str) -> String {
    format!("settings-editor-code-postfix-{field}")
}

fn key(field: &str) -> String {
    format!("idea.settings.{PAGE}.{field}")
}

#[gpui_kit::test]
fn postfix_draft_linkage_apply_reopen_and_discard(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE, 884., 692.);
    assert_eq!(h.label(cx, &id(ENABLED)).as_deref(), Some("已勾选"));
    assert_eq!(h.label(cx, &id(GROUP)).as_deref(), Some("已勾选"));
    assert_eq!(h.label(cx, &id(SHORTCUT)).as_deref(), Some("Tab"));
    assert_eq!(
        h.label(cx, &id("empty")).as_deref(),
        Some("没有可用的后缀模板。")
    );
    assert!(!h.exists(cx, &id(AUTOPOPUP)));
    assert!(!h.dirty(cx));
    h.update_window(cx, |window, _, h| {
        h.assert_geometry(
            window,
            &[
                (&id(ENABLED), (4., 6., 16., 16.)),
                (&id(GROUP), (28., 35., 16., 16.)),
                (&id(SHORTCUT), (141., 64., 86., 28.)),
            ],
        );
    });

    h.click(cx, &id(SHORTCUT));
    assert!(h.exists(cx, &id("shortcut-menu")));
    h.click(cx, &id("shortcut-dismiss"));
    assert!(!h.exists(cx, &id("shortcut-menu")));
    assert!(!h.dirty(cx));

    h.click(cx, &id(SHORTCUT));
    h.click(cx, &id("shortcut-space"));
    assert_eq!(h.label(cx, &id(SHORTCUT)).as_deref(), Some("空格"));
    h.click(cx, &id(SHORTCUT));
    h.click(cx, &id("shortcut-tab"));
    assert!(!h.dirty(cx));

    h.click(cx, &id(GROUP));
    h.click(cx, &id(SHORTCUT));
    h.click(cx, &id("shortcut-enter"));
    h.click(cx, &id(ENABLED));
    h.click(cx, &id(GROUP));
    h.click(cx, &id(SHORTCUT));
    assert_eq!(h.label(cx, &id(GROUP)).as_deref(), Some("未勾选"));
    assert_eq!(h.label(cx, &id(SHORTCUT)).as_deref(), Some("Enter"));
    assert!(!h.exists(cx, &id("shortcut-menu")));
    assert!(h.dirty(cx));
    assert_eq!(h.raw_application(cx, &key(SHORTCUT)), None);

    h.apply(cx);
    assert!(!h.dirty(cx));
    for (field, expected) in [
        (ENABLED, Some(json!(false))),
        (GROUP, Some(json!(false))),
        (SHORTCUT, Some(json!(10))),
        (AUTOPOPUP, None),
        (DISABLED, None),
    ] {
        assert_eq!(h.raw_application(cx, &key(field)), expected, "{field}");
    }
    assert_eq!(h.raw_project(cx, &key(SHORTCUT)), None);

    let reopened = h.open_again(cx);
    assert_eq!(reopened.label(cx, &id(ENABLED)).as_deref(), Some("未勾选"));
    assert_eq!(reopened.label(cx, &id(GROUP)).as_deref(), Some("未勾选"));
    assert_eq!(reopened.label(cx, &id(SHORTCUT)).as_deref(), Some("Enter"));
    reopened.click(cx, &id(ENABLED));
    reopened.click(cx, &id(GROUP));
    reopened.click(cx, &id(SHORTCUT));
    reopened.click(cx, &id("shortcut-space"));
    reopened.click(cx, &id(SHORTCUT));
    reopened.discard(cx);
    assert!(!reopened.exists(cx, &id("shortcut-menu")));
    assert!(!reopened.dirty(cx));
    assert_eq!(reopened.label(cx, &id(ENABLED)).as_deref(), Some("未勾选"));
    assert_eq!(reopened.label(cx, &id(GROUP)).as_deref(), Some("未勾选"));
    assert_eq!(reopened.label(cx, &id(SHORTCUT)).as_deref(), Some("Enter"));
    h.cleanup();
}

#[gpui_kit::test]
fn postfix_schema_and_reset_preserve_unavailable_provider_preferences(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE, 884., 692.);
    h.update_window(cx, |_, cx, _| {
        let app = keyide_ui::api::host::host_application(cx).unwrap();
        let settings = app.settings_service();
        for (field, invalid) in [
            (ENABLED, json!("false")),
            (GROUP, json!(0)),
            (AUTOPOPUP, json!(null)),
            (SHORTCUT, json!(9.5)),
            (SHORTCUT, json!("Tab")),
            (DISABLED, json!([])),
            (DISABLED, json!({"provider": "template"})),
            (DISABLED, json!({"provider": ["template", 1]})),
        ] {
            assert!(
                settings
                    .set_raw(&key(field), SettingScope::Application, invalid)
                    .is_err(),
                "{field}"
            );
        }
    });

    let disabled = json!({"unavailable-provider": ["second-template", "first-template"]});
    h.write_raw_application(cx, &key(DISABLED), disabled.clone());
    h.write_raw_application(cx, &key(AUTOPOPUP), json!(false));
    h.write_raw_application(cx, &key(SHORTCUT), json!(7));
    h.discard(cx);
    assert!(
        h.dirty(cx),
        "the unknown saved shortcut should be replaced on Apply"
    );
    assert_eq!(h.label(cx, &id(SHORTCUT)).as_deref(), Some("Tab"));
    assert_eq!(
        h.label(cx, &id("empty")).as_deref(),
        Some("没有可用的后缀模板。")
    );
    h.apply(cx);
    assert!(!h.dirty(cx));
    assert_eq!(h.raw_application(cx, &key(SHORTCUT)), Some(json!(9)));
    assert_eq!(h.raw_application(cx, &key(AUTOPOPUP)), Some(json!(false)));
    assert_eq!(h.raw_application(cx, &key(DISABLED)), Some(disabled));
    h.cleanup();
}
