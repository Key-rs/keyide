//! `vcs.log`（日志 / Log）页行为/持久化/校验与几何测试。
//!
//! 参考：`.scratch/idea-ref/settings/vcs.log.png`（884×692 真实 Log 页）与
//! `.scratch/specs/vcs-log.md`；使用公共框架 `SettingsHarness` + 声明式 `form` 页。

use super::support::SettingsHarness;
use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;
use keyide_platform::serde_json::{Value, json};
use keyide_platform::settings::SettingScope;

const PAGE_ID: &str = "vcs.log";
const PREFIX: &str = "idea.settings.vcs.log";

fn elem(suffix: &str) -> String {
    format!("settings-vcs-log-{suffix}")
}

fn page_key(field: &str) -> String {
    format!("{PREFIX}.{field}")
}

fn enable_git(h: &SettingsHarness) {
    std::fs::create_dir_all(h.base.join("project").join(".git")).unwrap();
}

#[gpui_kit::test]
fn vcs_log_page_defaults_linkage_groups_and_columns(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE_ID, 884., 1040.);
    h.render(cx);
    assert!(h.exists(cx, &elem("page")));
    assert!(!h.exists(cx, "settings-generic-page-vcs.log"));

    // 无 Git 根：仅 View Options 可见；高度 540。
    assert!(!h.exists(cx, &elem("indexing_enabled")));
    assert!(!h.exists(cx, &elem("file_history_show_details")));
    h.update_window(cx, |window, _, h| {
        assert_eq!(h.page_bounds(window).3, 540.);
    });
    enable_git(&h);
    h.render(cx);
    assert!(h.exists(cx, &elem("indexing_enabled")));
    assert!(h.exists(cx, &elem("file_history_show_details")));
    h.update_window(cx, |window, _, h| {
        assert_eq!(h.page_bounds(window).3, 870.);
    });

    for (name, expected) in [
        ("app_compact_references_view", "true"),
        ("app_show_tag_names", "false"),
        ("app_prefer_commit_date", "false"),
        ("app_labels_left_aligned", "false"),
        ("app_show_changes_from_parents", "false"),
        ("app_show_issue_preview_on_hover", "true"),
        ("app_show_issue_preview_on_hover_delay", "500"),
        ("app_show_diff_preview", "false"),
        ("app_diff_preview_vertical_split", "true"),
        (
            "app_column_order",
            r#"["Default.Root","Default.Subject","Default.Author","Default.Date"]"#,
        ),
        ("app_column_visibility", "{}"),
        ("indexing_enabled", "true"),
        ("file_history_show_details", "false"),
        ("file_history_show_root_names", "false"),
        ("file_history_show_diff_preview", "true"),
        ("file_history_diff_preview_vertical_split", "false"),
        (
            "file_history_column_order",
            r#"["Default.Root","Default.Author","Default.Date","Default.Subject"]"#,
        ),
        ("file_history_column_visibility", "{}"),
    ] {
        assert_eq!(h.field(cx, name), expected, "默认字段 {name}");
    }
    assert_eq!(
        h.input_text(cx, "app_show_issue_preview_on_hover_delay"),
        "500"
    );
    assert_eq!(
        h.label(cx, &elem("app_show_issue_preview_on_hover_delay-unit"))
            .as_deref(),
        Some("毫秒")
    );
    assert_eq!(
        h.label(cx, &elem("indexing-comment")).as_deref(),
        Some("改进 IDE 中对变更历史记录的处理")
    );
    for (id, state) in [
        ("app_compact_references_view", "已勾选"),
        ("app_show_tag_names", "未勾选"),
        ("app_prefer_commit_date", "未勾选"),
        ("app_labels_left_aligned", "未勾选"),
        ("app_show_changes_from_parents", "未勾选"),
        ("app_show_issue_preview_on_hover", "已勾选"),
        ("app_show_diff_preview", "未勾选"),
        ("app-column-author", "已勾选"),
        ("app-column-hash", "未勾选"),
        ("app-column-date", "已勾选"),
        ("app-column-gpg", "未勾选"),
        ("indexing_enabled", "已勾选"),
        ("file_history_show_details", "未勾选"),
        ("file_history_show_root_names", "未勾选"),
        ("file_history_show_diff_preview", "已勾选"),
        ("file-history-column-author", "已勾选"),
        ("file-history-column-hash", "未勾选"),
        ("file-history-column-date", "已勾选"),
        ("file-history-column-gpg", "未勾选"),
    ] {
        assert_eq!(
            h.label(cx, &elem(id)).as_deref(),
            Some(state),
            "默认态 {id}"
        );
    }
    assert_eq!(
        h.label(cx, &elem("app-diff-location-bottom")).as_deref(),
        Some("已选择")
    );
    assert_eq!(
        h.label(cx, &elem("app-diff-location-right")).as_deref(),
        Some("未选择")
    );
    assert_eq!(
        h.label(cx, &elem("file-history-diff-location-bottom"))
            .as_deref(),
        Some("未选择")
    );
    assert_eq!(
        h.label(cx, &elem("file-history-diff-location-right"))
            .as_deref(),
        Some("已选择")
    );
    assert!(!h.dirty(cx));

    // App 位置组默认禁用；勾选 diff preview 后启用并可切换；禁用保值。
    h.click(cx, &elem("app-diff-location-right"));
    assert_eq!(
        h.label(cx, &elem("app-diff-location-right")).as_deref(),
        Some("未选择")
    );
    assert!(!h.dirty(cx));
    h.click(cx, &elem("app_show_diff_preview"));
    h.click(cx, &elem("app-diff-location-right"));
    assert_eq!(
        h.label(cx, &elem("app-diff-location-bottom")).as_deref(),
        Some("未选择")
    );
    assert_eq!(
        h.label(cx, &elem("app-diff-location-right")).as_deref(),
        Some("已选择")
    );
    assert_eq!(h.field(cx, "app_diff_preview_vertical_split"), "false");
    h.click(cx, &elem("app_show_diff_preview"));
    assert_eq!(
        h.label(cx, &elem("app-diff-location-right")).as_deref(),
        Some("已选择")
    );

    // File History 位置组独立。
    h.click(cx, &elem("file-history-diff-location-bottom"));
    assert_eq!(
        h.label(cx, &elem("file-history-diff-location-bottom"))
            .as_deref(),
        Some("已选择")
    );
    assert_eq!(
        h.field(cx, "file_history_diff_preview_vertical_split"),
        "true"
    );
    assert_eq!(h.field(cx, "app_diff_preview_vertical_split"), "false");

    // 列取消后重勾追加到 order 末尾；两套列状态独立。
    h.click(cx, &elem("app-column-author"));
    assert_eq!(
        h.field(cx, "app_column_order"),
        r#"["Default.Root","Default.Subject","Default.Date"]"#
    );
    h.click(cx, &elem("app-column-author"));
    assert_eq!(
        h.field(cx, "app_column_order"),
        r#"["Default.Root","Default.Subject","Default.Date","Default.Author"]"#
    );
    h.click(cx, &elem("app-column-hash"));
    assert_eq!(
        h.field(cx, "app_column_order"),
        r#"["Default.Root","Default.Subject","Default.Date","Default.Author","Default.Hash"]"#
    );
    assert_eq!(
        h.label(cx, &elem("file-history-column-author")).as_deref(),
        Some("已勾选")
    );
    assert_eq!(h.field(cx, "file_history_column_visibility"), "{}");

    // 延迟输入非法：阻止 Apply 且不写盘。
    h.set_page_input(cx, "app_show_issue_preview_on_hover_delay", "abc");
    assert!(h.dirty(cx));
    assert_eq!(h.apply(cx).as_deref(), Some("请输入数字"));
    assert_eq!(
        h.raw_application(cx, &page_key("app_show_issue_preview_on_hover_delay")),
        None
    );
    h.set_page_input(cx, "app_show_issue_preview_on_hover_delay", "2501");
    assert_eq!(h.apply(cx).as_deref(), Some("请输入 0 到 2500 的数字"));
    assert_eq!(
        h.raw_application(cx, &page_key("app_show_issue_preview_on_hover_delay")),
        None
    );
    h.discard(cx);
    assert_eq!(
        h.label(cx, &elem("app-column-author")).as_deref(),
        Some("已勾选")
    );
    assert_eq!(
        h.label(cx, &elem("app-column-hash")).as_deref(),
        Some("未勾选")
    );
    assert_eq!(
        h.label(cx, &elem("app_show_diff_preview")).as_deref(),
        Some("未勾选")
    );
    assert_eq!(
        h.label(cx, &elem("file-history-diff-location-right"))
            .as_deref(),
        Some("已选择")
    );
    assert!(!h.dirty(cx));
    h.finish();
}

#[gpui_kit::test]
fn vcs_log_page_apply_persist_schema_reset_and_reopen(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE_ID, 884., 1040.);
    enable_git(&h);
    h.render(cx);
    for id in [
        "app_compact_references_view",
        "app_show_tag_names",
        "app_show_issue_preview_on_hover",
        "file_history_show_details",
        "file_history_show_root_names",
        "file-history-diff-location-bottom",
        "indexing_enabled",
        "app-column-author",
        "app-column-author",
        "app-column-hash",
        "file-history-column-date",
        "app_show_diff_preview",
        "app-diff-location-right",
    ] {
        h.click(cx, &elem(id));
    }
    h.set_page_input(cx, "app_show_issue_preview_on_hover_delay", "750");
    assert!(h.dirty(cx));
    assert_eq!(h.apply(cx).as_deref(), Some("设置已应用"));
    assert!(!h.dirty(cx));

    for (name, expected) in [
        ("app_compact_references_view", json!(false)),
        ("app_show_tag_names", json!(true)),
        ("app_show_issue_preview_on_hover", json!(false)),
        ("app_show_issue_preview_on_hover_delay", json!(750)),
        ("app_show_diff_preview", json!(true)),
        ("app_diff_preview_vertical_split", json!(false)),
        (
            "app_column_order",
            json!([
                "Default.Root",
                "Default.Subject",
                "Default.Date",
                "Default.Author",
                "Default.Hash"
            ]),
        ),
        (
            "app_column_visibility",
            json!({"Default.Author": true, "Default.Hash": true}),
        ),
    ] {
        assert_eq!(
            h.raw_application(cx, &page_key(name)),
            Some(expected),
            "App {name}"
        );
    }
    for name in [
        "app_prefer_commit_date",
        "app_labels_left_aligned",
        "app_show_changes_from_parents",
    ] {
        assert_eq!(
            h.raw_application(cx, &page_key(name)),
            None,
            "稀疏 App {name}"
        );
    }
    for (name, expected) in [
        ("indexing_enabled", json!(false)),
        ("file_history_show_details", json!(true)),
        ("file_history_show_root_names", json!(true)),
        ("file_history_diff_preview_vertical_split", json!(true)),
        (
            "file_history_column_order",
            json!(["Default.Root", "Default.Author", "Default.Subject"]),
        ),
        (
            "file_history_column_visibility",
            json!({"Default.Date": false}),
        ),
    ] {
        assert_eq!(
            h.raw_project(cx, &page_key(name)),
            Some(expected),
            "Project {name}"
        );
    }
    assert_eq!(
        h.raw_project(cx, &page_key("file_history_show_diff_preview")),
        None
    );
    assert_eq!(h.raw_application(cx, &page_key("indexing_enabled")), None);
    assert_eq!(h.raw_project(cx, &page_key("app_show_tag_names")), None);

    // schema 直接写入：非法拒绝、合法接受；随后恢复页面持久状态。
    h.update_window(cx, |_, cx, _| {
        let project = keyide_ui::api::host::host_project(cx).expect("工程");
        let service = project.settings_service();
        let invalid: Vec<(&str, SettingScope, Value)> = vec![
            (
                "app_show_tag_names",
                SettingScope::Application,
                json!("true"),
            ),
            ("app_show_tag_names", SettingScope::Application, json!(1)),
            (
                "app_show_issue_preview_on_hover_delay",
                SettingScope::Application,
                json!("500"),
            ),
            (
                "app_show_issue_preview_on_hover_delay",
                SettingScope::Application,
                json!(-1),
            ),
            (
                "app_show_issue_preview_on_hover_delay",
                SettingScope::Application,
                json!(2501),
            ),
            (
                "app_show_issue_preview_on_hover_delay",
                SettingScope::Application,
                json!(1.5),
            ),
            (
                "app_column_order",
                SettingScope::Application,
                json!("Default.Author"),
            ),
            (
                "app_column_order",
                SettingScope::Application,
                json!(["Default.Author", 1]),
            ),
            (
                "app_column_visibility",
                SettingScope::Application,
                json!([]),
            ),
            (
                "app_column_visibility",
                SettingScope::Application,
                json!({"Default.Author": 1}),
            ),
            ("indexing_enabled", SettingScope::Project, json!("false")),
            (
                "file_history_column_order",
                SettingScope::Project,
                json!({}),
            ),
            (
                "file_history_column_visibility",
                SettingScope::Project,
                json!({"Default.Date": "yes"}),
            ),
        ];
        for (field, scope, value) in invalid {
            assert!(
                service
                    .set_raw(&page_key(field), scope, value.clone())
                    .is_err(),
                "非法值应拒绝: {field}"
            );
        }
        for (field, scope, value) in [
            (
                "app_show_issue_preview_on_hover_delay",
                SettingScope::Application,
                json!(0),
            ),
            (
                "app_show_issue_preview_on_hover_delay",
                SettingScope::Application,
                json!(2500),
            ),
            (
                "app_column_order",
                SettingScope::Application,
                json!(["Default.Author"]),
            ),
            (
                "app_column_visibility",
                SettingScope::Application,
                json!({"Default.Author": false}),
            ),
            ("indexing_enabled", SettingScope::Project, json!(true)),
            (
                "file_history_column_visibility",
                SettingScope::Project,
                json!({"Default.Date": true}),
            ),
        ] {
            service
                .set_raw(&page_key(field), scope, value.clone())
                .unwrap_or_else(|error| panic!("合法值 {field}: {error}"));
        }
        for (field, scope, value) in [
            (
                "app_show_issue_preview_on_hover_delay",
                SettingScope::Application,
                json!(750),
            ),
            (
                "app_column_order",
                SettingScope::Application,
                json!([
                    "Default.Root",
                    "Default.Subject",
                    "Default.Date",
                    "Default.Author",
                    "Default.Hash"
                ]),
            ),
            (
                "app_column_visibility",
                SettingScope::Application,
                json!({"Default.Author": true, "Default.Hash": true}),
            ),
            ("indexing_enabled", SettingScope::Project, json!(false)),
            (
                "file_history_column_visibility",
                SettingScope::Project,
                json!({"Default.Date": false}),
            ),
        ] {
            service
                .set_raw(&page_key(field), scope, value)
                .expect("恢复持久状态");
        }
    });

    h.click(cx, &elem("app_compact_references_view"));
    h.set_page_input(cx, "app_show_issue_preview_on_hover_delay", "123");
    assert!(h.dirty(cx));
    h.discard(cx);
    assert_eq!(
        h.label(cx, &elem("app_compact_references_view")).as_deref(),
        Some("未勾选")
    );
    assert_eq!(
        h.label(cx, &elem("app_show_tag_names")).as_deref(),
        Some("已勾选")
    );
    assert_eq!(
        h.input_text(cx, "app_show_issue_preview_on_hover_delay"),
        "750"
    );
    assert_eq!(
        h.label(cx, &elem("file-history-column-date")).as_deref(),
        Some("未勾选")
    );
    assert!(!h.dirty(cx));

    let reopened = h.open_again(cx);
    reopened.render(cx);
    assert_eq!(
        reopened
            .label(cx, &elem("app_compact_references_view"))
            .as_deref(),
        Some("未勾选")
    );
    assert_eq!(
        reopened.label(cx, &elem("app_show_tag_names")).as_deref(),
        Some("已勾选")
    );
    assert_eq!(
        reopened
            .label(cx, &elem("app_show_diff_preview"))
            .as_deref(),
        Some("已勾选")
    );
    assert_eq!(
        reopened
            .label(cx, &elem("app-diff-location-right"))
            .as_deref(),
        Some("已选择")
    );
    assert_eq!(
        reopened.input_text(cx, "app_show_issue_preview_on_hover_delay"),
        "750"
    );
    assert_eq!(
        reopened.label(cx, &elem("indexing_enabled")).as_deref(),
        Some("未勾选")
    );
    assert_eq!(
        reopened
            .label(cx, &elem("file_history_show_details"))
            .as_deref(),
        Some("已勾选")
    );
    assert_eq!(
        reopened
            .label(cx, &elem("file-history-diff-location-bottom"))
            .as_deref(),
        Some("已选择")
    );
    assert_eq!(
        reopened
            .label(cx, &elem("file-history-column-date"))
            .as_deref(),
        Some("未勾选")
    );
    assert_eq!(
        reopened
            .label(cx, &elem("file-history-column-hash"))
            .as_deref(),
        Some("未勾选")
    );
    assert_eq!(
        reopened.label(cx, &elem("app-column-hash")).as_deref(),
        Some("已勾选")
    );
    reopened.finish();
    h.cleanup();
}

#[gpui_kit::test]
fn vcs_log_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE_ID, 884., 692.);
    enable_git(&h);
    h.update_window(cx, |window, cx, h| {
        window.render_frame(cx);
        assert_eq!(h.page_origin(window), (272., 85.));
        let (_, _, width, height) = h.page_bounds(window);
        assert_eq!((width, height), (582., 870.));
        for (id, x, y) in [
            ("settings-vcs-log-view-options-title", 0., 0.),
            ("settings-vcs-log-app-columns-title", 24., 292.),
            ("settings-vcs-log-indexing-title", 0., 457.),
            ("settings-vcs-log-file-history-title", 0., 557.),
            ("settings-vcs-log-file-history-columns-title", 24., 722.),
        ] {
            let (dx, dy, _, dh) = h.rel_bounds(window, id);
            assert_eq!((dx, dy, dh), (x, y, 16.), "标题 {id}");
        }
        h.assert_geometry(
            window,
            &[
                ("settings-vcs-log-view-options-line", (83., 9., 499., 1.)),
                ("settings-vcs-log-app-columns-line", (122., 301., 460., 1.)),
                ("settings-vcs-log-indexing-line", (56., 466., 526., 1.)),
                ("settings-vcs-log-file-history-line", (86., 566., 496., 1.)),
                (
                    "settings-vcs-log-file-history-columns-line",
                    (122., 731., 460., 1.),
                ),
                (
                    "settings-vcs-log-app_compact_references_view",
                    (24., 29., 16., 16.),
                ),
                ("settings-vcs-log-app_show_tag_names", (24., 58., 16., 16.)),
                (
                    "settings-vcs-log-app_prefer_commit_date",
                    (24., 87., 16., 16.),
                ),
                (
                    "settings-vcs-log-app_labels_left_aligned",
                    (24., 116., 16., 16.),
                ),
                (
                    "settings-vcs-log-app_show_changes_from_parents",
                    (24., 145., 16., 16.),
                ),
                (
                    "settings-vcs-log-app_show_issue_preview_on_hover",
                    (24., 179., 16., 16.),
                ),
                (
                    "settings-vcs-log-app_show_issue_preview_on_hover_delay",
                    (365., 174., 66., 28.),
                ),
                (
                    "settings-vcs-log-app_show_issue_preview_on_hover_delay-unit",
                    (445., 180., 50., 16.),
                ),
                (
                    "settings-vcs-log-app_show_diff_preview",
                    (24., 214., 16., 16.),
                ),
                (
                    "settings-vcs-log-app-diff-location-label",
                    (48., 243., 60., 16.),
                ),
                (
                    "settings-vcs-log-app-diff-location-bottom",
                    (116., 243., 16., 16.),
                ),
                (
                    "settings-vcs-log-app-diff-location-right",
                    (199., 243., 16., 16.),
                ),
                ("settings-vcs-log-app-column-author", (48., 321., 16., 16.)),
                ("settings-vcs-log-app-column-hash", (48., 350., 16., 16.)),
                ("settings-vcs-log-app-column-date", (48., 379., 16., 16.)),
                ("settings-vcs-log-app-column-gpg", (48., 408., 16., 16.)),
                ("settings-vcs-log-indexing_enabled", (24., 486., 16., 16.)),
                ("settings-vcs-log-indexing-comment", (48., 509., 420., 15.)),
                (
                    "settings-vcs-log-file_history_show_details",
                    (24., 586., 16., 16.),
                ),
                (
                    "settings-vcs-log-file_history_show_root_names",
                    (24., 615., 16., 16.),
                ),
                (
                    "settings-vcs-log-file_history_show_diff_preview",
                    (24., 644., 16., 16.),
                ),
                (
                    "settings-vcs-log-file-history-diff-location-label",
                    (48., 673., 60., 16.),
                ),
                (
                    "settings-vcs-log-file-history-diff-location-bottom",
                    (116., 673., 16., 16.),
                ),
                (
                    "settings-vcs-log-file-history-diff-location-right",
                    (199., 673., 16., 16.),
                ),
                (
                    "settings-vcs-log-file-history-column-author",
                    (48., 751., 16., 16.),
                ),
                (
                    "settings-vcs-log-file-history-column-hash",
                    (48., 780., 16., 16.),
                ),
                (
                    "settings-vcs-log-file-history-column-date",
                    (48., 809., 16., 16.),
                ),
                (
                    "settings-vcs-log-file-history-column-gpg",
                    (48., 838., 16., 16.),
                ),
            ],
        );
    });
    h.finish();
}
