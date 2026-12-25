use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;
use keyide_platform::language::analysis_exclusions::KEY;
use std::time::Duration;

use super::support::SettingsHarness;

#[gpui_kit::test]
fn default_exclusions_apply_to_real_analysis_and_search_without_changing_the_file(
    cx: &mut TestAppContext,
) {
    let h = SettingsHarness::open(cx, "language.default-exclusions", 884., 692.);
    let root = h.base.join("project");
    let path = root.join("skip_me.rs");
    let (project, editor) = h.update_window(cx, |window, cx, _| {
        let project = crate::workspace_runtime::active_project(cx).unwrap();
        project
            .vfs()
            .create_file(&path, "fn broken( {\n    let unmatched = ;\n}\n")
            .unwrap();
        let editor = crate::workspace_session::editor(cx).unwrap();
        editor.update(cx, |editor, cx| {
            editor.open_file(&path, &project.vfs(), window, cx).unwrap()
        });
        (project, editor)
    });
    let settle = |cx: &mut TestAppContext| {
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(300));
        cx.run_until_parked();
    };
    let has_diagnostics = |cx: &mut TestAppContext| {
        cx.read(|cx| !editor.read(cx).diagnostics_for_path(&path).is_empty())
    };
    settle(cx);
    assert!(has_diagnostics(cx));
    assert!(project.index().file(&path).is_some());
    assert!(h.exists(cx, "settings-default-exclusions-row-/target/"));

    h.click(cx, "settings-default-exclusions-add");
    h.update_window(cx, |window, cx, _| {
        window.click("settings-default-exclusions-input", cx);
        window.input("!skip_me.rs", cx);
        window.press("enter", cx);
    });
    assert!(h.exists(cx, "settings-default-exclusions-error"));
    assert!(!h.dirty(cx));
    h.update_window(cx, |window, cx, _| {
        window.press("ctrl-a", cx);
        window.input("skip_me.rs", cx);
        window.press("enter", cx);
    });
    assert!(h.dirty(cx));
    assert!(
        has_diagnostics(cx),
        "drafts must not affect running analysis"
    );
    assert!(h.raw_application(cx, KEY).is_none());
    assert_eq!(h.apply(cx).as_deref(), Some("设置已应用"));
    settle(cx);
    assert!(!has_diagnostics(cx));
    assert!(project.index().file(&path).is_none());
    assert!(
        h.raw_application(cx, KEY)
            .unwrap()
            .as_array()
            .unwrap()
            .iter()
            .any(|value| value == "skip_me.rs")
    );
    assert!(h.raw_project(cx, KEY).is_none());
    assert!(
        path.is_file(),
        "analysis exclusions do not remove real files"
    );

    let reopened = h.open_again(cx);
    reopened.click(cx, "settings-default-exclusions-add");
    assert!(reopened.exists(cx, "settings-default-exclusions-input"));
    reopened.click(cx, "settings-default-exclusions-cancel");
    assert!(!reopened.exists(cx, "settings-default-exclusions-input"));
    assert!(!reopened.dirty(cx));
    h.cleanup();
}
