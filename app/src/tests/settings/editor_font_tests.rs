use super::support::SettingsHarness;
use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;
use keyide_platform::serde_json::{Value, json};

const PAGE: &str = "editor.font";
const FONT_KEY: &str = "idea.settings.editor.font.typography";

fn edit(h: &SettingsHarness, cx: &mut TestAppContext, field: &str, keys: &str) {
    h.click(cx, &format!("settings-editor-font-{field}"));
    cx.simulate_keystrokes(h.handle, &format!("ctrl-a backspace {keys}"));
    h.render(cx);
}

#[gpui_kit::test]
fn editor_font_apply_validates_all_fields_and_inherits_to_console(cx: &mut TestAppContext) {
    let h =
        SettingsHarness::open_with_root_id(cx, PAGE, 1040., 850., "", "settings-editor-font-page");
    assert!(h.exists(cx, "settings-editor-font-preview"));
    assert!(!h.dirty(cx));
    h.click(cx, "settings-editor-font-ligatures");
    for input in ["", "x", "3", "4 1"] {
        edit(&h, cx, "size", input);
        assert!(h.dirty(cx));
        assert!(h.apply(cx).unwrap().contains("4–40"));
        assert_eq!(h.raw_application(cx, FONT_KEY), None);
    }
    edit(&h, cx, "size", "2 0");
    edit(&h, cx, "line-height", "1 . 5");
    h.apply(cx);
    cx.run_until_parked();
    let font = h
        .raw_application(cx, FONT_KEY)
        .expect("font preferences persisted");
    assert_eq!(font["size"], json!(20.0));
    assert_eq!(font["line_spacing"], json!(1.5));
    assert_eq!(font["ligatures"], json!(true));
    assert_eq!(h.raw_project(cx, FONT_KEY), None);
    assert!(!h.dirty(cx));

    h.update_window(cx, |window, cx, h| {
        h.view.update(cx, |view, cx| {
            view.select_page("editor.console-font", true, cx)
        });
        window.render_frame(cx);
        let size = h
            .pages
            .read(cx)
            .console_font_input("font_size", cx)
            .unwrap();
        assert_eq!(size.read(cx).value().as_ref(), "20.0");
    });
    let reopened = h.open_again(cx);
    assert!(!reopened.dirty(cx));
    assert_eq!(
        reopened
            .label(cx, "settings-editor-font-ligatures")
            .as_deref(),
        Some("已勾选")
    );
    edit(&reopened, cx, "size", "4");
    reopened.discard(cx);
    assert!(!reopened.dirty(cx));
    assert_eq!(reopened.raw_application(cx, FONT_KEY), Some(font));
    reopened.click(cx, "settings-editor-font-restore");
    assert!(reopened.dirty(cx));
    reopened.apply(cx);
    assert!(matches!(
        reopened.raw_application(cx, FONT_KEY),
        None | Some(Value::Null)
    ));
    h.cleanup();
}

#[gpui_kit::test]
fn editor_font_preview_typography_is_expandable_without_making_a_draft(cx: &mut TestAppContext) {
    let h =
        SettingsHarness::open_with_root_id(cx, PAGE, 1040., 850., "", "settings-editor-font-page");
    assert!(!h.exists(cx, "settings-editor-font-fallback-family"));
    h.click(cx, "settings-editor-font-typography");
    assert!(h.exists(cx, "settings-editor-font-fallback-family"));
    assert!(h.exists(cx, "settings-editor-font-bold-weight"));
    h.click(cx, "settings-editor-font-fallback-family");
    assert!(h.exists(cx, "settings-editor-font-menu"));
    assert!(!h.dirty(cx));
    h.discard(cx);
    assert!(!h.exists(cx, "settings-editor-font-menu"));
    h.cleanup();
}
