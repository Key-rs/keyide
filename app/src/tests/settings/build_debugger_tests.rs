use super::support::SettingsHarness;
use gpui_kit::TestAppContext;
use keyide_platform::serde_json::json;

const PAGE: &str = "build.debugger";
const KEY: &str = "idea.settings.build.debugger.general";
const SHOW: &str = "settings-build-debugger-show-on-breakpoint";
const FOCUS: &str = "settings-build-debugger-focus-on-breakpoint";
const HIDE: &str = "settings-build-debugger-hide-on-termination";
const CENTER: &str = "settings-build-debugger-center-execution-point";
const RUN_TO_CURSOR: &str = "settings-build-debugger-run-to-cursor-gesture";
const MIDDLE: &str = "settings-build-debugger-remove-drag-or-middle-click";
const CONFIRM: &str = "settings-build-debugger-confirm-breakpoint-removal";

#[gpui_kit::test]
fn debugger_settings_apply_to_application_and_keep_dependent_focus_value(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE, 884., 692.);
    for id in [SHOW, FOCUS, RUN_TO_CURSOR] {
        assert_eq!(h.label(cx, id).as_deref(), Some("已勾选"), "{id}");
    }
    for id in [HIDE, CENTER, CONFIRM] {
        assert_eq!(h.label(cx, id).as_deref(), Some("未勾选"), "{id}");
    }
    assert!(!h.dirty(cx));

    h.click(cx, SHOW);
    h.click(cx, FOCUS);
    assert_eq!(h.label(cx, FOCUS).as_deref(), Some("已勾选"));
    for id in [HIDE, CENTER, RUN_TO_CURSOR, MIDDLE, CONFIRM] {
        h.click(cx, id);
    }
    assert!(h.dirty(cx));
    assert_eq!(h.raw_application(cx, KEY), None);
    assert_eq!(h.apply(cx).as_deref(), Some("设置已应用"));
    assert!(!h.dirty(cx));
    assert_eq!(h.raw_project(cx, KEY), None);
    assert_eq!(
        h.raw_application(cx, KEY),
        Some(json!({
            "show_on_breakpoint": false,
            "focus_on_breakpoint": true,
            "hide_on_termination": true,
            "center_execution_point": true,
            "run_to_cursor_gesture": false,
            "breakpoint_removal": "drag_or_middle_click",
            "confirm_breakpoint_removal": true
        })),
    );

    let reopened = h.open_again(cx);
    reopened.click(cx, SHOW);
    reopened.click(cx, FOCUS);
    assert_eq!(reopened.label(cx, FOCUS).as_deref(), Some("未勾选"));
    reopened.discard(cx);
    assert_eq!(reopened.label(cx, SHOW).as_deref(), Some("未勾选"));
    assert_eq!(reopened.label(cx, FOCUS).as_deref(), Some("已勾选"));
    assert!(!reopened.dirty(cx));
    h.finish();
}
