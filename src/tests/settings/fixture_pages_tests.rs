//! Generated per-page fixture behavior tests (defaults/controls/Apply/Reset/persist).
//! Regenerate with `.scratch/ui-parity-rework/_tools/gen_fixture_tests.py`.

use super::*;
use gpui_kit::ParentElement as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, Entity, IntoElement, Render, TestAppContext, Window, div, px, size,
};
use gpui_kit::{AppContext as _, Styled as _};
use keyide_product_idea::settings_pages::IdeaSettingsPagesController;
use keyide_ui::settings::ui::SettingsView;

struct FixtureHarness {
    view: Entity<SettingsView>,
}
impl Render for FixtureHarness {
    fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
        div().size_full().child(self.view.clone())
    }
}

fn run_fixture_page_case(
    cx: &mut TestAppContext,
    page_id: &str,
    expected: &[(&str, &str)],
    bool_case: Option<(&str, bool)>,
) {
    let base = std::env::temp_dir().join(format!(
        "keyide-fixture-{}-{}",
        std::process::id(),
        page_id.replace(['.', '-'], "_")
    ));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    let config = base.join("config");
    std::fs::create_dir_all(&root).unwrap();
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("装配");
    });
    cx.run_until_parked();
    let mut slot = None;
    let handle: AnyWindowHandle = cx
        .open_window(size(px(1040.), px(920.)), |window, cx| {
            let view = cx.new(|cx| SettingsView::new(window, cx));
            slot = Some(view.clone());
            FixtureHarness { view }
        })
        .into();
    let view = slot.expect("settings view");
    cx.update_window(handle, |_, window, cx| {
        view.update(cx, |view, cx| view.select_page(page_id, true, cx));
        window.render_frame(cx);
        assert!(
            window
                .try_find(gpui_kit::SharedString::from(format!(
                    "settings-generic-page-{page_id}"
                )))
                .is_some(),
            "{page_id} 页未渲染"
        );
        assert!(
            window
                .try_find(gpui_kit::SharedString::from(format!(
                    "settings-generic-reset-{page_id}"
                )))
                .is_some(),
            "{page_id} 缺少恢复按钮"
        );
    })
    .unwrap();
    let controller = view.read_with(cx, |view, _| view.pages_controller());
    let pages = {
        let controller = controller.borrow();
        let idea = controller
            .as_any()
            .downcast_ref::<IdeaSettingsPagesController>()
            .expect("controller");
        idea.pages_entity()
    };
    cx.read(|cx| {
        let generic = pages.read(cx).generic_pages();
        for (key, value) in expected {
            let actual = generic
                .option_initial(page_id, key)
                .unwrap_or_else(|| panic!("{page_id} 缺少选项 {key}"));
            assert_eq!(
                &actual, value,
                "{page_id} 选项 {key} 默认值/fixture 真值不符"
            );
        }
    });
    if let Some((key, initial)) = bool_case {
        let checkbox = format!("settings-generic-{page_id}-bool-{key}");
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.click(gpui_kit::SharedString::from(checkbox.clone()), cx);
            window.render_frame(cx);
            window.click("settings-apply", cx);
            window.render_frame(cx);
        })
        .unwrap();
        cx.read(|cx| {
            assert!(!pages.read(cx).generic_pages().is_dirty(cx));
            let app = keyide_ui::host::host_application(cx).expect("app");
            let raw = app
                .settings_service()
                .get_raw(&format!("idea.settings.{page_id}.{key}"))
                .expect("raw");
            assert_eq!(
                raw.as_bool(),
                Some(!initial),
                "Apply 持久化 {page_id}.{key}"
            );
        });
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.click(gpui_kit::SharedString::from(checkbox.clone()), cx);
            window.render_frame(cx);
            assert!(pages.read(cx).generic_pages().is_dirty(cx));
            window.click(
                gpui_kit::SharedString::from(format!("settings-generic-reset-{page_id}")),
                cx,
            );
            window.render_frame(cx);
        })
        .unwrap();
        cx.read(|cx| {
            let generic = pages.read(cx).generic_pages();
            assert!(!generic.is_dirty(cx));
            assert_eq!(
                generic.option_initial(page_id, key),
                Some((!initial).to_string())
            );
        });
    }
    let _ = cx.read(|cx| pages.read(cx).generic_pages().option_keys(page_id).len());
    let _ = view;
    std::fs::remove_dir_all(base.parent().unwrap_or(&base)).ok();
}

#[gpui_kit::test]
fn fixture_page_backup_sync_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("config_button_enable", "false"),
        ("enable_sync_choose_data_provider_login_button", "false"),
    ];
    run_fixture_page_case(
        cx,
        "backup-sync",
        expected,
        Some(("config_button_enable", false)),
    );
}

#[gpui_kit::test]
fn fixture_page_build_coverage_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("enabled", "false"),
        ("report_dir", "target/coverage"),
        ("include_tests", "true"),
    ];
    run_fixture_page_case(cx, "build.coverage", expected, Some(("enabled", false)));
}

#[gpui_kit::test]
fn fixture_page_build_debugger_dap_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("adapter", ""),
        ("args", ""),
        ("timeout_seconds", "15"),
        ("log_level", "信息"),
    ];
    run_fixture_page_case(cx, "build.debugger.dap", expected, None);
}

#[gpui_kit::test]
fn fixture_page_build_debugger_profiles_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[("profile", "default"), ("search_path", "")];
    run_fixture_page_case(cx, "build.debugger.profiles", expected, None);
}

#[gpui_kit::test]
fn fixture_page_build_debugger_server_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("host", "127.0.0.1"),
        ("port", "4711"),
        ("auto_start", "true"),
    ];
    run_fixture_page_case(
        cx,
        "build.debugger.server",
        expected,
        Some(("auto_start", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_build_run_targets_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("default_target", ""),
        ("workdir", ""),
        ("build_before_run", "true"),
    ];
    run_fixture_page_case(
        cx,
        "build.run-targets",
        expected,
        Some(("build_before_run", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_data_editors_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("detect_delimiter", "true"),
        ("null_text", "NULL"),
        ("page_size", "500"),
    ];
    run_fixture_page_case(
        cx,
        "data-editors",
        expected,
        Some(("detect_delimiter", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_editor_code_style_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("language", "自动"),
        ("indent_size", "4"),
        ("use_tabs", "false"),
        ("detect_indent", "true"),
    ];
    run_fixture_page_case(cx, "editor.code-style", expected, Some(("use_tabs", false)));
}

#[gpui_kit::test]
fn fixture_page_editor_code_completion_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("show_suggestions", "true"),
        ("case_sensitive", "false"),
        ("delay_ms", "100"),
        ("insert_single_choice", "false"),
    ];
    run_fixture_page_case(
        cx,
        "editor.code.completion",
        expected,
        Some(("show_suggestions", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_editor_code_folding_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("enable_folding", "true"),
        ("fold_imports", "true"),
        ("fold_one_line", "false"),
        ("show_folding_outline", "true"),
    ];
    run_fixture_page_case(
        cx,
        "editor.code.folding",
        expected,
        Some(("enable_folding", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_editor_code_mouse_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("change_font_size_with_wheel", "true"),
        ("wheel_scrolls_tabs", "false"),
        ("drag_and_drop", "true"),
    ];
    run_fixture_page_case(
        cx,
        "editor.code.mouse",
        expected,
        Some(("change_font_size_with_wheel", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_editor_code_postfix_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("enabled", "true"),
        ("show_suggestions", "true"),
        ("expand_delay_ms", "0"),
    ];
    run_fixture_page_case(cx, "editor.code.postfix", expected, Some(("enabled", true)));
}

#[gpui_kit::test]
fn fixture_page_editor_code_scrolling_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("smooth_scrolling", "false"),
        ("vertical_offset", "0"),
        ("keep_caret_centered", "false"),
    ];
    run_fixture_page_case(
        cx,
        "editor.code.scrolling",
        expected,
        Some(("smooth_scrolling", false)),
    );
}

#[gpui_kit::test]
fn fixture_page_editor_code_smart_keys_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("auto_insert_pair", "true"),
        ("surround_selection", "true"),
        ("smart_backspace", "true"),
        ("auto_indent", "true"),
    ];
    run_fixture_page_case(
        cx,
        "editor.code.smart-keys",
        expected,
        Some(("auto_insert_pair", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_editor_code_soft_wraps_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("use_soft_wraps", "false"),
        ("soft_wrap_files", ""),
        ("wrap_at_whitespace", "true"),
        ("show_wrap_marker", "true"),
    ];
    run_fixture_page_case(
        cx,
        "editor.code.soft-wraps",
        expected,
        Some(("use_soft_wraps", false)),
    );
}

#[gpui_kit::test]
fn fixture_page_editor_code_virtual_space_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("allow_after_line_end", "true"),
        ("show_at_file_bottom", "true"),
        ("bottom_lines", "3"),
    ];
    run_fixture_page_case(
        cx,
        "editor.code.virtual-space",
        expected,
        Some(("allow_after_line_end", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_editor_colors_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("scheme", "跟随主题"),
        ("semantic_highlighting", "true"),
        ("inherited", "true"),
    ];
    run_fixture_page_case(
        cx,
        "editor.colors",
        expected,
        Some(("semantic_highlighting", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_editor_console_font_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[("family", ""), ("size", "13"), ("line_height", "18")];
    run_fixture_page_case(cx, "editor.console-font", expected, None);
}

#[gpui_kit::test]
fn fixture_page_editor_copyright_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[("template", ""), ("prompt_update", "true")];
    run_fixture_page_case(
        cx,
        "editor.copyright",
        expected,
        Some(("prompt_update", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_editor_duplicates_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[("enabled", "true"), ("min_tokens", "40")];
    run_fixture_page_case(cx, "editor.duplicates", expected, Some(("enabled", true)));
}

#[gpui_kit::test]
fn fixture_page_editor_emmet_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[("enabled", "true"), ("html", "true"), ("filters", "html")];
    run_fixture_page_case(cx, "editor.emmet", expected, Some(("enabled", true)));
}

#[gpui_kit::test]
fn fixture_page_editor_encoding_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("default_encoding", "UTF-8"),
        ("detect", "true"),
        ("strip_bom", "false"),
    ];
    run_fixture_page_case(cx, "editor.encoding", expected, Some(("detect", true)));
}

#[gpui_kit::test]
fn fixture_page_editor_file_types_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("extension", "rs"),
        ("ignore_case", "true"),
        ("detect_by_content", "true"),
    ];
    run_fixture_page_case(
        cx,
        "editor.file-types",
        expected,
        Some(("ignore_case", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_editor_general_breadcrumbs_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("show", "true"),
        ("placement", "顶部"),
        ("show_members", "true"),
    ];
    run_fixture_page_case(
        cx,
        "editor.general.breadcrumbs",
        expected,
        Some(("show", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_editor_general_console_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("buffer_lines", "2000"),
        ("wrap", "true"),
        ("highlight_errors", "true"),
    ];
    run_fixture_page_case(cx, "editor.general.console", expected, Some(("wrap", true)));
}

#[gpui_kit::test]
fn fixture_page_editor_general_import_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("auto_import", "true"),
        ("merge_imports", "true"),
        ("exclude", ""),
    ];
    run_fixture_page_case(
        cx,
        "editor.general.import",
        expected,
        Some(("auto_import", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_editor_general_sticky_lines_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("enabled", "true"),
        ("max_lines", "5"),
        ("scope", "当前作用域与父级"),
    ];
    run_fixture_page_case(
        cx,
        "editor.general.sticky-lines",
        expected,
        Some(("enabled", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_editor_general_tabs_appearance_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("show_tabs", "true"),
        ("tab_placement", "顶部"),
        ("max_rows", "1"),
        ("show_close_button", "true"),
    ];
    run_fixture_page_case(
        cx,
        "editor.general.tabs.appearance",
        expected,
        Some(("show_tabs", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_editor_general_tabs_closing_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("close_last_with_project", "true"),
        ("close_behavior", "立即"),
        ("confirm_close", "true"),
    ];
    run_fixture_page_case(
        cx,
        "editor.general.tabs.closing",
        expected,
        Some(("close_last_with_project", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_editor_general_tabs_management_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("reuse_preview_tab", "true"),
        ("tab_limit", "10"),
        ("activate_on_open", "true"),
    ];
    run_fixture_page_case(
        cx,
        "editor.general.tabs.management",
        expected,
        Some(("reuse_preview_tab", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_editor_grazi_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("enabled", "true"),
        ("ruleset", "默认"),
        ("ignore_words", ""),
    ];
    run_fixture_page_case(cx, "editor.grazi", expected, Some(("enabled", true)));
}

#[gpui_kit::test]
fn fixture_page_editor_inlay_hints_cpp_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("parameter_hints", "true"),
        ("type_hints", "true"),
        ("max_length", "30"),
        ("padding", "5"),
    ];
    run_fixture_page_case(
        cx,
        "editor.inlay-hints.cpp",
        expected,
        Some(("parameter_hints", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_editor_inspections_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("enabled", "true"),
        ("highlight_level", "所有问题"),
        ("on_the_fly", "true"),
        ("profile", ""),
    ];
    run_fixture_page_case(cx, "editor.inspections", expected, Some(("enabled", true)));
}

#[gpui_kit::test]
fn fixture_page_editor_intentions_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("enabled", "true"),
        ("auto_show", "true"),
        ("delay_ms", "300"),
    ];
    run_fixture_page_case(cx, "editor.intentions", expected, Some(("enabled", true)));
}

#[gpui_kit::test]
fn fixture_page_editor_language_injection_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[("enabled", "true"), ("max_depth", "3")];
    run_fixture_page_case(
        cx,
        "editor.language-injection",
        expected,
        Some(("enabled", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_editor_live_templates_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("enabled", "true"),
        ("expand_key", "Tab"),
        ("surround", "true"),
    ];
    run_fixture_page_case(
        cx,
        "editor.live-templates",
        expected,
        Some(("enabled", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_editor_reader_mode_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[("enabled", "false"), ("font", ""), ("font_size", "16")];
    run_fixture_page_case(cx, "editor.reader-mode", expected, Some(("enabled", false)));
}

#[gpui_kit::test]
fn fixture_page_editor_spelling_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("enabled", "true"),
        ("language", "美国英语"),
        ("dictionary", ""),
        ("max_file_size_kb", "500"),
    ];
    run_fixture_page_case(cx, "editor.spelling", expected, Some(("enabled", true)));
}

#[gpui_kit::test]
fn fixture_page_editor_templates_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[("show_tips", "true")];
    run_fixture_page_case(cx, "editor.templates", expected, Some(("show_tips", true)));
}

#[gpui_kit::test]
fn fixture_page_editor_textmate_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[("enabled", "true"), ("bundle_path", "")];
    run_fixture_page_case(cx, "editor.textmate", expected, Some(("enabled", true)));
}

#[gpui_kit::test]
fn fixture_page_editor_todo_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("enabled", "true"),
        ("patterns", "TODO,FIXME,XXX"),
        ("current_file_only", "false"),
    ];
    run_fixture_page_case(cx, "editor.todo", expected, Some(("enabled", true)));
}

#[gpui_kit::test]
fn fixture_page_file_colors_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("settings_file_colors_enable_file_colors", "false"),
        ("settings_file_colors_use_in_editor_tabs", "false"),
        ("settings_file_colors_use_in_project_view", "false"),
    ];
    run_fixture_page_case(
        cx,
        "file-colors",
        expected,
        Some(("settings_file_colors_enable_file_colors", false)),
    );
}

#[gpui_kit::test]
fn fixture_page_language_default_xml_schemas_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("enabled", "true"),
        ("schema_mapping", ""),
        ("auto_detect", "true"),
    ];
    run_fixture_page_case(
        cx,
        "language.default-xml-schemas",
        expected,
        Some(("enabled", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_language_html_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("enabled", "true"),
        ("default_extension", "html"),
        ("tag_completion", "true"),
    ];
    run_fixture_page_case(cx, "language.html", expected, Some(("enabled", true)));
}

#[gpui_kit::test]
fn fixture_page_language_json_schema_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[("version", "Draft 7"), ("validate", "true")];
    run_fixture_page_case(
        cx,
        "language.json-schema",
        expected,
        Some(("validate", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_language_json_schema_remote_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        (
            "catalog_url",
            "https://www.schemastore.org/api/json/catalog.json",
        ),
        ("auto_download", "true"),
        ("cache_hours", "24"),
    ];
    run_fixture_page_case(
        cx,
        "language.json-schema.remote",
        expected,
        Some(("auto_download", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_language_json_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("enabled", "true"),
        ("schema_validation", "true"),
        ("trailing_comma", "禁止"),
    ];
    run_fixture_page_case(cx, "language.json", expected, Some(("enabled", true)));
}

#[gpui_kit::test]
fn fixture_page_language_markdown_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("preview", "true"),
        ("line_breaks", "遵循 CommonMark"),
        ("format_tables", "false"),
    ];
    run_fixture_page_case(cx, "language.markdown", expected, Some(("preview", true)));
}

#[gpui_kit::test]
fn fixture_page_language_mermaid_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("enabled", "true"),
        ("theme", "跟随 IDE"),
        ("max_width", "800"),
    ];
    run_fixture_page_case(cx, "language.mermaid", expected, Some(("enabled", true)));
}

#[gpui_kit::test]
fn fixture_page_language_toml_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("enabled", "true"),
        ("schema_validation", "true"),
        ("line_ending", "LF"),
    ];
    run_fixture_page_case(cx, "language.toml", expected, Some(("enabled", true)));
}

#[gpui_kit::test]
fn fixture_page_language_xml_catalog_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("use_catalog", "true"),
        ("catalog_path", ""),
        ("prefer_public_id", "false"),
    ];
    run_fixture_page_case(
        cx,
        "language.xml.catalog",
        expected,
        Some(("use_catalog", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_language_xml_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("enabled", "true"),
        ("wrap_column", "120"),
        ("tag_completion", "true"),
    ];
    run_fixture_page_case(cx, "language.xml", expected, Some(("enabled", true)));
}

#[gpui_kit::test]
fn fixture_page_language_yaml_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("enabled", "true"),
        ("schema_source", "自动"),
        ("duplicate_keys", "true"),
    ];
    run_fixture_page_case(cx, "language.yaml", expected, Some(("enabled", true)));
}

#[gpui_kit::test]
fn fixture_page_notifications_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("popups", "true"),
        ("timeout_seconds", "8"),
        ("sound", "false"),
        ("silent_mode", "false"),
    ];
    run_fixture_page_case(cx, "notifications", expected, Some(("popups", true)));
}

#[gpui_kit::test]
fn fixture_page_path_variables_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("variables", "$PROJECT_DIR$=."),
        ("resolve_symlinks", "false"),
        ("ignore_case", "true"),
    ];
    run_fixture_page_case(
        cx,
        "path-variables",
        expected,
        Some(("resolve_symlinks", false)),
    );
}

#[gpui_kit::test]
fn fixture_page_presentation_assistant_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("presentation_assistant_configurable_toggle", "false"),
        (
            "presentation_assistant_configurable_keymap_additional",
            "false",
        ),
        ("presentation_assistant_configurable_keymap_main", ""),
    ];
    run_fixture_page_case(
        cx,
        "presentation-assistant",
        expected,
        Some(("presentation_assistant_configurable_toggle", false)),
    );
}

#[gpui_kit::test]
fn fixture_page_quick_lists_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("show_recent", "true"),
        ("max_recent", "10"),
        ("popup_width", "500"),
    ];
    run_fixture_page_case(cx, "quick-lists", expected, Some(("show_recent", true)));
}

#[gpui_kit::test]
fn fixture_page_required_plugins_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("auto_install", "true"),
        ("required_ids", ""),
        ("check_compatibility", "true"),
    ];
    run_fixture_page_case(
        cx,
        "required-plugins",
        expected,
        Some(("auto_install", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_scopes_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("highlight", "true"),
        ("default_scope", "project files"),
        ("max_files", "5000"),
    ];
    run_fixture_page_case(cx, "scopes", expected, Some(("highlight", true)));
}

#[gpui_kit::test]
fn fixture_page_system_settings_certificates_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("trust_custom", "false"),
        ("store_path", ""),
        ("check_revocation", "true"),
    ];
    run_fixture_page_case(
        cx,
        "system-settings.certificates",
        expected,
        Some(("trust_custom", false)),
    );
}

#[gpui_kit::test]
fn fixture_page_system_settings_date_format_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("date_format_override_system_date_and_time_format", "false"),
        ("date_format_24_hours", "false"),
        ("date_format_pretty", "false"),
        ("field_51", ""),
    ];
    run_fixture_page_case(
        cx,
        "system-settings.date-format",
        expected,
        Some(("date_format_override_system_date_and_time_format", false)),
    );
}

#[gpui_kit::test]
fn fixture_page_system_settings_elevation_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("confirm", "true"),
        ("allow_scripts", "false"),
        ("timeout_seconds", "60"),
    ];
    run_fixture_page_case(
        cx,
        "system-settings.elevation",
        expected,
        Some(("confirm", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_system_settings_http_proxy_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("mode", "无代理"),
        ("host", "localhost"),
        ("port", "8080"),
        ("auth", "false"),
    ];
    run_fixture_page_case(
        cx,
        "system-settings.http-proxy",
        expected,
        Some(("auth", false)),
    );
}

#[gpui_kit::test]
fn fixture_page_system_settings_language_region_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("combobox_language", "combobox.language"),
        ("combobox_region", "combobox.region"),
    ];
    run_fixture_page_case(cx, "system-settings.language-region", expected, None);
}

#[gpui_kit::test]
fn fixture_page_system_settings_passwords_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("storage", "系统密钥链"),
        ("lock_minutes", "30"),
        ("remember_session", "true"),
    ];
    run_fixture_page_case(
        cx,
        "system-settings.passwords",
        expected,
        Some(("remember_session", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_system_settings_privacy_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("usage_stats", "false"),
        ("crash_reports", "false"),
        ("consent", "仅错误"),
    ];
    run_fixture_page_case(
        cx,
        "system-settings.privacy",
        expected,
        Some(("usage_stats", false)),
    );
}

#[gpui_kit::test]
fn fixture_page_system_settings_trusted_hosts_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("hosts", "localhost,127.0.0.1"),
        ("require_https", "true"),
        ("allow_self_signed", "false"),
    ];
    run_fixture_page_case(
        cx,
        "system-settings.trusted-hosts",
        expected,
        Some(("require_https", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_system_settings_updates_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("updates_settings_checkbox", "false"),
        ("updates_settings_checkbox_for", "false"),
        ("updates_plugins_settings_checkbox", "false"),
        ("updates_plugins_autoupdate_settings_checkbox", "false"),
        ("updates_settings_show_editor", "false"),
    ];
    run_fixture_page_case(
        cx,
        "system-settings.updates",
        expected,
        Some(("updates_settings_checkbox", false)),
    );
}

#[gpui_kit::test]
fn fixture_page_tools_actions_on_save_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("optimize_imports", "false"),
        ("reformat", "false"),
        ("run_actions", "false"),
        ("actions", ""),
    ];
    run_fixture_page_case(
        cx,
        "tools.actions-on-save",
        expected,
        Some(("optimize_imports", false)),
    );
}

#[gpui_kit::test]
fn fixture_page_tools_csv_formats_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("delimiter", "自动检测"),
        ("header", "true"),
        ("encoding", "UTF-8"),
    ];
    run_fixture_page_case(cx, "tools.csv-formats", expected, Some(("header", true)));
}

#[gpui_kit::test]
fn fixture_page_tools_diagrams_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[("enabled", "true"), ("layout", "自动")];
    run_fixture_page_case(cx, "tools.diagrams", expected, Some(("enabled", true)));
}

#[gpui_kit::test]
fn fixture_page_tools_diff_merge_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        (
            "settings_go_to_the_next_file_after_reaching_last_change",
            "false",
        ),
        (
            "settings_automatically_apply_non_conflicting_changes",
            "false",
        ),
        ("settings_automatically_resolve_imports_conflicts", "false"),
        ("settings_highlight_modified_lines_in_gutter", "false"),
        (
            "settings_diffincludedinhistory_always",
            "settings.diffIncludedInHistory.always",
        ),
    ];
    run_fixture_page_case(
        cx,
        "tools.diff-merge",
        expected,
        Some((
            "settings_go_to_the_next_file_after_reaching_last_change",
            false,
        )),
    );
}

#[gpui_kit::test]
fn fixture_page_tools_external_tools_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[("enabled", "true"), ("output", "工具窗")];
    run_fixture_page_case(
        cx,
        "tools.external-tools",
        expected,
        Some(("enabled", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_tools_feature_suggester_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[("enabled", "true"), ("max_suggestions", "3")];
    run_fixture_page_case(
        cx,
        "tools.feature-suggester",
        expected,
        Some(("enabled", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_tools_features_trainer_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[("enabled", "true"), ("show_on_startup", "false")];
    run_fixture_page_case(
        cx,
        "tools.features-trainer",
        expected,
        Some(("enabled", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_tools_http_client_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("timeout_seconds", "60"),
        ("follow_redirects", "true"),
        ("save_cookies", "false"),
        ("environment", ""),
    ];
    run_fixture_page_case(
        cx,
        "tools.http-client",
        expected,
        Some(("follow_redirects", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_tools_remote_external_tools_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[("enabled", "true"), ("ssh_config", "")];
    run_fixture_page_case(
        cx,
        "tools.remote-external-tools",
        expected,
        Some(("enabled", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_tools_rsync_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("executable", "rsync"),
        ("args", "-avz"),
        ("dry_run", "false"),
    ];
    run_fixture_page_case(cx, "tools.rsync", expected, Some(("dry_run", false)));
}

#[gpui_kit::test]
fn fixture_page_tools_screen_forwarding_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[("enabled", "false"), ("quality", "自动")];
    run_fixture_page_case(
        cx,
        "tools.screen-forwarding",
        expected,
        Some(("enabled", false)),
    );
}

#[gpui_kit::test]
fn fixture_page_tools_ssh_agent_forwarding_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[("enabled", "true"), ("strict", "false")];
    run_fixture_page_case(
        cx,
        "tools.ssh-agent-forwarding",
        expected,
        Some(("enabled", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_tools_ssh_config_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("config_file", ""),
        ("parse_config", "true"),
        ("connect_timeout", "15"),
    ];
    run_fixture_page_case(
        cx,
        "tools.ssh-config",
        expected,
        Some(("parse_config", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_tools_ssh_console_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("scrollback_lines", "2000"),
        ("copy_on_select", "false"),
        ("encoding", "UTF-8"),
    ];
    run_fixture_page_case(
        cx,
        "tools.ssh-console",
        expected,
        Some(("copy_on_select", false)),
    );
}

#[gpui_kit::test]
fn fixture_page_tools_startup_tasks_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[("enabled", "false"), ("tasks", "OpenLastProject")];
    run_fixture_page_case(
        cx,
        "tools.startup-tasks",
        expected,
        Some(("enabled", false)),
    );
}

#[gpui_kit::test]
fn fixture_page_tools_terminal_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("shell", ""),
        ("scrollback_lines", "2000"),
        ("copy_on_select", "false"),
        ("cursor_shape", "块"),
    ];
    run_fixture_page_case(
        cx,
        "tools.terminal",
        expected,
        Some(("copy_on_select", false)),
    );
}

#[gpui_kit::test]
fn fixture_page_tools_trusted_domains_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("domains", "plugins.jetbrains.com"),
        ("allow_all_https", "false"),
    ];
    run_fixture_page_case(
        cx,
        "tools.trusted-domains",
        expected,
        Some(("allow_all_https", false)),
    );
}

#[gpui_kit::test]
fn fixture_page_tools_web_browsers_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("enabled", "true"),
        ("browser", "内置"),
        ("reload_on_save", "true"),
    ];
    run_fixture_page_case(cx, "tools.web-browsers", expected, Some(("enabled", true)));
}

#[gpui_kit::test]
fn fixture_page_tools_xpath_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[("enabled", "true"), ("namespace_aware", "true")];
    run_fixture_page_case(cx, "tools.xpath", expected, Some(("enabled", true)));
}

#[gpui_kit::test]
fn fixture_page_trusted_locations_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("trust_on_open", "false"),
        ("trusted_paths", ""),
        ("disable_terminal_untrusted", "true"),
    ];
    run_fixture_page_case(
        cx,
        "trusted-locations",
        expected,
        Some(("trust_on_open", false)),
    );
}

#[gpui_kit::test]
fn fixture_page_vcs_changelist_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("activate_on_focus", "true"),
        ("allow_edit_inactive", "false"),
    ];
    run_fixture_page_case(
        cx,
        "vcs.changelist",
        expected,
        Some(("activate_on_focus", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_vcs_commit_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("check_before_commit", "false"),
        ("clear_message", "true"),
        ("update_after_push", "false"),
    ];
    run_fixture_page_case(
        cx,
        "vcs.commit",
        expected,
        Some(("check_before_commit", false)),
    );
}

#[gpui_kit::test]
fn fixture_page_vcs_confirmation_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("delete", "true"),
        ("force_update", "true"),
        ("move", "false"),
    ];
    run_fixture_page_case(cx, "vcs.confirmation", expected, Some(("delete", true)));
}

#[gpui_kit::test]
fn fixture_page_vcs_file_status_colors_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("modified", "#4E9D6C"),
        ("added", "#4E9D6C"),
        ("ignored", "#73767C"),
    ];
    run_fixture_page_case(cx, "vcs.file-status-colors", expected, None);
}

#[gpui_kit::test]
fn fixture_page_vcs_git_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("executable", ""),
        ("update_before_push", "false"),
        ("push_tags", "false"),
    ];
    run_fixture_page_case(cx, "vcs.git", expected, Some(("update_before_push", false)));
}

#[gpui_kit::test]
fn fixture_page_vcs_github_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("accounts", ""),
        ("sync_fork", "true"),
        ("auth", "GitHub CLI"),
    ];
    run_fixture_page_case(cx, "vcs.github", expected, Some(("sync_fork", true)));
}

#[gpui_kit::test]
fn fixture_page_vcs_gitlab_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("url", "https://gitlab.com"),
        ("remote", "origin"),
        ("auth", "令牌"),
    ];
    run_fixture_page_case(cx, "vcs.gitlab", expected, None);
}

#[gpui_kit::test]
fn fixture_page_vcs_issue_navigation_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[("enabled", "true"), ("pattern", "[A-Z]+-\\d+")];
    run_fixture_page_case(
        cx,
        "vcs.issue-navigation",
        expected,
        Some(("enabled", true)),
    );
}

#[gpui_kit::test]
fn fixture_page_vcs_log_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[
        ("page_size", "100"),
        ("show_timestamps", "true"),
        ("show_run_configs", "true"),
    ];
    run_fixture_page_case(cx, "vcs.log", expected, Some(("show_timestamps", true)));
}

#[gpui_kit::test]
fn fixture_page_vcs_mapping_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[("mappings", ""), ("auto_detect", "true")];
    run_fixture_page_case(cx, "vcs.mapping", expected, Some(("auto_detect", true)));
}

#[gpui_kit::test]
fn fixture_page_vcs_shelf_defaults_match_spec(cx: &mut TestAppContext) {
    let expected: &[(&str, &str)] = &[("auto_shelve", "true"), ("keep_permissions", "true")];
    run_fixture_page_case(cx, "vcs.shelf", expected, Some(("auto_shelve", true)));
}
