use gpui_kit::TestAppContext;
use keyide_platform::serde_json::json;

use super::support::SettingsHarness;

const PAGE: &str = "build.tools";
const KEY: &str = "idea.settings.build.tools.auto_reload";
const UNLINKED: &str = "settings-build-tools-unlinked";
const AUTO: &str = "settings-build-tools-auto-reload";
const ALL: &str = "settings-build-tools-all";
const EXTERNAL: &str = "settings-build-tools-selective";

#[gpui_kit::test]
fn build_tools_has_no_sync_controls_without_a_linked_build_system(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE, 884., 692.);
    assert!(h.exists(cx, UNLINKED));
    assert!(!h.exists(cx, AUTO));
    assert!(!h.dirty(cx));
    h.cleanup();
}

#[gpui_kit::test]
fn build_tools_keeps_the_last_sync_mode_when_disabled_and_reopened(cx: &mut TestAppContext) {
    let unlinked = SettingsHarness::open(cx, PAGE, 884., 692.);
    // The real CMake provider can identify this project, without executing a build.
    std::fs::write(
        unlinked.base.join("project/CMakeLists.txt"),
        "project(sync LANGUAGES NONE)\n",
    )
    .unwrap();
    let h = unlinked.open_again(cx);
    assert_eq!(h.label(cx, EXTERNAL).as_deref(), Some("已选择"));
    h.click(cx, ALL);
    h.click(cx, AUTO);
    h.click(cx, EXTERNAL);
    assert!(h.dirty(cx));
    assert_eq!(h.raw_project(cx, KEY), None);
    h.apply(cx);
    assert_eq!(
        h.raw_project(cx, KEY),
        Some(json!({"enabled": false, "mode": "all"}))
    );
    assert_eq!(h.raw_application(cx, KEY), None);

    let reopened = h.open_again(cx);
    assert_eq!(reopened.label(cx, ALL).as_deref(), Some("已选择"));
    reopened.click(cx, AUTO);
    reopened.apply(cx);
    assert_eq!(
        reopened.raw_project(cx, KEY),
        Some(json!({"enabled": true, "mode": "all"}))
    );
    h.cleanup();
}
