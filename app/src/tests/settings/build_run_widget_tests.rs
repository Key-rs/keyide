use gpui_kit::TestAppContext;
use keyide_platform::serde_json::json;

use super::support::SettingsHarness;

const PAGE: &str = "build.run-widget";
const MOVE: &str = "settings-build-run-widget-move-new-on-top";
const FOLLOW: &str = "settings-build-run-widget-update-main-by-selected";
const MOVE_KEY: &str = "idea.settings.build.run-widget.move_new_on_top";
const FOLLOW_KEY: &str = "idea.settings.build.run-widget.update_main_by_selected";

#[gpui_kit::test]
fn run_widget_settings_apply_project_scope_and_discard_independently(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE, 884., 692.);
    assert_eq!(h.label(cx, MOVE).as_deref(), Some("已勾选"));
    assert_eq!(h.label(cx, FOLLOW).as_deref(), Some("已勾选"));
    assert_eq!(
        h.label(cx, &format!("{MOVE}-label")).as_deref(),
        Some("将新进程添加到顶部")
    );
    assert_eq!(
        h.label(cx, &format!("{FOLLOW}-label")).as_deref(),
        Some("通过所选配置更新 main")
    );

    h.click(cx, MOVE);
    assert!(h.dirty(cx));
    assert_eq!(h.raw_project(cx, MOVE_KEY), None);
    h.apply(cx);
    assert_eq!(h.raw_project(cx, MOVE_KEY), Some(json!(false)));
    assert_eq!(h.raw_application(cx, MOVE_KEY), None);
    assert_eq!(h.raw_project(cx, FOLLOW_KEY), None);

    let reopened = h.open_again(cx);
    assert_eq!(reopened.label(cx, MOVE).as_deref(), Some("未勾选"));
    reopened.click(cx, FOLLOW);
    assert_eq!(reopened.label(cx, FOLLOW).as_deref(), Some("未勾选"));
    reopened.discard(cx);
    assert_eq!(reopened.label(cx, FOLLOW).as_deref(), Some("已勾选"));
    assert_eq!(reopened.label(cx, MOVE).as_deref(), Some("未勾选"));
    reopened.click(cx, FOLLOW);
    reopened.apply(cx);
    assert_eq!(reopened.raw_project(cx, FOLLOW_KEY), Some(json!(false)));
    assert_eq!(reopened.raw_application(cx, FOLLOW_KEY), None);
    h.cleanup();
}
