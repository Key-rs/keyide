use super::support::SettingsHarness;
use keyide_platform::serde_json::Value;
use keyide_ui::api::settings::schema::{
    CODE_VISION_AUTHORS_KEY, CODE_VISION_USAGES_KEY, LSP_OTHER_HINTS_KEY, LSP_PARAMETER_HINTS_KEY,
    LSP_TYPE_HINTS_KEY,
};

const PAGE: &str = "editor.inlay-hints";
const AGGREGATE: &str = "settings-editor-inlay-hints-lsp-checkbox";
const EXPAND: &str = "settings-editor-inlay-hints-lsp-chevron";
const PARAMETER: &str = "settings-editor-inlay-hints-parameters-checkbox";
const TYPES: &str = "settings-editor-inlay-hints-types-checkbox";
const OTHER: &str = "settings-editor-inlay-hints-other-checkbox";
const DESCRIPTION: &str = "settings-editor-inlay-hints-description";

#[gpui_kit::test]
fn inlay_hint_aggregate_updates_children_and_persists_at_application_scope(
    cx: &mut gpui_kit::TestAppContext,
) {
    let h = SettingsHarness::open(cx, PAGE, 884., 692.);
    assert_eq!(h.label(cx, AGGREGATE).as_deref(), Some("已勾选"));
    assert!(!h.exists(cx, PARAMETER));
    assert!(!h.exists(cx, DESCRIPTION));
    h.click(cx, EXPAND);
    h.click(cx, PARAMETER);
    assert_eq!(h.label(cx, AGGREGATE).as_deref(), Some("部分选中"));
    assert!(!h.exists(cx, DESCRIPTION), "checking must not select a row");
    assert!(h.dirty(cx));
    assert_eq!(h.raw_application(cx, LSP_PARAMETER_HINTS_KEY), None);

    h.click(cx, AGGREGATE);
    for checkbox in [PARAMETER, TYPES, OTHER] {
        assert_eq!(h.label(cx, checkbox).as_deref(), Some("已勾选"));
    }
    assert!(!h.dirty(cx));
    h.click(cx, AGGREGATE);
    for checkbox in [PARAMETER, TYPES, OTHER] {
        assert_eq!(h.label(cx, checkbox).as_deref(), Some("未勾选"));
    }
    h.click(cx, TYPES);
    h.apply(cx);
    assert!(!h.dirty(cx));
    assert_eq!(
        h.raw_application(cx, LSP_PARAMETER_HINTS_KEY),
        Some(Value::Bool(false))
    );
    assert_eq!(
        h.raw_application(cx, LSP_OTHER_HINTS_KEY),
        Some(Value::Bool(false))
    );
    assert_eq!(
        h.raw_application(cx, LSP_TYPE_HINTS_KEY),
        None,
        "unchanged kinds stay implicit"
    );
    assert_eq!(h.raw_project(cx, LSP_PARAMETER_HINTS_KEY), None);
    assert_eq!(h.raw_project(cx, LSP_OTHER_HINTS_KEY), None);

    let reopened = h.open_again(cx);
    assert_eq!(reopened.label(cx, AGGREGATE).as_deref(), Some("部分选中"));
    reopened.click(cx, EXPAND);
    assert_eq!(reopened.label(cx, TYPES).as_deref(), Some("已勾选"));
    reopened.click(cx, TYPES);
    assert_eq!(reopened.label(cx, AGGREGATE).as_deref(), Some("未勾选"));
    reopened.discard(cx);
    assert_eq!(reopened.label(cx, AGGREGATE).as_deref(), Some("部分选中"));
    assert!(!reopened.dirty(cx));
    h.finish();
}

#[gpui_kit::test]
fn inlay_hint_selection_shows_kind_description_and_is_remembered_without_apply(
    cx: &mut gpui_kit::TestAppContext,
) {
    let h = SettingsHarness::open(cx, PAGE, 884., 692.);
    h.click(cx, EXPAND);
    h.click(cx, "settings-editor-inlay-hints-row-other");
    assert_eq!(
        h.label(cx, DESCRIPTION).as_deref(),
        Some("Show language server hints that are not classified as parameter names or types."),
    );
    assert!(!h.dirty(cx));
    let reopened = h.open_again(cx);
    assert!(reopened.exists(cx, OTHER));
    assert_eq!(reopened.label(cx, DESCRIPTION), h.label(cx, DESCRIPTION));
    h.finish();
}

#[gpui_kit::test]
fn code_vision_hint_kinds_are_independent_and_persist_at_application_scope(
    cx: &mut gpui_kit::TestAppContext,
) {
    let h = SettingsHarness::open(cx, PAGE, 884., 692.);
    let vision_expand = "settings-editor-inlay-hints-code-vision-chevron";
    let usages = "settings-editor-inlay-hints-usages-checkbox";
    let authors = "settings-editor-inlay-hints-authors-checkbox";
    let vision = "settings-editor-inlay-hints-code-vision-checkbox";
    assert!(!h.exists(cx, usages));
    h.click(cx, vision_expand);
    assert!(h.exists(cx, usages));
    assert_eq!(h.label(cx, vision).as_deref(), Some("已勾选"));
    h.click(cx, usages);
    assert_eq!(h.label(cx, vision).as_deref(), Some("部分选中"));
    assert_eq!(h.label(cx, authors).as_deref(), Some("已勾选"));
    assert!(h.dirty(cx));
    h.apply(cx);
    assert_eq!(
        h.raw_application(cx, CODE_VISION_USAGES_KEY),
        Some(Value::Bool(false))
    );
    assert_eq!(h.raw_application(cx, CODE_VISION_AUTHORS_KEY), None);
    let reopened = h.open_again(cx);
    assert_eq!(reopened.label(cx, vision).as_deref(), Some("部分选中"));
    reopened.click(cx, vision_expand);
    reopened.click(cx, authors);
    assert_eq!(reopened.label(cx, vision).as_deref(), Some("未勾选"));
    reopened.apply(cx);
    assert_eq!(
        reopened.raw_application(cx, CODE_VISION_AUTHORS_KEY),
        Some(Value::Bool(false))
    );
    h.finish();
}
