use super::support::SettingsHarness;
use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;
use keyide_platform::serde_json::json;
use keyide_platform::settings::SettingScope;
use keyide_ui::api::host::host_application;

const PAGE: &str = "editor.general.appearance";

fn id(field: &str) -> String {
    format!("settings-editor-general-appearance-{field}")
}

fn key(field: &str) -> String {
    format!("idea.settings.{PAGE}.{field}")
}

fn enter(h: &SettingsHarness, cx: &mut TestAppContext, field: &str, keys: &str) {
    h.click(cx, &id(field));
    cx.simulate_keystrokes(h.handle, &format!("ctrl-a backspace {keys}"));
    h.render(cx);
}

fn checked(h: &SettingsHarness, cx: &mut TestAppContext, field: &str) -> bool {
    match h.label(cx, &id(field)).as_deref() {
        Some("已勾选") => true,
        Some("未勾选") => false,
        label => panic!("Unexpected checkbox state for {field}: {label:?}"),
    }
}

#[gpui_kit::test]
fn appearance_applies_disabled_child_drafts_and_reopens(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE, 884., 1120.);
    assert!(checked(&h, cx, "blink_caret"));
    assert!(!checked(&h, cx, "smooth_caret_blinking"));
    assert!(!checked(&h, cx, "smooth_caret_movement"));
    assert!(checked(&h, cx, "show_line_numbers"));
    assert!(!checked(&h, cx, "show_whitespaces"));
    assert!(checked(&h, cx, "leading_whitespaces"));
    assert!(checked(&h, cx, "tag_tree_highlighting"));
    assert!(!h.dirty(cx));

    h.click(cx, &id("leading_whitespaces"));
    assert!(checked(&h, cx, "leading_whitespaces"));
    h.click(cx, &id("show_whitespaces"));
    h.click(cx, &id("leading_whitespaces"));
    h.click(cx, &id("show_whitespaces"));
    h.click(cx, &id("leading_whitespaces"));
    assert!(!checked(&h, cx, "leading_whitespaces"));

    h.click(cx, &id("smooth_caret_blinking"));
    h.click(cx, &id("blink_caret"));
    h.click(cx, &id("smooth_caret_blinking"));
    assert!(checked(&h, cx, "smooth_caret_blinking"));
    h.click(cx, &id("blink_period_ms"));
    cx.simulate_keystrokes(h.handle, "up");
    h.render(cx);

    h.click(cx, &id("caret_easing"));
    let gliding = h.label(cx, &id("caret_easing-option-gliding")).unwrap();
    h.click(cx, &id("caret_easing-option-gliding"));
    h.click(cx, &id("show_line_numbers"));
    h.click(cx, &id("line_numeration"));
    let relative = h.label(cx, &id("line_numeration-option-relative")).unwrap();
    h.click(cx, &id("line_numeration-option-relative"));
    h.click(cx, &id("tag_tree_highlighting_levels-up"));
    h.click(cx, &id("tag_tree_highlighting_opacity-up"));
    h.click(cx, &id("tag_tree_highlighting"));
    h.click(cx, &id("tag_tree_highlighting_levels-up"));
    h.click(cx, &id("tag_tree_highlighting_opacity-up"));
    assert!(h.dirty(cx));
    assert_eq!(h.raw_application(cx, &key("caret_easing")), None);
    h.apply(cx);
    assert!(!h.dirty(cx));

    for (field, value) in [
        ("blink_caret", Some(json!(false))),
        ("blink_period_ms", None),
        ("smooth_caret_blinking", Some(json!(true))),
        ("smooth_caret_movement", None),
        ("caret_easing", Some(json!("gliding"))),
        ("show_line_numbers", Some(json!(false))),
        ("line_numeration", Some(json!("relative"))),
        ("show_whitespaces", None),
        ("leading_whitespaces", Some(json!(false))),
        ("inner_whitespaces", None),
        ("tag_tree_highlighting", Some(json!(false))),
        ("tag_tree_highlighting_levels", Some(json!(7))),
        ("tag_tree_highlighting_opacity", Some(json!(15))),
    ] {
        assert_eq!(h.raw_application(cx, &key(field)), value, "{field}");
        assert_eq!(h.raw_project(cx, &key(field)), None, "{field}");
    }

    let reopened = h.open_again(cx);
    assert!(!checked(&reopened, cx, "blink_caret"));
    assert!(checked(&reopened, cx, "smooth_caret_blinking"));
    assert!(!checked(&reopened, cx, "leading_whitespaces"));
    assert!(!checked(&reopened, cx, "tag_tree_highlighting"));
    assert_eq!(
        reopened.label(cx, &id("caret_easing")).as_deref(),
        Some(gliding.as_str())
    );
    assert_eq!(
        reopened.label(cx, &id("line_numeration")).as_deref(),
        Some(relative.as_str())
    );
    reopened.click(cx, &id("tag_tree_highlighting"));
    reopened.click(cx, &id("tag_tree_highlighting_opacity-up"));
    reopened.click(cx, &id("caret_easing"));
    reopened.discard(cx);
    assert!(!reopened.exists(cx, &id("caret_easing-menu")));
    assert!(!checked(&reopened, cx, "tag_tree_highlighting"));
    assert!(!reopened.dirty(cx));
    assert_eq!(
        reopened.raw_application(cx, &key("tag_tree_highlighting_opacity")),
        Some(json!(15))
    );
    h.cleanup();
}

#[gpui_kit::test]
fn appearance_validates_and_steps_the_blink_period(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE, 884., 692.);
    let field = "blink_period_ms";
    for input in ["", "x", "9", "1 5 0 1"] {
        enter(&h, cx, field, input);
        assert!(h.apply(cx).is_some(), "accepted invalid input {input:?}");
        assert!(h.dirty(cx));
        assert_eq!(h.raw_application(cx, &key(field)), None);
    }
    enter(&h, cx, field, "1 0");
    h.apply(cx);
    assert_eq!(h.raw_application(cx, &key(field)), Some(json!(10)));
    enter(&h, cx, field, "1 4 5 5");
    cx.simulate_keystrokes(h.handle, "up");
    h.render(cx);
    h.apply(cx);
    assert_eq!(h.raw_application(cx, &key(field)), Some(json!(1500)));
    h.click(cx, &id(field));
    cx.simulate_keystrokes(h.handle, "down");
    h.render(cx);
    h.apply(cx);
    assert_eq!(h.raw_application(cx, &key(field)), Some(json!(1400)));

    h.write_raw_application(cx, &key(field), json!(5));
    let reopened = h.open_again(cx);
    assert!(!reopened.dirty(cx));
    reopened.click(cx, &id(field));
    cx.simulate_keystrokes(reopened.handle, "up");
    reopened.render(cx);
    reopened.apply(cx);
    assert_eq!(reopened.raw_application(cx, &key(field)), Some(json!(110)));

    h.update_window(cx, |_, cx, _| {
        let app = host_application(cx).unwrap();
        for (field, bad) in [
            ("blink_period_ms", json!("500")),
            ("caret_easing", json!("bounce")),
            ("line_numeration", json!("other")),
            ("tag_tree_highlighting_levels", json!(51)),
            ("tag_tree_highlighting_opacity", json!(101)),
        ] {
            assert!(
                app.settings_service()
                    .set_raw(&key(field), SettingScope::Application, bad)
                    .is_err(),
                "{field}"
            );
        }
    });
    h.cleanup();
}

#[gpui_kit::test]
fn appearance_menus_escape_and_reader_link_navigate(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE, 884., 1120.);
    h.update_window(cx, |window, _, h| {
        assert!(window.try_find("settings-scroll").is_some());
        h.assert_geometry(
            window,
            &[
                (&id("page"), (0., 0., 582., 968.)),
                (&id("blink_period_ms"), (167., 29., 55., 28.)),
                (&id("caret_easing"), (232., 156., 89., 28.)),
                (&id("line_numeration"), (177., 274., 97., 28.)),
                (&id("leading_whitespaces"), (48., 537., 16., 16.)),
                (&id("tag_tree_highlighting_levels"), (162., 740., 82., 28.)),
                (&id("tag_tree_highlighting_opacity"), (162., 780., 82., 28.)),
            ],
        );
    });
    h.click(cx, &id("caret_easing"));
    assert!(h.exists(cx, &id("caret_easing-option-gliding")));
    cx.simulate_keystrokes(h.handle, "escape");
    h.render(cx);
    assert!(!h.exists(cx, &id("caret_easing-menu")));
    h.click(cx, &id("line_numeration"));
    assert!(h.exists(cx, &id("line_numeration-option-hybrid")));
    cx.simulate_keystrokes(h.handle, "escape");
    h.render(cx);
    assert!(!h.exists(cx, &id("line_numeration-menu")));
    h.click(cx, &id("caret_easing"));
    h.click(cx, &id("menu-backdrop"));
    assert!(!h.exists(cx, &id("caret_easing-menu")));
    assert!(!h.dirty(cx));

    h.click(cx, &id("reader-mode-prefix"));
    h.update_window(cx, |_, cx, h| {
        assert_eq!(h.view.read(cx).selected_page(), PAGE)
    });
    h.click(cx, &id("reader-mode-link"));
    h.update_window(cx, |_, cx, h| {
        assert_eq!(h.view.read(cx).selected_page(), "editor.reader-mode")
    });
    h.cleanup();
}

#[gpui_kit::test]
fn appearance_hides_bundled_xml_rows_without_clearing_preferences(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE, 884., 1120.);
    h.write_raw_application(cx, &key("tag_tree_highlighting_levels"), json!(50));
    h.write_raw_application(cx, &key("tag_tree_highlighting_opacity"), json!(0));
    cx.update(|cx| {
        host_application(cx)
            .unwrap()
            .set_plugin_enabled("com.intellij.xml", false)
            .unwrap()
    });
    let disabled = h.open_again(cx);
    assert!(!disabled.exists(cx, &id("tag_tree_highlighting")));
    assert!(!disabled.exists(cx, &id("tag_tree_highlighting_levels")));
    assert!(!disabled.exists(cx, &id("tag_tree_highlighting_opacity")));
    assert_eq!(
        disabled.raw_application(cx, &key("tag_tree_highlighting_levels")),
        Some(json!(50))
    );
    assert_eq!(
        disabled.raw_application(cx, &key("tag_tree_highlighting_opacity")),
        Some(json!(0))
    );

    cx.update(|cx| {
        host_application(cx)
            .unwrap()
            .set_plugin_enabled("com.intellij.xml", true)
            .unwrap()
    });
    let enabled = h.open_again(cx);
    assert!(checked(&enabled, cx, "tag_tree_highlighting"));
    enabled.click(cx, &id("tag_tree_highlighting_levels-up"));
    enabled.click(cx, &id("tag_tree_highlighting_opacity-down"));
    assert!(!enabled.dirty(cx));
    enabled.click(cx, &id("tag_tree_highlighting_levels-down"));
    enabled.click(cx, &id("tag_tree_highlighting_opacity-up"));
    enabled.apply(cx);
    assert_eq!(
        enabled.raw_application(cx, &key("tag_tree_highlighting_levels")),
        Some(json!(49))
    );
    assert_eq!(
        enabled.raw_application(cx, &key("tag_tree_highlighting_opacity")),
        Some(json!(5))
    );
    h.cleanup();
}
