use super::support::SettingsHarness;
use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;
use keyide_platform::language::{Diagnostic, DiagnosticSeverity, LineColumn, TextRange};
use keyide_platform::serde_json::json;
use std::path::Path;

fn field(page: &str, name: &str) -> String {
    format!("settings-{}-{name}", page.replace('.', "-"))
}
fn click(h: &SettingsHarness, cx: &mut TestAppContext, name: &str) {
    h.click(cx, &field(h.page_id, name));
}
fn edit(h: &SettingsHarness, cx: &mut TestAppContext, name: &str, value: &str) {
    h.update_window(cx, |window, cx, h| {
        window.click(field(h.page_id, name), cx);
        window.press("ctrl-a", cx);
        window.press("backspace", cx);
        if !value.is_empty() {
            window.input(value, cx);
        }
        window.render_frame(cx);
    });
}

#[gpui_kit::test]
fn inspection_profiles_update_an_open_editors_real_rules_without_filtering_lsp(
    cx: &mut TestAppContext,
) {
    const RULE: &str = "psi.syntax.error";
    const PROFILES: &str = "idea.settings.editor.inspections.project_profiles";
    let h = SettingsHarness::open(cx, "editor.inspections", 884., 692.);
    let path = h.base.join("project/broken.rs");
    std::fs::write(
        &path,
        "fn main( {\n    let broken = ;\n}\n// independent diagnostic\n",
    )
    .unwrap();
    let editor = h.update_window(cx, |window, cx, _| {
        let editor = crate::workspace_session::editor(cx).unwrap();
        let project = keyide_ui::api::host::host_project(cx).unwrap();
        let vfs = project.vfs();
        editor.update(cx, |editor, cx| {
            editor.open_file(&path, &vfs, window, cx).unwrap()
        });
        editor
    });
    cx.run_until_parked();
    let lsp = Diagnostic {
        range: TextRange::new(LineColumn::new(3, 0), LineColumn::new(3, 4)),
        severity: DiagnosticSeverity::Information,
        message: "server diagnostic".into(),
        source: Some("language-server".into()),
        code: Some(RULE.into()),
    };
    cx.update(|cx| {
        editor.update(cx, |editor, cx| {
            editor.apply_diagnostics(&path, std::slice::from_ref(&lsp), cx)
        })
    });
    let syntax = |cx: &mut TestAppContext| {
        cx.read(|cx| {
            editor
                .read(cx)
                .diagnostics_for_path(&path)
                .into_iter()
                .find(|issue| {
                    issue.code.as_deref() == Some(RULE)
                        && issue.source.as_deref() == Some("keyide.psi")
                })
        })
    };
    assert_eq!(syntax(cx).unwrap().severity, DiagnosticSeverity::Error);

    click(&h, cx, "expand");
    click(&h, cx, "rule-psi.syntax.error");
    click(&h, cx, "severity");
    click(&h, cx, "level-1");
    assert_eq!(
        syntax(cx).unwrap().severity,
        DiagnosticSeverity::Error,
        "draft cannot change the editor"
    );
    assert_eq!(h.apply(cx), Some("设置已应用".into()));
    cx.run_until_parked();
    assert_eq!(syntax(cx).unwrap().severity, DiagnosticSeverity::Warning);
    click(&h, cx, "rule-toggle-psi.syntax.error");
    h.apply(cx);
    cx.run_until_parked();
    assert!(syntax(cx).is_none());
    assert!(cx.read(|cx| editor.read(cx).diagnostics_for_path(&path).contains(&lsp)));
    assert_eq!(
        h.raw_project(cx, PROFILES).unwrap()["Project Default"]["rules"][RULE],
        json!({"enabled":false,"level":"warning"})
    );
    assert_eq!(h.raw_application(cx, PROFILES), None);
    let reopened = h.open_again(cx);
    click(&reopened, cx, "expand");
    assert_eq!(
        reopened
            .label(cx, &field(h.page_id, "rule-toggle-psi.syntax.error"))
            .as_deref(),
        Some("未勾选")
    );
    h.cleanup();
}

#[gpui_kit::test]
fn inspection_search_and_collapse_do_not_leave_details_for_hidden_rules(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, "editor.inspections", 884., 692.);
    let hint = field(h.page_id, "hint");
    let rule = field(h.page_id, "rule-psi.syntax.error");
    let severity = field(h.page_id, "severity");
    click(&h, cx, "expand");
    click(&h, cx, "rule-psi.syntax.error");
    assert!(h.exists(cx, &severity));

    edit(&h, cx, "search", "no such inspection name");
    assert!(!h.exists(cx, &rule));
    assert!(!h.exists(cx, &severity));
    assert_eq!(
        h.label(cx, &hint).as_deref(),
        Some("没有符合当前搜索或筛选条件的检查。")
    );

    edit(&h, cx, "search", "psi.syntax.error");
    assert!(h.exists(cx, &rule));
    assert!(h.exists(cx, &severity));
    edit(&h, cx, "search", "");
    click(&h, cx, "collapse");
    assert!(!h.exists(cx, &rule));
    assert!(!h.exists(cx, &severity));
    assert!(!h.dirty(cx));
    h.cleanup();
}

#[gpui_kit::test]
fn inspection_profile_actions_validate_uniqueness_and_keep_scopes_separate(
    cx: &mut TestAppContext,
) {
    let h = SettingsHarness::open(cx, "editor.inspections", 884., 692.);
    click(&h, cx, "actions");
    click(&h, cx, "copy-scope");
    edit(&h, cx, "profile-name", "Default");
    click(&h, cx, "dialog-apply");
    assert!(h.exists(cx, &field(h.page_id, "dialog-apply-error")));
    edit(&h, cx, "profile-name", "Team Inspections");
    click(&h, cx, "dialog-apply");
    click(&h, cx, "locked");
    h.apply(cx);
    let app = h
        .raw_application(cx, "idea.settings.editor.inspections.ide_profiles")
        .unwrap();
    assert_eq!(app["Team Inspections"]["locked"], true);
    assert_eq!(
        app["Team Inspections"]["rules"]["psi.syntax.error"]["enabled"],
        true
    );
    assert_eq!(
        h.raw_project(cx, "idea.settings.editor.inspections.project_profiles"),
        None
    );
    assert_eq!(
        h.raw_project(cx, "idea.settings.editor.inspections.active_profile"),
        Some(json!({"scope":"ide","name":"Team Inspections"}))
    );
    let reopened = h.open_again(cx);
    assert_eq!(
        reopened.label(cx, &field(h.page_id, "profile")).as_deref(),
        Some("Team Inspections · IDE")
    );
    h.cleanup();
}

#[gpui_kit::test]
fn encoding_records_round_trip_application_defaults_and_a_real_project_mapping(
    cx: &mut TestAppContext,
) {
    let h = SettingsHarness::open(cx, "editor.encoding", 884., 692.);
    std::fs::write(h.base.join("project/test.txt"), "Existing text\n").unwrap();
    click(&h, cx, "global");
    click(&h, cx, "option-UTF-16");
    click(&h, cx, "add");
    edit(&h, cx, "path-input", "../unknown.txt");
    click(&h, cx, "dialog-ok");
    assert!(h.exists(cx, &field(h.page_id, "dialog-ok-error")));
    edit(&h, cx, "path-input", "test.txt");
    click(&h, cx, "dialog-ok");
    h.apply(cx);
    assert_eq!(
        h.raw_application(cx, "idea.settings.editor.encoding.global_encoding"),
        Some(json!("UTF-16"))
    );
    assert_eq!(
        h.raw_project(cx, "idea.settings.editor.encoding.file_mappings"),
        Some(json!([{"path":"test.txt","charset":"UTF-16"}]))
    );
    assert_eq!(
        h.raw_application(cx, "idea.settings.editor.encoding.file_mappings"),
        None
    );
    let reopened = h.open_again(cx);
    assert!(!reopened.exists(cx, &field(h.page_id, "empty")));
    h.cleanup();
}

#[gpui_kit::test]
fn file_type_filename_override_reclassifies_a_real_registered_type(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, "editor.file-types", 884., 780.);
    let path = Path::new("D1bOwnedAssociation.unknown_ext");
    let classify = |cx: &mut TestAppContext| {
        cx.read(|cx| {
            let app = keyide_ui::api::host::host_application(cx).unwrap();
            app.services()
                .get::<keyide_platform::FileTypeRegistry>()
                .unwrap()
                .classify(path)
                .as_str()
                .to_string()
        })
    };
    assert_eq!(classify(cx), "unknown");
    click(&h, cx, "type-rust");
    click(&h, cx, "name-add");
    edit(&h, cx, "pattern-input", "D1bOwnedAssociation.unknown_ext");
    click(&h, cx, "dialog-ok");
    assert_eq!(classify(cx), "unknown");
    h.apply(cx);
    assert_eq!(classify(cx), "rust");
    let reopened = h.open_again(cx);
    assert_eq!(classify(cx), "rust");
    assert!(!reopened.dirty(cx));
    h.cleanup();
}

#[gpui_kit::test]
fn saved_file_template_retains_its_body_and_does_not_write_a_project_override(
    cx: &mut TestAppContext,
) {
    let h = SettingsHarness::open(cx, "editor.templates", 1040., 760.);
    click(&h, cx, "add");
    edit(&h, cx, "name-input", "Task header");
    edit(&h, cx, "extension-input", "txt");
    edit(&h, cx, "editor-content", "Owner: ${USER}");
    h.apply(cx);
    let app = h
        .raw_application(cx, "idea.settings.editor.templates.default_templates")
        .unwrap();
    assert!(app.to_string().contains("Owner: ${USER}"));
    assert!(app.to_string().contains("Task header"));
    assert_eq!(
        h.raw_project(cx, "idea.settings.editor.templates.project_templates"),
        None
    );
    let reopened = h.open_again(cx);
    assert_eq!(
        reopened
            .label(cx, &field(h.page_id, "row-default-1"))
            .as_deref(),
        Some("Task header")
    );
    h.cleanup();
}

#[gpui_kit::test]
fn injection_rules_move_to_project_scope_only_on_apply_and_keep_disabled_places(
    cx: &mut TestAppContext,
) {
    let page = "editor.language-injection";
    let h = SettingsHarness::open(cx, page, 884., 692.);
    let app_key = "idea.settings.language-injection.ide_injections";
    let project_key = "idea.settings.language-injection.project_injections";
    let record = json!({"display_name":"Own rule","language":"rust","prefix":"","suffix":"","value_pattern":"","single_file":true,"places":[{"pattern":"nodePattern()","enabled":true}]});
    h.write_raw_application(cx, app_key, json!([record.clone()]));
    let reopened = h.open_again(cx);
    click(&reopened, cx, "row-0-name");
    click(&reopened, cx, "disable");
    click(&reopened, cx, "move");
    assert_eq!(reopened.raw_project(cx, project_key), None);
    reopened.apply(cx);
    assert_eq!(reopened.raw_application(cx, app_key), Some(json!([])));
    assert_eq!(
        reopened.raw_project(cx, project_key).unwrap()[0]["places"][0]["enabled"],
        false
    );
    h.cleanup();
}
