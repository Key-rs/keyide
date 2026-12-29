use super::support::SettingsHarness;
use gpui_kit::component::input::EditorState;
use gpui_kit::component::{ActiveTheme as _, WindowExt as _};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    App, AppContext as _, Background, Bounds, Pixels, TestAppContext, Window, point, px,
};
use keyide_platform::serde_json::{Value, json};
use keyide_platform::settings::SettingScope;
use keyide_ui::api::panels::editor::{CONTENT_ID, SEPARATOR_ID};

const PAGE: &str = "editor.code-style";
const IDE: &str = "idea.settings.editor.code-style.default_scheme";
const PROJECT: &str = "idea.settings.editor.code-style.project_scheme";
const CONFIG: &str = "idea.settings.editor.code-style.code_style_config";
const NAMED: &str = "idea.settings.editor.code-style.ide_schemes";
const RIGHT_MARGIN_VISIBLE: &str = "idea.settings.editor.general.appearance.right_margin";

fn id(field: &str) -> String {
    format!("settings-editor-code-style-{field}")
}

fn click(h: &SettingsHarness, cx: &mut TestAppContext, field: &str) {
    h.click(cx, &id(field));
}

fn enter(h: &SettingsHarness, cx: &mut TestAppContext, field: &str, text: &str) {
    h.update_window(cx, |window, cx, _| {
        window.click(id(field), cx);
        window.press("ctrl-a", cx);
        window.press("backspace", cx);
        if !text.is_empty() {
            window.input(text, cx);
        }
        window.render_frame(cx);
    });
}

fn input(h: &SettingsHarness, cx: &mut TestAppContext, field: &str) -> String {
    h.update_window(cx, |window, cx, _| {
        window.click(id(field), cx);
        let input = window
            .focused_input(cx)
            .expect("code style input did not focus");
        input.value(cx).to_string()
    })
}

fn scheme(h: &SettingsHarness, cx: &mut TestAppContext, item: &str) {
    click(h, cx, "scheme-combo");
    click(h, cx, item);
}

fn action(h: &SettingsHarness, cx: &mut TestAppContext, item: &str) {
    click(h, cx, "scheme-actions");
    click(h, cx, item);
}

fn apply(h: &SettingsHarness, cx: &mut TestAppContext) {
    h.apply(cx);
    cx.run_until_parked();
    h.render(cx);
    assert!(!h.dirty(cx), "Apply left a dirty code style draft");
}

fn painted_guide_bounds(window: &Window, cx: &App) -> Vec<Bounds<Pixels>> {
    let editor = keyide_ui::api::design::current_editor(cx).unwrap();
    let guide_color = Background::from(editor.gutter_separator);
    let separator_x = window
        .try_find(SEPARATOR_ID)
        .map(|line| line.bounds().left());
    let mut lines: Vec<_> = window
        .painted_quads()
        .into_iter()
        .filter(|quad| quad.background == guide_color)
        .map(|quad| quad.bounds.map(|value| px(value.0 / window.scale_factor())))
        .filter(|bounds| {
            bounds.size.width <= px(1.)
                && bounds.size.height > px(100.)
                && Some(bounds.left()) != separator_x
        })
        .collect();
    lines.sort_by(|a, b| f32::from(a.left()).total_cmp(&f32::from(b.left())));
    lines
}

fn assert_painted_guides(
    window: &Window,
    cx: &App,
    state: &EditorState,
    first_cell: Bounds<Pixels>,
    scroll_x: Pixels,
    columns: &[u16],
) {
    let lines = painted_guide_bounds(window, cx);
    assert_eq!(lines.len(), columns.len(), "{lines:?}");
    let viewport = state.input_bounds();
    let text_left = viewport.left() + state.line_number_width();
    for (line, &column) in lines.iter().zip(columns) {
        let expected = first_cell.left() + first_cell.size.width * f32::from(column) + scroll_x;
        assert!(
            (line.left() - expected).abs() <= px(1.),
            "{line:?}, {expected:?}"
        );
        assert!(line.left() >= text_left);
        assert!(line.right() <= viewport.right());
        assert!(line.top() >= viewport.top() && line.bottom() <= viewport.bottom());
    }
}

#[gpui_kit::test]
fn editor_code_style_schemes_draw_current_font_guides_in_the_scrolled_code_viewport(
    cx: &mut TestAppContext,
) {
    let h = SettingsHarness::open(cx, PAGE, 884., 692.);
    h.write_raw_application(
        cx,
        IDE,
        json!({
            "right_margin": 12,
            "visual_guides": [0, 4, 4, 12, 1000],
            "wrap_when_typing_reaches_right_margin": true,
        }),
    );
    h.write_raw_project(
        cx,
        PROJECT,
        json!({"right_margin": 0, "visual_guides": [0, 3, 3]}),
    );
    h.write_raw_application(
        cx,
        NAMED,
        json!({"Team": {"right_margin": 24, "visual_guides": [10]}}),
    );
    // Reopen to load the persisted named schemes into the settings dialog.
    let h = h.open_again(cx);
    let file = h.base.join("project").join("columns.txt");
    std::fs::write(&file, "0".repeat(240)).unwrap();
    let editor_window =
        crate::dock::test_harness::open_existing(cx, &[crate::plugin::PanelName("editor")]);
    let state = cx
        .update_window(editor_window, |_, window, cx| {
            let session = crate::workspace_session::editor(cx).unwrap();
            let project = crate::workspace_runtime::active_project(cx).unwrap();
            session.update(cx, |session, cx| {
                session
                    .open_file(&file, &project.vfs(), window, cx)
                    .unwrap();
            });
            session.read(cx).active_tab().unwrap().editor().clone()
        })
        .unwrap();
    let check = |cx: &mut TestAppContext, columns: &[u16]| {
        cx.update_window(editor_window, |_, window, cx| {
            window.render_frame(cx);
            let state = state.read(cx);
            let first_cell = state.range_to_bounds(&(0..1)).unwrap();
            assert_painted_guides(window, cx, state, first_cell, px(0.), columns);
            assert_eq!(state.display_map().display_row_count(), 1);
            first_cell
        })
        .unwrap()
    };

    let default_cell = check(cx, &[4, 12]);
    scheme(&h, cx, "scheme-project");
    apply(&h, cx);
    check(cx, &[3]);
    scheme(&h, cx, "scheme-ide-Team");
    apply(&h, cx);
    check(cx, &[10, 24]);
    h.write_raw_application(cx, RIGHT_MARGIN_VISIBLE, json!(false));
    check(cx, &[]);
    h.write_raw_application(cx, RIGHT_MARGIN_VISIBLE, json!(true));

    let family = cx.update(|cx| cx.theme().mono_font_family.clone());
    h.write_raw_application(
        cx,
        "idea.settings.editor.font.typography",
        json!({
            "family": family.as_ref(), "fallback": "", "size": 22.,
            "line_spacing": 1.2, "letter_spacing": 0., "ligatures": false,
            "regular_weight": 400, "bold_weight": 700,
        }),
    );
    let enlarged_cell = check(cx, &[10, 24]);
    assert!(enlarged_cell.size.width > default_cell.size.width);

    cx.update_window(editor_window, |_, window, cx| {
        // Scroll the first guide just inside the gutter, not off the window.
        let scroll_x = -enlarged_cell.size.width * 10. - px(5.);
        assert!(state.read(cx).line_number_width() > px(5.));
        state.update(cx, |state, cx| {
            state.set_scroll_offset(point(scroll_x, px(0.)), cx);
        });
        window.render_frame(cx);
        assert_eq!(state.read(cx).scroll_offset().x, scroll_x);
        assert_painted_guides(window, cx, state.read(cx), enlarged_cell, scroll_x, &[24]);

        let guide = painted_guide_bounds(window, cx)[0];
        let origin = window.find(CONTENT_ID).bounds().origin;
        let text_point = point(
            guide.left(),
            enlarged_cell.top() + enlarged_cell.size.height / 2.,
        );
        window.click_at(CONTENT_ID, text_point - origin, cx);
        assert_eq!(state.read(cx).cursor(), 24);
    })
    .unwrap();
    h.cleanup();
}

#[gpui_kit::test]
fn editor_code_style_keeps_ide_and_project_edits_until_apply_or_discard(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE, 884., 692.);
    assert_eq!(h.label(cx, &id("scheme-combo")).as_deref(), Some("默认"));
    assert!(h.exists(cx, &id("autodetect-indents")));
    assert!(!h.exists(cx, &id("tags-enabled")));
    assert!(h.exists(cx, &id("warning")));
    assert_eq!(input(&h, cx, "right-margin"), "120");
    click(&h, cx, "warning-disable");
    assert!(!h.exists(cx, &id("warning")));
    assert_eq!(
        h.label(cx, &id("autodetect-indents")).as_deref(),
        Some("未勾选")
    );
    enter(&h, cx, "right-margin", "88");

    scheme(&h, cx, "scheme-project");
    assert_eq!(input(&h, cx, "right-margin"), "120");
    assert!(h.exists(cx, &id("warning")));
    enter(&h, cx, "right-margin", "137");
    click(&h, cx, "line-separator");
    click(&h, cx, "line-separator-windows");
    click(&h, cx, "wrap-on-typing");
    enter(&h, cx, "visual-guides", "80, 120");
    scheme(&h, cx, "scheme-default");
    assert_eq!(input(&h, cx, "right-margin"), "88");
    assert!(!h.exists(cx, &id("warning")));
    scheme(&h, cx, "scheme-project");
    assert_eq!(input(&h, cx, "right-margin"), "137");
    assert_eq!(h.raw_application(cx, IDE), None);
    assert_eq!(h.raw_project(cx, PROJECT), None);
    apply(&h, cx);

    let ide = h.raw_application(cx, IDE).unwrap();
    assert_eq!(ide["right_margin"], 88);
    assert_eq!(ide["autodetect_indents"], false);
    assert_eq!(ide["line_separator"], Value::Null);
    let project = h.raw_project(cx, PROJECT).unwrap();
    assert_eq!(project["right_margin"], 137);
    assert_eq!(project["line_separator"], "\r\n");
    assert_eq!(project["visual_guides"], json!([80, 120]));
    assert_eq!(project["wrap_when_typing_reaches_right_margin"], true);
    assert_eq!(h.raw_project(cx, IDE), None);
    assert_eq!(h.raw_application(cx, PROJECT), None);
    assert_eq!(h.raw_application(cx, CONFIG), None);
    assert_eq!(
        h.raw_project(cx, CONFIG),
        Some(json!({
            "use_per_project_settings": true,
            "preferred_project_code_style": "Default",
        }))
    );

    let reopened = h.open_again(cx);
    assert_eq!(
        reopened.label(cx, &id("scheme-combo")).as_deref(),
        Some("项目")
    );
    assert_eq!(input(&reopened, cx, "right-margin"), "137");
    scheme(&reopened, cx, "scheme-default");
    enter(&reopened, cx, "right-margin", "108");
    reopened.discard(cx);
    assert!(!reopened.dirty(cx));
    assert_eq!(
        reopened.label(cx, &id("scheme-combo")).as_deref(),
        Some("项目")
    );
    assert_eq!(input(&reopened, cx, "right-margin"), "137");
    scheme(&reopened, cx, "scheme-default");
    assert_eq!(input(&reopened, cx, "right-margin"), "88");
    assert!(!reopened.exists(cx, &id("warning")));
    h.cleanup();
}

#[gpui_kit::test]
fn editor_code_style_formatter_normalizes_patterns_and_validates_enabled_markers(
    cx: &mut TestAppContext,
) {
    let h = SettingsHarness::open(cx, PAGE, 884., 692.);
    click(&h, cx, "tab-formatter");
    assert_eq!(input(&h, cx, "patterns"), "");
    assert_eq!(input(&h, cx, "off-input"), "@formatter:off");
    assert_eq!(input(&h, cx, "on-input"), "@formatter:on");
    assert_eq!(h.label(cx, &id("tags-enabled")).as_deref(), Some("已勾选"));
    assert_eq!(h.label(cx, &id("regex-accept")).as_deref(), Some("未勾选"));

    enter(&h, cx, "off-input", "should not save");
    click(&h, cx, "tags-enabled");
    click(&h, cx, "regex-accept");
    enter(&h, cx, "patterns", " b; a ;; a ");
    apply(&h, cx);
    assert_eq!(input(&h, cx, "patterns"), "a;a;b");
    let saved = h.raw_application(cx, IDE).unwrap();
    assert_eq!(saved["do_not_format"], json!(["a", "a", "b"]));
    assert_eq!(saved["formatter_tags_enabled"], false);
    assert_eq!(saved["formatter_off_tag"], "@formatter:off");
    assert_eq!(saved["formatter_tags_accept_regexp"], false);
    enter(&h, cx, "patterns", "b ;a;; a");
    assert!(!h.dirty(cx));
    click(&h, cx, "patterns-expand");
    h.update_window(cx, |window, cx, _| {
        assert!(window.try_find(id("patterns-multiline")).is_some());
        window.press("ctrl-a", cx);
        window.input("z", cx);
        window.press("enter", cx);
        window.input("y", cx);
    });
    click(&h, cx, "patterns-expand");
    assert_eq!(input(&h, cx, "patterns"), "z;y");

    click(&h, cx, "tags-enabled");
    enter(&h, cx, "off-input", "[");
    click(&h, cx, "regex-accept");
    let error = h.apply(cx).expect("invalid marker must block Apply");
    assert!(error.contains("无效的正则表达式"), "{error}");
    assert!(h.dirty(cx));
    assert_eq!(input(&h, cx, "off-input"), "[");
    assert_eq!(h.raw_application(cx, IDE), Some(saved));
    enter(&h, cx, "off-input", "");
    enter(&h, cx, "on-input", "@on+");
    apply(&h, cx);
    assert_eq!(input(&h, cx, "off-input"), "@formatter:off");
    let saved = h.raw_application(cx, IDE).unwrap();
    assert_eq!(saved["formatter_off_tag"], "@formatter:off");
    assert_eq!(saved["formatter_on_tag"], "@on+");
    assert_eq!(saved["formatter_tags_accept_regexp"], true);
    assert_eq!(saved["do_not_format"], json!(["y", "z"]));
    h.cleanup();
}

#[gpui_kit::test]
fn editor_code_style_blocks_apply_for_an_invalid_inactive_scheme(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE, 884., 692.);
    enter(&h, cx, "visual-guides", "80,1001");
    scheme(&h, cx, "scheme-project");
    enter(&h, cx, "right-margin", "1000");
    let error = h
        .apply(cx)
        .expect("IDE scheme's invalid guide must block all writes");
    assert!(
        error.contains("默认 (IDE)") && error.contains("1001"),
        "{error}"
    );
    assert_eq!(h.raw_project(cx, CONFIG), None);
    assert_eq!(h.raw_project(cx, PROJECT), None);
    scheme(&h, cx, "scheme-default");
    assert_eq!(input(&h, cx, "visual-guides"), "80,1001");
    enter(&h, cx, "visual-guides", "0,1000");
    enter(&h, cx, "right-margin", "0");
    apply(&h, cx);
    let ide = h.raw_application(cx, IDE).unwrap();
    assert_eq!(ide["visual_guides"], json!([0, 1000]));
    assert_eq!(ide["right_margin"], 0);
    assert_eq!(h.raw_project(cx, PROJECT).unwrap()["right_margin"], 1000);
    h.update_window(cx, |_, cx, _| {
        let app = keyide_ui::api::host::host_application(cx).unwrap();
        for invalid in [
            json!(false),
            json!({"line_separator": "bad"}),
            json!({"right_margin": 1001}),
            json!({"visual_guides": [-1]}),
            json!({"do_not_format": [1]}),
            json!({"formatter_tags_enabled": "yes"}),
        ] {
            assert!(
                app.settings_service()
                    .set_raw(IDE, SettingScope::Application, invalid)
                    .is_err()
            );
        }
    });
    assert_eq!(h.raw_application(cx, IDE), Some(ide));
    h.cleanup();
}

#[gpui_kit::test]
fn editor_code_style_scheme_actions_copy_rename_restore_and_delete_real_values(
    cx: &mut TestAppContext,
) {
    let h = SettingsHarness::open(cx, PAGE, 884., 692.);
    enter(&h, cx, "right-margin", "96");
    action(&h, cx, "copy-to-project");
    click(&h, cx, "action-cancel");
    assert_eq!(h.label(cx, &id("scheme-combo")).as_deref(), Some("默认"));
    action(&h, cx, "copy-to-project");
    click(&h, cx, "action-ok");
    assert_eq!(h.label(cx, &id("scheme-combo")).as_deref(), Some("项目"));
    assert_eq!(input(&h, cx, "right-margin"), "96");
    enter(&h, cx, "right-margin", "101");

    action(&h, cx, "copy-to-ide");
    click(&h, cx, "action-ok");
    assert_eq!(
        h.label(cx, &id("action-ok-error")).as_deref(),
        Some("名称不得为空")
    );
    enter(&h, cx, "scheme-name", "Default");
    click(&h, cx, "action-ok");
    assert!(h.exists(cx, &id("scheme-dialog")));
    enter(&h, cx, "scheme-name", "Team");
    click(&h, cx, "action-ok");
    assert_eq!(h.label(cx, &id("scheme-combo")).as_deref(), Some("Team"));
    action(&h, cx, "rename");
    enter(&h, cx, "scheme-name", "Shared");
    click(&h, cx, "action-ok");
    apply(&h, cx);
    assert_eq!(h.raw_application(cx, IDE).unwrap()["right_margin"], 96);
    assert_eq!(h.raw_project(cx, PROJECT).unwrap()["right_margin"], 101);
    let named = h.raw_application(cx, NAMED).unwrap();
    assert_eq!(named["Shared"]["right_margin"], 101);
    assert!(named.get("Team").is_none());

    let reopened = h.open_again(cx);
    assert_eq!(
        reopened.label(cx, &id("scheme-combo")).as_deref(),
        Some("Shared")
    );
    action(&reopened, cx, "duplicate");
    enter(&reopened, cx, "scheme-name", "Shared");
    click(&reopened, cx, "action-ok");
    assert_eq!(
        reopened.label(cx, &id("action-ok-error")).as_deref(),
        Some("名称已被使用。请更改为唯一名称。")
    );
    click(&reopened, cx, "action-cancel");
    action(&reopened, cx, "delete");
    click(&reopened, cx, "action-ok");
    assert_eq!(
        reopened.label(cx, &id("scheme-combo")).as_deref(),
        Some("默认")
    );
    action(&reopened, cx, "restore-defaults");
    click(&reopened, cx, "action-ok");
    apply(&reopened, cx);
    assert_eq!(
        reopened.raw_application(cx, IDE).unwrap()["right_margin"],
        120
    );
    assert_eq!(reopened.raw_application(cx, NAMED), Some(json!({})));
    assert_eq!(
        reopened.raw_project(cx, PROJECT).unwrap()["right_margin"],
        101
    );
    h.cleanup();
}
