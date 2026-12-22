//! `editor.reader-mode`（阅读器模式）页行为/持久化/联动与几何测试。
//!
//! 使用新页面公共框架的 `SettingsHarness` 测试底座；覆盖：
//! 1. 真实默认值、全页禁用联动（`enabled` / `enable_visual_formatting` / 单选控制下拉）、
//!    选择方案菜单/遮罩、Apply 稀疏写 Project 作用域并清脏、重开读回、discard 恢复；
//! 2. 页面与控件相对页面原点几何（复选框/单选槽位 16×16、行距 29px、下拉 132×28、
//!    标签 x 偏移 24px、说明行占位、分组标题位置与禁用态几何稳定）。
use super::support::SettingsHarness;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{App, Entity, TestAppContext, Window};
use keyide_platform::serde_json::json;
use keyide_ui::api::settings::pages::SettingsPagesHost as IdeaSettingsPages;
use keyide_ui::api::settings::ui::SettingsPagesController as _;
const PAGE_ID: &str = "editor.reader-mode";
const PREFIX: &str = "idea.settings.reader-mode";
const ROOT_ID: &str = "settings-editor-reader-mode-page";
fn elem(suffix: &str) -> String {
    format!("settings-editor-reader-mode-{suffix}")
}
fn field(pages: &Entity<IdeaSettingsPages>, cx: &App, name: &str) -> Option<String> {
    pages.read(cx).form_field_value(PAGE_ID, name)
}
fn label_of(window: &Window, id: &str) -> Option<String> {
    window
        .try_find(id.to_string())
        .and_then(|snapshot| snapshot.label().map(str::to_string))
}
fn dirty(harness: &SettingsHarness, cx: &App) -> bool {
    let controller = harness.view.read(cx).pages_controller();
    controller.borrow().page_dirty(PAGE_ID, cx)
}
#[gpui_kit::test]
fn reader_mode_page_defaults_toggles_apply_persist_and_reset(cx: &mut TestAppContext) {
    let harness = SettingsHarness::open(cx, PAGE_ID, 884., 692.);
    harness.update_window(cx, |window, cx, h| {
        window.render_frame(cx);
        assert!(window.try_find(ROOT_ID).is_some());
        for suffix in [
            "enabled",
            "enabled-comment",
            "group-title",
            "show_rendered_docs",
            "show_warnings",
            "show_ligatures",
            "increase_line_spacing",
            "show_inlay_hints",
            "enable_visual_formatting",
            "use-active",
            "choose-scheme",
            "visual_formatting_chosen_scheme",
        ] {
            assert!(window.try_find(elem(suffix)).is_some(), "缺少控件 {suffix}");
        }
        assert_eq!(
            label_of(window, &elem("enabled")).as_deref(),
            Some("已勾选")
        );
        assert_eq!(
            label_of(window, &elem("enabled-label")).as_deref(),
            Some("进入阅读器模式")
        );
        assert_eq!(
            label_of(window, &elem("show_warnings")).as_deref(),
            Some("未勾选")
        );
        assert_eq!(
            label_of(window, &elem("increase_line_spacing-right-comment")).as_deref(),
            Some("增大 1.2")
        );
        assert_eq!(
            label_of(window, &elem("use-active")).as_deref(),
            Some("已选择")
        );
        assert_eq!(
            label_of(window, &elem("choose-scheme")).as_deref(),
            Some("未选择")
        );
        // 真实默认值（源码 ReaderModeSettings.State 默认，Project 作用域）。
        for (name, expected) in [
            ("enabled", "true"),
            ("show_rendered_docs", "true"),
            ("show_warnings", "false"),
            ("show_ligatures", "false"),
            ("increase_line_spacing", "false"),
            ("show_inlay_hints", "true"),
            ("enable_visual_formatting", "true"),
            ("use_active_scheme_for_visual_formatting", "true"),
        ] {
            assert_eq!(
                field(&h.pages, cx, name).as_deref(),
                Some(expected),
                "默认字段 {name}"
            );
        }
        assert_eq!(
            field(&h.pages, cx, "visual_formatting_chosen_scheme").as_deref(),
            Some(r#"{"name":"Default","is_project_level":false}"#)
        );
        assert!(!dirty(h, cx));
        // 默认 `Use active scheme`：下拉禁用，点击不打开菜单、不产生脏态。
        window.click(elem("visual_formatting_chosen_scheme"), cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find(elem("visual_formatting_chosen_scheme-menu"))
                .is_none()
        );
        assert!(!dirty(h, cx));
        // 取消顶部 Enable：整页其余控件禁用；点击禁用控件不改变草稿；恢复后回到干净。
        window.click(elem("enabled"), cx);
        window.render_frame(cx);
        assert_eq!(field(&h.pages, cx, "enabled").as_deref(), Some("false"));
        assert!(dirty(h, cx));
        window.click(elem("show_warnings"), cx);
        window.render_frame(cx);
        assert_eq!(
            field(&h.pages, cx, "show_warnings").as_deref(),
            Some("false")
        );
        window.click(elem("enable_visual_formatting"), cx);
        window.render_frame(cx);
        assert_eq!(
            field(&h.pages, cx, "enable_visual_formatting").as_deref(),
            Some("true")
        );
        window.click(elem("choose-scheme"), cx);
        window.render_frame(cx);
        assert_eq!(
            field(&h.pages, cx, "use_active_scheme_for_visual_formatting").as_deref(),
            Some("true")
        );
        window.click(elem("enabled"), cx);
        window.render_frame(cx);
        assert!(!dirty(h, cx));
        // 关闭视觉格式：两个单选禁用；重新开启后可选 Choose scheme 启用下拉。
        window.click(elem("enable_visual_formatting"), cx);
        window.render_frame(cx);
        window.click(elem("choose-scheme"), cx);
        window.render_frame(cx);
        assert_eq!(
            field(&h.pages, cx, "use_active_scheme_for_visual_formatting").as_deref(),
            Some("true")
        );
        window.click(elem("enable_visual_formatting"), cx);
        window.render_frame(cx);
        window.click(elem("choose-scheme"), cx);
        window.render_frame(cx);
        assert_eq!(
            field(&h.pages, cx, "use_active_scheme_for_visual_formatting").as_deref(),
            Some("false")
        );
        assert_eq!(
            label_of(window, &elem("choose-scheme")).as_deref(),
            Some("已选择")
        );
        // 下拉启用：打开菜单展示唯一真实方案「默认 IDE」，遮罩关闭后重开并选择方案。
        window.click(elem("visual_formatting_chosen_scheme"), cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find(elem("visual_formatting_chosen_scheme-menu"))
                .is_some()
        );
        assert!(
            window
                .try_find(elem("visual_formatting_chosen_scheme-option-default"))
                .is_some()
        );
        assert_eq!(
            label_of(
                window,
                &elem("visual_formatting_chosen_scheme-option-default")
            )
            .as_deref(),
            Some("默认 IDE")
        );
        window.click(elem("menu-backdrop"), cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find(elem("visual_formatting_chosen_scheme-menu"))
                .is_none()
        );
        window.click(elem("visual_formatting_chosen_scheme"), cx);
        window.render_frame(cx);
        window.click(elem("visual_formatting_chosen_scheme-option-default"), cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find(elem("visual_formatting_chosen_scheme-menu"))
                .is_none()
        );
        // 修改多个字段并 Apply：稀疏写 Project 作用域，清脏并显示已应用消息。
        for suffix in ["show_warnings", "show_ligatures", "increase_line_spacing"] {
            window.click(elem(suffix), cx);
            window.render_frame(cx);
        }
        window.click(elem("show_inlay_hints"), cx);
        window.render_frame(cx);
        assert!(dirty(h, cx));
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(h.view_message(window), Some("设置已应用".to_string()));
        assert!(!dirty(h, cx));
    });
    // 持久化：只写变化的 Project 键；未改字段与应用作用域均无显式写入。
    for (key, expected) in [
        ("show_warnings", json!(true)),
        ("show_ligatures", json!(true)),
        ("increase_line_spacing", json!(true)),
        ("show_inlay_hints", json!(false)),
        ("use_active_scheme_for_visual_formatting", json!(false)),
    ] {
        assert_eq!(
            harness.raw_project(cx, &format!("{PREFIX}.{key}")),
            Some(expected),
            "Project 键 {key}"
        );
    }
    for key in [
        "enabled",
        "show_rendered_docs",
        "enable_visual_formatting",
        "visual_formatting_chosen_scheme",
    ] {
        assert_eq!(
            harness.raw_project(cx, &format!("{PREFIX}.{key}")),
            None,
            "未变化字段不应写盘: {key}"
        );
    }
    assert_eq!(
        harness.raw_application(cx, &format!("{PREFIX}.show_warnings")),
        None
    );
    // schema 校验：方案对象类型非法时 SettingsService 拒绝写入（Project 作用域保留原值）。
    let rejected = harness.update_window(cx, |_, cx, _| {
        let project = keyide_ui::api::host::host_project(cx).expect("工程上下文");
        project.settings_service().set_raw(
            &format!("{PREFIX}.visual_formatting_chosen_scheme"),
            keyide_platform::settings::SettingScope::Project,
            json!("not-an-object"),
        )
    });
    assert!(
        rejected
            .as_ref()
            .is_err_and(|error| error.to_string().contains("方案")),
        "非法方案类型应被 schema 拒绝: {rejected:?}"
    );
    assert_eq!(
        harness.raw_project(cx, &format!("{PREFIX}.visual_formatting_chosen_scheme")),
        None
    );
    // 重开读回：新窗口反映已持久化值、不脏；无页内重置按钮。
    let reopened = harness.open_again(cx);
    reopened.update_window(cx, |window, cx, h| {
        window.render_frame(cx);
        assert_eq!(
            field(&h.pages, cx, "show_warnings").as_deref(),
            Some("true")
        );
        assert_eq!(
            field(&h.pages, cx, "show_ligatures").as_deref(),
            Some("true")
        );
        assert_eq!(
            field(&h.pages, cx, "increase_line_spacing").as_deref(),
            Some("true")
        );
        assert_eq!(
            field(&h.pages, cx, "show_inlay_hints").as_deref(),
            Some("false")
        );
        assert_eq!(
            field(&h.pages, cx, "use_active_scheme_for_visual_formatting").as_deref(),
            Some("false")
        );
        assert_eq!(
            label_of(window, &elem("choose-scheme")).as_deref(),
            Some("已选择")
        );
        assert!(!dirty(h, cx));
        // 修改草稿后 discard_page 恢复持久值并清脏。
        window.click(elem("show_rendered_docs"), cx);
        window.render_frame(cx);
        assert_eq!(
            field(&h.pages, cx, "show_rendered_docs").as_deref(),
            Some("false")
        );
        assert!(dirty(h, cx));
        h.view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page(PAGE_ID, window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        assert_eq!(
            field(&h.pages, cx, "show_rendered_docs").as_deref(),
            Some("true")
        );
        assert_eq!(
            field(&h.pages, cx, "show_warnings").as_deref(),
            Some("true")
        );
        assert!(!dirty(h, cx));
    });
    reopened.cleanup();
    harness.cleanup();
}
#[gpui_kit::test]
fn reader_mode_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    let harness = SettingsHarness::open(cx, PAGE_ID, 884., 692.);
    harness.update_window(cx, |window, cx, h| {
        window.render_frame(cx);
        assert_eq!(h.page_bounds(window), (272., 85., 596., 540.));
        // 盒几何：页面/注释/标题/11 个复选框与单选槽位/方案下拉（与实测表一致）。
        h.assert_geometry(
            window,
            &[
                ("settings-editor-reader-mode-page", (0., 0., 596., 540.)),
                ("settings-editor-reader-mode-enabled", (0., 0., 16., 16.)),
                (
                    "settings-editor-reader-mode-enabled-comment",
                    (24., 26., 560., 36.),
                ),
                (
                    "settings-editor-reader-mode-show_rendered_docs",
                    (48., 92., 16., 16.),
                ),
                (
                    "settings-editor-reader-mode-show_warnings",
                    (48., 121., 16., 16.),
                ),
                (
                    "settings-editor-reader-mode-show_ligatures",
                    (48., 150., 16., 16.),
                ),
                (
                    "settings-editor-reader-mode-increase_line_spacing",
                    (48., 179., 16., 16.),
                ),
                (
                    "settings-editor-reader-mode-show_inlay_hints",
                    (48., 208., 16., 16.),
                ),
                (
                    "settings-editor-reader-mode-enable_visual_formatting",
                    (24., 237., 16., 16.),
                ),
                (
                    "settings-editor-reader-mode-use-active",
                    (48., 266., 16., 16.),
                ),
                (
                    "settings-editor-reader-mode-choose-scheme",
                    (48., 301., 16., 16.),
                ),
                (
                    "settings-editor-reader-mode-visual_formatting_chosen_scheme",
                    (173., 295., 132., 28.),
                ),
            ],
        );
        // 分组标题为普通 13px 文本（宽度随中文文案自适应），起点与行高固定。
        let (gx, gy, gw, gh) = h.rel_bounds(window, &elem("group-title"));
        assert_eq!((gx, gy, gh), (24., 70., 16.));
        assert!(gw > 0.);
        // 标签起点：盒右 8px（x = 盒 x + 24），行高 16，虚线说明在固定 x=205。
        for (id_suffix, x, y) in [
            ("enabled-label", 24., 0.),
            ("show_rendered_docs-label", 72., 92.),
            ("show_warnings-label", 72., 121.),
            ("show_ligatures-label", 72., 150.),
            ("increase_line_spacing-label", 72., 179.),
            ("show_inlay_hints-label", 72., 208.),
            ("enable_visual_formatting-label", 48., 237.),
            ("use-active-label", 72., 266.),
            ("choose-scheme-label", 72., 301.),
        ] {
            let id = elem(id_suffix);
            let (bx, by, bw, bh) = h.rel_bounds(window, &id);
            assert_eq!((bx, by, bh), (x, y, 16.), "标签 {id_suffix} 位置/行高");
            assert!(bw > 0., "标签 {id_suffix} 宽度应非零");
        }
        let (rx, ry, _, rh) = h.rel_bounds(window, &elem("increase_line_spacing-right-comment"));
        assert_eq!((rx, ry, rh), (205., 179., 16.));
        // 禁用态几何保持 0 偏移（取消 Enable 后下拉仍处于同一盒）。
        window.click(elem("enabled"), cx);
        window.render_frame(cx);
        h.assert_geometry(
            window,
            &[
                (
                    "settings-editor-reader-mode-visual_formatting_chosen_scheme",
                    (173., 295., 132., 28.),
                ),
                (
                    "settings-editor-reader-mode-show_warnings",
                    (48., 121., 16., 16.),
                ),
            ],
        );
        assert!(
            window
                .try_find(elem("visual_formatting_chosen_scheme-menu"))
                .is_none()
        );
    });
    harness.cleanup();
}
