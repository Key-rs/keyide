use super::support::SettingsHarness;
use gpui_kit::TestAppContext;
use keyide_platform::editor_intentions::{
    DISABLED_ACTIONS_KEY, EDITOR_INTENTION_EP, IntentionDescriptor, IntentionExamples,
};
use keyide_platform::plugin::PluginId;
use keyide_platform::serde_json::json;
use keyide_ui::api::host::host_application;

const PAGE: &str = "editor.intentions";
const OWNER: PluginId = PluginId("test.intentions");
const TRIM: &str = "test.intentions.trim";
const TAB: &str = "test.intentions.tab";
const OLD: &str = "removed.provider.action";
const SEARCH: &str = "settings-editor-intentions-search";
const GROUP: &str = "settings-editor-intentions-check-group-Formatting";
const DESCRIPTION: &str = "settings-editor-intentions-description";
const BEFORE: &str = "settings-editor-intentions-before";
const AFTER: &str = "settings-editor-intentions-after";

fn register_providers(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let app = host_application(cx).expect("test application");
        let registry = app.extensions();
        let before = "value  ";
        let trim = IntentionDescriptor {
            id: TRIM.to_owned(),
            category_path: vec!["Formatting".into(), "Whitespace".into()],
            family: "Trim line".into(),
            description: Some("Remove trailing blanks from the current line.".into()),
            examples: Some(IntentionExamples {
                before: before.into(),
                after: before.trim_end().into(),
            }),
        };
        let tab = IntentionDescriptor {
            id: TAB.to_owned(),
            category_path: vec!["Formatting".into(), "Whitespace".into()],
            family: "Expand tab".into(),
            description: Some("Replace the current tab with spaces.".into()),
            examples: None,
        };
        for descriptor in [trim, tab] {
            registry
                .register(&EDITOR_INTENTION_EP, OWNER, 0, descriptor)
                .unwrap();
        }
    });
}

fn action(id: &str) -> String {
    format!("settings-editor-intentions-action-{id}")
}

fn check(id: &str) -> String {
    format!("settings-editor-intentions-check-action-{id}")
}

fn search(h: &SettingsHarness, cx: &mut TestAppContext, keys: &str) {
    h.click(cx, SEARCH);
    cx.simulate_keystrokes(h.handle, &format!("ctrl-a backspace {keys}"));
    h.render(cx);
}

#[gpui_kit::test]
fn intentions_get_rows_and_previews_from_registered_providers(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE, 884., 692.);
    assert!(h.exists(cx, SEARCH));
    assert!(!h.exists(cx, DESCRIPTION));
    assert!(!h.dirty(cx));
    assert_eq!(h.raw_application(cx, DISABLED_ACTIONS_KEY), None);

    register_providers(cx);
    let h = h.open_again(cx);
    assert_eq!(h.label(cx, &action(TRIM)).as_deref(), Some("Trim line"));
    h.click(cx, "settings-editor-intentions-collapse");
    assert!(!h.exists(cx, &action(TRIM)));
    search(&h, cx, "b l a n k s");
    assert!(h.exists(cx, &action(TRIM)));
    assert!(!h.exists(cx, &action(TAB)));
    h.click(cx, &action(TRIM));
    assert_eq!(
        h.label(cx, DESCRIPTION).as_deref(),
        Some("Remove trailing blanks from the current line.")
    );
    assert_eq!(h.label(cx, BEFORE).as_deref(), Some("value  "));
    assert_eq!(h.label(cx, AFTER).as_deref(), Some("value"));

    search(&h, cx, "");
    assert!(
        !h.exists(cx, &action(TRIM)),
        "clearing search restores collapsed state"
    );
    h.click(cx, "settings-editor-intentions-expand");
    h.click(cx, &action(TAB));
    assert!(!h.exists(cx, BEFORE));
    assert!(!h.exists(cx, AFTER));
    search(&h, cx, "z z z");
    assert!(!h.exists(cx, GROUP));
    assert!(!h.exists(cx, DESCRIPTION));
    assert!(!h.dirty(cx));
    h.cleanup();
}

#[gpui_kit::test]
fn intentions_apply_hidden_drafts_by_stable_id_and_discard_without_writing(
    cx: &mut TestAppContext,
) {
    let h = SettingsHarness::open(cx, PAGE, 884., 692.);
    register_providers(cx);
    h.write_raw_application(cx, DISABLED_ACTIONS_KEY, json!([OLD]));
    let h = h.open_again(cx);

    h.click(cx, &check(TRIM));
    assert_eq!(h.label(cx, GROUP).as_deref(), Some("部分选中"));
    assert!(h.dirty(cx));
    search(&h, cx, "t a b");
    assert!(!h.exists(cx, &action(TRIM)));
    assert!(h.dirty(cx));
    h.apply(cx);
    assert_eq!(
        h.raw_application(cx, DISABLED_ACTIONS_KEY),
        Some(json!([OLD, TRIM]))
    );
    assert_eq!(h.raw_project(cx, DISABLED_ACTIONS_KEY), None);
    assert!(!h.dirty(cx));

    let reopened = h.open_again(cx);
    assert_eq!(reopened.label(cx, &check(TRIM)).as_deref(), Some("未勾选"));
    assert_eq!(reopened.label(cx, &check(TAB)).as_deref(), Some("已勾选"));
    reopened.click(cx, GROUP);
    assert_eq!(reopened.label(cx, &check(TRIM)).as_deref(), Some("已勾选"));
    assert!(reopened.dirty(cx));
    reopened.discard(cx);
    assert_eq!(reopened.label(cx, &check(TRIM)).as_deref(), Some("未勾选"));
    assert!(!reopened.dirty(cx));
    assert_eq!(
        reopened.raw_application(cx, DISABLED_ACTIONS_KEY),
        Some(json!([OLD, TRIM]))
    );

    cx.update(|cx| {
        let app = host_application(cx).unwrap();
        app.extensions()
            .remove_plugin_from(&EDITOR_INTENTION_EP, OWNER);
    });
    search(&reopened, cx, "f o r m a t t i n g");
    assert!(!reopened.exists(cx, GROUP));
    assert_eq!(
        reopened.raw_application(cx, DISABLED_ACTIONS_KEY),
        Some(json!([OLD, TRIM]))
    );
    h.cleanup();
}
