use super::support::SettingsHarness;
use gpui_kit::TestAppContext;
use keyide_platform::serde_json::json;
use keyide_platform::settings::SettingScope;

const PAGE: &str = "editor.code-editing";
const SCREEN_READERS: &str = "idea.settings.accessibility.support_screen_readers";
const QUICK_DOC: &str = "show_quick_doc_on_hover";
const NEXT_ERROR: &str = "next_error_action_goes_to_errors_first";
const TOOLTIP: &str = "tooltips_delay_ms";
const STRIPE: &str = "error_stripe_mark_min_height";
const REPARSE: &str = "autoreparse_delay";

fn id(field: &str) -> String {
    format!("settings-editor-code-editing-{field}")
}

fn key(field: &str) -> String {
    format!("idea.settings.{PAGE}.{field}")
}

fn enter(h: &SettingsHarness, cx: &mut TestAppContext, field: &str, keys: &str) {
    h.click(cx, &id(field));
    cx.simulate_keystrokes(h.handle, &format!("ctrl-a backspace {keys}"));
    h.render(cx);
}

fn assert_checkbox(h: &SettingsHarness, cx: &mut TestAppContext, field: &str, checked: bool) {
    let label = if checked { "已勾选" } else { "未勾选" };
    assert_eq!(h.label(cx, &id(field)).as_deref(), Some(label), "{field}");
}

fn assert_rename(h: &SettingsHarness, cx: &mut TestAppContext, inplace: bool) {
    for (field, selected) in [("rename-inplace", inplace), ("rename-dialog", !inplace)] {
        let label = if selected { "已选择" } else { "未选择" };
        assert_eq!(h.label(cx, &id(field)).as_deref(), Some(label));
    }
}

#[gpui_kit::test]
fn code_editing_options_apply_and_restore_real_application_preferences(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE, 884., 860.);
    let checkboxes = [
        ("highlight_braces", true),
        ("highlight_scope", false),
        ("highlight_identifier_under_caret", true),
        ("preselect_rename", true),
        ("show_inline_dialog", true),
        ("suppress_warnings", true),
    ];
    for (field, default) in checkboxes {
        assert_checkbox(&h, cx, field, default);
    }
    assert_rename(&h, cx, true);
    assert!(!h.dirty(cx));
    h.click(cx, &id("rename-dialog"));
    assert_rename(&h, cx, false);
    assert!(h.dirty(cx));
    h.click(cx, &id("rename-inplace"));
    assert!(!h.dirty(cx));

    h.click(cx, &id(NEXT_ERROR));
    let important = h.label(cx, &id("next-error-option-errors")).unwrap();
    let all = h.label(cx, &id("next-error-option-all")).unwrap();
    assert_ne!(important, all);
    assert_eq!(
        h.label(cx, &id(NEXT_ERROR)).as_deref(),
        Some(important.as_str())
    );
    h.click(cx, &id("menu-backdrop"));
    assert!(!h.exists(cx, &id("next-error-menu")));
    assert!(!h.dirty(cx));

    h.click(cx, &id("rename-dialog"));
    for (field, default) in checkboxes {
        h.click(cx, &id(field));
        assert_checkbox(&h, cx, field, !default);
        assert_eq!(h.raw_application(cx, &key(field)), None);
    }
    h.click(cx, &id(NEXT_ERROR));
    h.click(cx, &id("next-error-option-all"));
    assert_eq!(h.label(cx, &id(NEXT_ERROR)).as_deref(), Some(all.as_str()));
    assert!(!h.exists(cx, &id("next-error-menu")));
    h.apply(cx);
    assert!(!h.dirty(cx));
    for (field, default) in checkboxes {
        assert_eq!(h.raw_application(cx, &key(field)), Some(json!(!default)));
        assert_eq!(h.raw_project(cx, &key(field)), None);
    }
    assert_eq!(
        h.raw_application(cx, &key("rename_variables_inplace")),
        Some(json!(false))
    );
    assert_eq!(h.raw_application(cx, &key(NEXT_ERROR)), Some(json!(false)));
    assert_eq!(h.raw_application(cx, &key(QUICK_DOC)), None);

    let reopened = h.open_again(cx);
    assert_rename(&reopened, cx, false);
    assert_checkbox(&reopened, cx, "suppress_warnings", false);
    assert_eq!(
        reopened.label(cx, &id(NEXT_ERROR)).as_deref(),
        Some(all.as_str())
    );
    reopened.click(cx, &id("rename-inplace"));
    reopened.click(cx, &id("suppress_warnings"));
    reopened.click(cx, &id(NEXT_ERROR));
    reopened.discard(cx);
    assert_rename(&reopened, cx, false);
    assert_checkbox(&reopened, cx, "suppress_warnings", false);
    assert!(!reopened.exists(cx, &id("next-error-menu")));
    assert!(!reopened.dirty(cx));
    h.cleanup();
}

#[gpui_kit::test]
fn code_editing_screen_reader_mask_never_saves_the_disabled_quick_doc_value(
    cx: &mut TestAppContext,
) {
    let h = SettingsHarness::open(cx, PAGE, 884., 860.);
    let quick_doc = key(QUICK_DOC);
    let link = id("quick-doc-sr-link");
    assert_checkbox(&h, cx, QUICK_DOC, true);
    assert!(!h.exists(cx, &link));
    h.write_raw_application(cx, &quick_doc, json!(true));

    // A pending quick-doc edit is replaced by the newly effective saved value,
    // but another checkbox's pending edit must survive the change.
    h.click(cx, &id(QUICK_DOC));
    h.click(cx, &id("highlight_scope"));
    h.write_raw_application(cx, SCREEN_READERS, json!(true));
    h.render(cx);
    assert_checkbox(&h, cx, QUICK_DOC, false);
    assert_checkbox(&h, cx, "highlight_scope", true);
    assert!(h.exists(cx, &link));
    h.apply(cx);
    assert_eq!(h.raw_application(cx, &quick_doc), Some(json!(true)));
    assert_eq!(
        h.raw_application(cx, &key("highlight_scope")),
        Some(json!(true))
    );
    h.click(cx, &id(QUICK_DOC));
    assert_checkbox(&h, cx, QUICK_DOC, false);
    assert!(!h.dirty(cx));

    h.click(cx, &link);
    h.update_window(cx, |_, cx, h| {
        assert_eq!(h.view.read(cx).selected_page(), "accessibility")
    });
    h.select_page(cx, PAGE);
    h.write_raw_application(cx, SCREEN_READERS, json!(false));
    h.render(cx);
    assert!(!h.exists(cx, &link));
    assert_checkbox(&h, cx, QUICK_DOC, true);
    h.click(cx, &id(QUICK_DOC));
    h.apply(cx);
    assert_eq!(h.raw_application(cx, &quick_doc), Some(json!(false)));
    h.write_raw_application(cx, SCREEN_READERS, json!(true));
    h.write_raw_application(cx, &quick_doc, json!(true));
    h.render(cx);
    assert_checkbox(&h, cx, QUICK_DOC, false);
    h.write_raw_application(cx, SCREEN_READERS, json!(false));
    h.render(cx);
    assert_checkbox(&h, cx, QUICK_DOC, true);
    assert!(!h.dirty(cx));
    h.cleanup();
}

#[gpui_kit::test]
fn code_editing_numeric_input_blocks_apply_and_clamps_legacy_tooltip_values(
    cx: &mut TestAppContext,
) {
    let h = SettingsHarness::open(cx, PAGE, 884., 860.);
    h.update_window(cx, |_, cx, _| {
        let app = keyide_ui::api::host::host_application(cx).unwrap();
        let service = app.settings_service();
        for (field, value) in [(STRIPE, 2), (REPARSE, 300), (TOOLTIP, 500)] {
            assert_eq!(service.get_raw(&key(field)).unwrap(), json!(value));
        }
        for (field, invalid) in [
            (STRIPE, json!(2147483648_i64)),
            (REPARSE, json!(1.5)),
            (TOOLTIP, json!("500")),
            ("suppress_warnings", json!(1)),
        ] {
            assert!(
                service
                    .set_raw(&key(field), SettingScope::Application, invalid)
                    .is_err()
            );
        }
    });
    h.click(cx, &id("highlight_scope"));
    for (field, keys, message) in [
        (STRIPE, "2 1 4 7 4 8 3 6 4 8", "请输入数字"),
        (STRIPE, "", "请输入数字"),
        (REPARSE, "x", "请输入数字"),
        (TOOLTIP, "0", "请输入 1 到 5000 的数字"),
        (TOOLTIP, "5 0 0 1", "请输入 1 到 5000 的数字"),
    ] {
        enter(&h, cx, field, keys);
        assert_eq!(h.apply(cx).as_deref(), Some(message));
        assert!(h.dirty(cx));
        assert_eq!(h.raw_application(cx, &key("highlight_scope")), None);
        assert_eq!(h.raw_application(cx, &key(field)), None);
        h.update_window(cx, |_, cx, h| {
            assert_eq!(h.view.read(cx).selected_page(), PAGE)
        });
        // Restore this working input without discarding the other pending checkbox.
        let default_keys = match field {
            STRIPE => "2",
            REPARSE => "3 0 0",
            _ => "5 0 0",
        };
        enter(&h, cx, field, default_keys);
    }
    enter(&h, cx, STRIPE, "0");
    enter(&h, cx, REPARSE, "0");
    enter(&h, cx, TOOLTIP, "1");
    h.apply(cx);
    assert!(!h.dirty(cx));
    for (field, value) in [(STRIPE, 0), (REPARSE, 0), (TOOLTIP, 1)] {
        assert_eq!(h.raw_application(cx, &key(field)), Some(json!(value)));
        assert_eq!(h.raw_project(cx, &key(field)), None);
    }
    enter(&h, cx, TOOLTIP, "5 0 0 0");
    h.apply(cx);
    assert_eq!(h.raw_application(cx, &key(TOOLTIP)), Some(json!(5000)));

    h.write_raw_application(cx, &key(STRIPE), json!(i32::MIN));
    h.write_raw_application(cx, &key(TOOLTIP), json!(99999));
    let reopened = h.open_again(cx);
    enter(&reopened, cx, TOOLTIP, "5 0 0 0");
    assert!(
        !reopened.dirty(cx),
        "legacy value is capped for display without creating a draft"
    );
    enter(&reopened, cx, TOOLTIP, "1");
    reopened.discard(cx);
    assert!(!reopened.dirty(cx));
    reopened.click(cx, &id("highlight_scope"));
    reopened.apply(cx);
    assert_eq!(
        reopened.raw_application(cx, &key(STRIPE)),
        Some(json!(i32::MIN))
    );
    assert_eq!(
        reopened.raw_application(cx, &key(TOOLTIP)),
        Some(json!(99999))
    );
    h.cleanup();
}
