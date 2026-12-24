use super::support::SettingsHarness;
use gpui_kit::TestAppContext;
use keyide_platform::serde_json::json;
use keyide_platform::settings::{SettingScope, SettingsError};

const PAGE: &str = "editor.general.gutter-icons";
const CHECKBOX: &str = "settings-editor-general-gutter-icons-show_gutter_icons";
const KEY: &str = "idea.settings.editor.general.gutter-icons.show_gutter_icons";

#[gpui_kit::test]
fn gutter_icons_toggle_applies_only_on_apply_and_discard_restores_saved(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE, 884., 692.);
    assert_eq!(h.label(cx, CHECKBOX).as_deref(), Some("已勾选"));
    assert!(!h.dirty(cx));
    assert!(!h.exists(cx, "settings-scroll"));

    h.click(cx, CHECKBOX);
    assert_eq!(h.label(cx, CHECKBOX).as_deref(), Some("未勾选"));
    assert!(h.dirty(cx));
    assert_eq!(h.raw_application(cx, KEY), None);
    h.click(cx, CHECKBOX);
    assert!(!h.dirty(cx));

    h.click(cx, CHECKBOX);
    h.apply(cx);
    assert!(!h.dirty(cx));
    assert_eq!(h.raw_application(cx, KEY), Some(json!(false)));
    assert_eq!(h.raw_project(cx, KEY), None);

    let reopened = h.open_again(cx);
    assert_eq!(reopened.label(cx, CHECKBOX).as_deref(), Some("未勾选"));
    reopened.click(cx, CHECKBOX);
    assert_eq!(reopened.label(cx, CHECKBOX).as_deref(), Some("已勾选"));
    assert!(reopened.dirty(cx));
    reopened.discard(cx);
    assert_eq!(reopened.label(cx, CHECKBOX).as_deref(), Some("未勾选"));
    assert!(!reopened.dirty(cx));
    h.finish();
}

#[gpui_kit::test]
fn gutter_icons_rejects_non_booleans_and_ignores_project_overrides(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE, 884., 692.);
    h.write_raw_project(cx, KEY, json!(false));
    h.update_window(cx, |_, cx, _| {
        let app = keyide_ui::api::host::host_application(cx).unwrap();
        for value in [json!("false"), json!(0), json!(null)] {
            let result = app
                .settings_service()
                .set_raw(KEY, SettingScope::Application, value);
            assert!(matches!(result, Err(SettingsError::Validation { key, .. }) if key == KEY));
        }
    });
    let reopened = h.open_again(cx);
    assert_eq!(reopened.label(cx, CHECKBOX).as_deref(), Some("已勾选"));
    assert_eq!(reopened.raw_application(cx, KEY), None);
    h.finish();
}
