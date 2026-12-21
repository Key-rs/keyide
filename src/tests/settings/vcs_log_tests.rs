//! `vcs.log`（日志 / Log）页行为/持久化/校验与几何测试。
//!
//! 参考：`.scratch/idea-ref/settings/vcs.log.png`（884×692 真实 Log 页）与
//! `.scratch/specs/vcs-log.md`；使用公共框架 `SettingsHarness`。

use super::support::SettingsHarness;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{App, Entity, TestAppContext, Window};
use keyide_platform::serde_json::{Value, json};
use keyide_platform::settings::SettingScope;
use keyide_product_idea::settings_pages::IdeaSettingsPages;
use keyide_ui::settings::ui::SettingsPagesController as _;

const PAGE_ID: &str = "vcs.log";
const PREFIX: &str = "idea.settings.vcs.log";

fn elem(suffix: &str) -> String {
    format!("settings-vcs-log-{suffix}")
}

fn page_key(field: &str) -> String {
    format!("{PREFIX}.{field}")
}

fn field(pages: &Entity<IdeaSettingsPages>, cx: &App, name: &str) -> String {
    pages
        .read(cx)
        .form_field_value(PAGE_ID, name)
        .unwrap_or_default()
}

fn label_of(window: &Window, id: &str) -> Option<String> {
    window
        .try_find(id.to_string())
        .and_then(|snapshot| snapshot.label().map(str::to_string))
}

fn page_dirty(harness: &SettingsHarness, cx: &App) -> bool {
    let controller = harness.view.read(cx).pages_controller();
    controller.borrow().page_dirty(PAGE_ID, cx)
}

fn input_value(cx: &App, pages: &Entity<IdeaSettingsPages>, field_name: &str) -> String {
    let input = pages
        .read(cx)
        .form_input(PAGE_ID, field_name)
        .unwrap_or_else(|| panic!("缺少输入框 {field_name}"));
    input.read(cx).value().to_string()
}

fn set_field(
    window: &mut Window,
    cx: &mut App,
    pages: &Entity<IdeaSettingsPages>,
    field_name: &str,
    value: &str,
) {
    let input = pages
        .read(cx)
        .form_input(PAGE_ID, field_name)
        .unwrap_or_else(|| panic!("缺少输入框 {field_name}"));
    input.update(cx, |input, cx| input.set_value(value, window, cx));
    window.render_frame(cx);
}

fn click_in(window: &mut Window, cx: &mut App, id: &str) {
    window.click(id.to_string(), cx);
    window.render_frame(cx);
}

fn discard_in(window: &mut Window, cx: &mut App, harness: &SettingsHarness) {
    harness
        .view
        .read(cx)
        .pages_controller()
        .borrow_mut()
        .discard_page(PAGE_ID, window, cx);
    window.render_frame(cx);
}

fn persisted_project(cx: &mut App, key: &str) -> Option<Value> {
    let project = keyide_ui::host::host_project(cx).expect("已打开工程");
    project
        .settings_service()
        .get_raw_in(key, SettingScope::Project)
        .unwrap_or_else(|error| panic!("读取 Project 设置 {key} 失败: {error}"))
}

fn persisted_application(cx: &mut App, key: &str) -> Option<Value> {
    let application = keyide_ui::host::host_application(cx).expect("已装配应用");
    application
        .settings_service()
        .get_raw_in(key, SettingScope::Application)
        .unwrap_or_else(|error| panic!("读取 Application 设置 {key} 失败: {error}"))
}

fn enable_git(harness: &SettingsHarness) {
    std::fs::create_dir_all(harness.base.join("project").join(".git")).unwrap();
}

#[gpui_kit::test]
fn vcs_log_page_defaults_linkage_groups_and_columns(cx: &mut TestAppContext) {
    let harness = SettingsHarness::open(cx, PAGE_ID, 884., 1040.);
    harness.update_window(cx, |window, cx, h| {
        window.render_frame(cx);
        assert!(window.try_find(elem("page")).is_some());
        assert!(window.try_find("settings-generic-page-vcs.log").is_none());
        assert!(
            h.view
                .read(cx)
                .pages_controller()
                .borrow()
                .page_content_width(PAGE_ID)
                .is_none()
        );

        // 无 Git 根：仅 View Options 可见；含 .git 根后 Indexing/File History 出现。
        assert_eq!(field(&h.pages, cx, "groups_visible"), "false");
        assert!(window.try_find(elem("indexing")).is_none());
        assert!(window.try_find(elem("file-history-show-details")).is_none());
        enable_git(h);
        window.render_frame(cx);
        assert_eq!(field(&h.pages, cx, "groups_visible"), "true");
        assert!(window.try_find(elem("indexing")).is_some());
        assert!(window.try_find(elem("file-history-show-details")).is_some());
        assert!(window.try_find("settings-placeholder-card").is_none());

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
            assert_eq!(field(&h.pages, cx, name), expected, "默认字段 {name}");
        }
        assert_eq!(
            input_value(cx, &h.pages, "app_show_issue_preview_on_hover_delay"),
            "500"
        );
        assert_eq!(
            label_of(window, &elem("delay-unit")).as_deref(),
            Some("毫秒")
        );
        assert_eq!(
            label_of(window, &elem("indexing-comment")).as_deref(),
            Some("改进 IDE 中对变更历史记录的处理")
        );
        for (suffix, state) in [
            ("compact-references", "已勾选"),
            ("show-tag-names", "未勾选"),
            ("prefer-commit-date", "未勾选"),
            ("labels-left-aligned", "未勾选"),
            ("show-changes-from-parents", "未勾选"),
            ("show-issue-preview", "已勾选"),
            ("app-show-diff-preview", "未勾选"),
            ("app-column-author", "已勾选"),
            ("app-column-hash", "未勾选"),
            ("app-column-date", "已勾选"),
            ("app-column-gpg", "未勾选"),
            ("indexing", "已勾选"),
            ("file-history-show-details", "未勾选"),
            ("file-history-show-file-names", "未勾选"),
            ("file-history-show-diff-preview", "已勾选"),
            ("file-history-column-author", "已勾选"),
            ("file-history-column-hash", "未勾选"),
            ("file-history-column-date", "已勾选"),
            ("file-history-column-gpg", "未勾选"),
        ] {
            assert_eq!(
                label_of(window, &elem(suffix)).as_deref(),
                Some(state),
                "默认勾选态 {suffix}"
            );
        }
        assert_eq!(
            label_of(window, &elem("app-diff-location-bottom")).as_deref(),
            Some("已选择")
        );
        assert_eq!(
            label_of(window, &elem("app-diff-location-right")).as_deref(),
            Some("未选择")
        );
        assert_eq!(
            label_of(window, &elem("file-history-diff-location-bottom")).as_deref(),
            Some("未选择")
        );
        assert_eq!(
            label_of(window, &elem("file-history-diff-location-right")).as_deref(),
            Some("已选择")
        );
        assert!(!page_dirty(h, cx));

        // App 位置组默认禁用：点击无效，值保持。
        click_in(window, cx, &elem("app-diff-location-right"));
        assert_eq!(
            label_of(window, &elem("app-diff-location-right")).as_deref(),
            Some("未选择")
        );
        assert_eq!(
            field(&h.pages, cx, "app_diff_preview_vertical_split"),
            "true"
        );
        assert!(!page_dirty(h, cx));

        // 勾选 App diff preview → 位置启用；切换 Right；取消勾选后禁用但保留值。
        click_in(window, cx, &elem("app-show-diff-preview"));
        click_in(window, cx, &elem("app-diff-location-right"));
        assert_eq!(
            label_of(window, &elem("app-diff-location-bottom")).as_deref(),
            Some("未选择")
        );
        assert_eq!(
            label_of(window, &elem("app-diff-location-right")).as_deref(),
            Some("已选择")
        );
        assert_eq!(
            field(&h.pages, cx, "app_diff_preview_vertical_split"),
            "false"
        );
        click_in(window, cx, &elem("app-show-diff-preview"));
        assert_eq!(
            label_of(window, &elem("app-diff-location-right")).as_deref(),
            Some("已选择"),
            "禁用后保留选中值"
        );

        // File History 位置组独立且默认启用：切到底部不影响 App 组。
        click_in(window, cx, &elem("file-history-diff-location-bottom"));
        assert_eq!(
            label_of(window, &elem("file-history-diff-location-bottom")).as_deref(),
            Some("已选择")
        );
        assert_eq!(
            field(&h.pages, cx, "file_history_diff_preview_vertical_split"),
            "true"
        );
        assert_eq!(
            field(&h.pages, cx, "app_diff_preview_vertical_split"),
            "false"
        );

        // 可见列：取消后重勾追加到 order 末尾；App 与 File History 独立。
        click_in(window, cx, &elem("app-column-author"));
        assert_eq!(
            field(&h.pages, cx, "app_column_order"),
            r#"["Default.Root","Default.Subject","Default.Date"]"#
        );
        click_in(window, cx, &elem("app-column-author"));
        assert_eq!(
            field(&h.pages, cx, "app_column_order"),
            r#"["Default.Root","Default.Subject","Default.Date","Default.Author"]"#
        );
        click_in(window, cx, &elem("app-column-hash"));
        assert_eq!(
            field(&h.pages, cx, "app_column_order"),
            r#"["Default.Root","Default.Subject","Default.Date","Default.Author","Default.Hash"]"#
        );
        assert_eq!(
            label_of(window, &elem("file-history-column-author")).as_deref(),
            Some("已勾选"),
            "File History 列状态不受 App 列影响"
        );
        assert_eq!(field(&h.pages, cx, "file_history_column_visibility"), "{}");

        // 延迟输入非法文本：dirty 且 Apply 报可见错；非法值不落盘。
        set_field(
            window,
            cx,
            &h.pages,
            "app_show_issue_preview_on_hover_delay",
            "abc",
        );
        assert!(page_dirty(h, cx));
        click_in(window, cx, "settings-apply");
        assert_eq!(h.view_message(window).as_deref(), Some("请输入数字"));
        assert_eq!(
            persisted_application(cx, &page_key("app_show_issue_preview_on_hover_delay")),
            None
        );
        set_field(
            window,
            cx,
            &h.pages,
            "app_show_issue_preview_on_hover_delay",
            "2501",
        );
        click_in(window, cx, "settings-apply");
        assert_eq!(
            h.view_message(window).as_deref(),
            Some("请输入 0 到 2500 的数字")
        );
        assert_eq!(
            persisted_application(cx, &page_key("app_show_issue_preview_on_hover_delay")),
            None
        );

        discard_in(window, cx, h);
        assert_eq!(
            label_of(window, &elem("app-column-author")).as_deref(),
            Some("已勾选")
        );
        assert_eq!(
            label_of(window, &elem("app-column-hash")).as_deref(),
            Some("未勾选")
        );
        assert_eq!(
            label_of(window, &elem("app-show-diff-preview")).as_deref(),
            Some("未勾选")
        );
        assert_eq!(
            label_of(window, &elem("file-history-diff-location-right")).as_deref(),
            Some("已选择")
        );
        assert!(!page_dirty(h, cx));
    });
    harness.finish();
}

#[gpui_kit::test]
fn vcs_log_page_apply_persist_schema_reset_and_reopen(cx: &mut TestAppContext) {
    let harness = SettingsHarness::open(cx, PAGE_ID, 884., 1040.);
    enable_git(&harness);
    harness.update_window(cx, |window, cx, h| {
        window.render_frame(cx);
        assert_eq!(field(&h.pages, cx, "groups_visible"), "true");

        // 修改各控件形成可断言的持久化集合。
        for suffix in [
            "compact-references",
            "show-tag-names",
            "show-issue-preview",
            "file-history-show-details",
            "file-history-show-file-names",
            "file-history-diff-location-bottom",
            "indexing",
            "app-column-author",
            "app-column-author",
            "app-column-hash",
            "file-history-column-date",
        ] {
            click_in(window, cx, &elem(suffix));
        }
        // 让 App 位置与 File History compact 状态再变化。
        click_in(window, cx, &elem("app-show-diff-preview"));
        click_in(window, cx, &elem("app-diff-location-right"));
        set_field(
            window,
            cx,
            &h.pages,
            "app_show_issue_preview_on_hover_delay",
            "750",
        );
        assert!(page_dirty(h, cx));
        click_in(window, cx, "settings-apply");
        assert_eq!(h.view_message(window), Some("设置已应用".to_string()));
        assert!(!page_dirty(h, cx));

        for (field_name, expected) in [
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
                persisted_application(cx, &page_key(field_name)),
                Some(expected),
                "Application 持久化 {field_name}"
            );
        }
        for field_name in [
            "app_prefer_commit_date",
            "app_labels_left_aligned",
            "app_show_changes_from_parents",
        ] {
            assert_eq!(
                persisted_application(cx, &page_key(field_name)),
                None,
                "未变化 Application 键 {field_name} 不应写盘"
            );
        }
        for (field_name, expected) in [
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
                persisted_project(cx, &page_key(field_name)),
                Some(expected),
                "Project 持久化 {field_name}"
            );
        }
        assert_eq!(
            persisted_project(cx, &page_key("file_history_show_diff_preview")),
            None,
            "未变化 Project 键不应写盘"
        );
        assert_eq!(
            persisted_application(cx, &page_key("indexing_enabled")),
            None,
            "Project 键不应写入 Application 层"
        );
        assert_eq!(
            persisted_project(cx, &page_key("app_show_tag_names")),
            None,
            "Application 键不应写入 Project 层"
        );

        // schema 直接写入：非法值拒绝、边界与合法结构接受。
        let project = keyide_ui::host::host_project(cx).expect("已打开工程");
        let service = project.settings_service();
        let invalid_cases: Vec<(&str, SettingScope, Value)> = vec![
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
        for (field_name, scope, value) in invalid_cases {
            assert!(
                service
                    .set_raw(&page_key(field_name), scope, value.clone())
                    .is_err(),
                "非法值应拒绝: {field_name} = {value}"
            );
        }
        let valid_cases: Vec<(&str, SettingScope, Value)> = vec![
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
        ];
        for (field_name, scope, value) in valid_cases {
            service
                .set_raw(&page_key(field_name), scope, value.clone())
                .unwrap_or_else(|error| panic!("合法值 {field_name}={value} 应接受: {error}"));
        }
        // 恢复 schema 合法值写入前的页面持久状态，供后续 discard/重开断言。
        for (field_name, scope, value) in [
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
                .set_raw(&page_key(field_name), scope, value)
                .expect("恢复 schema 测试写入");
        }

        // 修改后 discard 恢复刚 Apply 的持久值。
        click_in(window, cx, &elem("compact-references"));
        set_field(
            window,
            cx,
            &h.pages,
            "app_show_issue_preview_on_hover_delay",
            "123",
        );
        assert!(page_dirty(h, cx));
        discard_in(window, cx, h);
        assert_eq!(
            label_of(window, &elem("compact-references")).as_deref(),
            Some("未勾选")
        );
        assert_eq!(
            label_of(window, &elem("show-tag-names")).as_deref(),
            Some("已勾选")
        );
        assert_eq!(
            input_value(cx, &h.pages, "app_show_issue_preview_on_hover_delay"),
            "750"
        );
        assert_eq!(
            label_of(window, &elem("file-history-column-date")).as_deref(),
            Some("未勾选")
        );
        assert!(!page_dirty(h, cx));
    });

    let reopened = harness.open_again(cx);
    reopened.update_window(cx, |window, cx, h| {
        window.render_frame(cx);
        assert_eq!(field(&h.pages, cx, "groups_visible"), "true");
        assert_eq!(
            label_of(window, &elem("compact-references")).as_deref(),
            Some("未勾选")
        );
        assert_eq!(
            label_of(window, &elem("show-tag-names")).as_deref(),
            Some("已勾选")
        );
        assert_eq!(
            label_of(window, &elem("app-show-diff-preview")).as_deref(),
            Some("已勾选")
        );
        assert_eq!(
            label_of(window, &elem("app-diff-location-right")).as_deref(),
            Some("已选择")
        );
        assert_eq!(
            input_value(cx, &h.pages, "app_show_issue_preview_on_hover_delay"),
            "750"
        );
        assert_eq!(
            label_of(window, &elem("indexing")).as_deref(),
            Some("未勾选")
        );
        assert_eq!(
            label_of(window, &elem("file-history-show-details")).as_deref(),
            Some("已勾选")
        );
        assert_eq!(
            label_of(window, &elem("file-history-diff-location-bottom")).as_deref(),
            Some("已选择")
        );
        assert_eq!(
            label_of(window, &elem("file-history-column-date")).as_deref(),
            Some("未勾选")
        );
        assert_eq!(
            label_of(window, &elem("file-history-column-hash")).as_deref(),
            Some("未勾选")
        );
        assert_eq!(
            label_of(window, &elem("app-column-hash")).as_deref(),
            Some("已勾选")
        );
    });
    reopened.finish();
    harness.cleanup();
}

#[gpui_kit::test]
fn vcs_log_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    let harness = SettingsHarness::open(cx, PAGE_ID, 884., 692.);
    enable_git(&harness);
    harness.update_window(cx, |window, cx, h| {
        window.render_frame(cx);
        assert_eq!(h.page_origin(window), (272., 85.));
        let (_, _, width, height) = h.page_bounds(window);
        assert_eq!(width, 582.);
        assert_eq!(height, 870.);
        assert!(
            h.view
                .read(cx)
                .pages_controller()
                .borrow()
                .page_content_width(PAGE_ID)
                .is_none()
        );

        for (id, x, y) in [
            ("settings-vcs-log-view-options-title", 0., 0.),
            ("settings-vcs-log-app-columns-title", 24., 292.),
            ("settings-vcs-log-indexing-title", 0., 457.),
            ("settings-vcs-log-file-history-title", 0., 557.),
            ("settings-vcs-log-file-history-columns-title", 24., 722.),
        ] {
            let (dx, dy, _, dh) = h.rel_bounds(window, id);
            assert_eq!((dx, dy, dh), (x, y, 16.), "标题几何 {id}");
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
                ("settings-vcs-log-compact-references", (24., 29., 16., 16.)),
                ("settings-vcs-log-show-tag-names", (24., 58., 16., 16.)),
                ("settings-vcs-log-prefer-commit-date", (24., 87., 16., 16.)),
                (
                    "settings-vcs-log-labels-left-aligned",
                    (24., 116., 16., 16.),
                ),
                (
                    "settings-vcs-log-show-changes-from-parents",
                    (24., 145., 16., 16.),
                ),
                ("settings-vcs-log-show-issue-preview", (24., 179., 16., 16.)),
                (
                    "settings-vcs-log-issue-preview-delay",
                    (365., 174., 66., 28.),
                ),
                ("settings-vcs-log-delay-unit", (445., 180., 50., 16.)),
                (
                    "settings-vcs-log-app-show-diff-preview",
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
                ("settings-vcs-log-indexing", (24., 486., 16., 16.)),
                ("settings-vcs-log-indexing-comment", (48., 509., 420., 15.)),
                (
                    "settings-vcs-log-file-history-show-details",
                    (24., 586., 16., 16.),
                ),
                (
                    "settings-vcs-log-file-history-show-file-names",
                    (24., 615., 16., 16.),
                ),
                (
                    "settings-vcs-log-file-history-show-diff-preview",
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
    harness.finish();
}
